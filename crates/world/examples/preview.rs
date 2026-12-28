//! The real map through `ViewPlugin`, with camera presets.
//! Stills and timings render off screen: no window appears or takes focus.
//!
//! cargo run -p dryline-world --example preview -- [--view calm] [--screenshot PATH]
//!     [--quality low|medium|high] [--size 1920x1080] [--bench] [--radius 15]
//! Views of the storm: approach, front, inside, base, aftermath, overview, horizon, storm.
//! `--view sun` kindles a Small Sun a second in: `--times 8,10.3` saves
//! PATH_8.png.. that many seconds later, `--bench --at 11` times that moment.
//! `--suns 2` adds the other side's, `--weather` a storm over it, `--fog` leaves
//! the map unrevealed. `--over rock|base` moves the target, `--distance` and
//! `--yaw` the camera.
//! Keys 1..8 switch between the views, R starts a new map.
//! `--restart SEED` restarts and pauses before the screenshot.
//! `--series 12 --every 10` saves PATH_00.png.. at 60 frames a second of game time.
//! `--lightning off|held` stills the storm's lightning or holds one strike.

use std::time::Instant;

use bevy::asset::AssetPlugin;
use bevy::camera::RenderTarget;
use bevy::render::render_resource::TextureFormat;
use bevy::diagnostic::DiagnosticsStore;
use bevy::render::diagnostic::RenderDiagnosticsPlugin;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::window::{PresentMode, WindowResolution};
use bevy::winit::WinitSettings;
use dryline_models::{ModelsConfig, ModelsPlugin};
use dryline_sim::{Command, EntityId, Faction, Ground, Kind, PlayerId, SmallSun, Storm, Tile, UnitKind, V2};
use dryline_view::{MainCamera, MatchStarted, Quality, Setup, Sim, SimEvent, ViewPlugin};
use dryline_world::{Lightning, RevealAll, WorldPlugin};

const VIEWS: [&str; 8] = ["calm", "approach", "front", "inside", "base", "aftermath", "overview", "close"];
const KEYS: [KeyCode; 8] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
];

#[derive(Resource)]
struct Options {
    view: String,
    screenshot: Option<String>,
    bench: bool,
    /// Radius of the previewed storm.
    radius: f32,
    /// Seed to restart with after a moment, pausing as the menu would.
    restart: Option<u64>,
    size: UVec2,
    /// Stills to take, and how many frames apart.
    series: u32,
    every: u32,
    lightning: Lightning,
    /// Seconds after the kindling to take stills at, or to time.
    times: Vec<f32>,
    at: Option<f32>,
    suns: usize,
    weather: bool,
    fog: bool,
    over: String,
    distance: f32,
    yaw: f32,
}

#[derive(Resource)]
struct Captured(u32);

/// What stills and timings render into.
#[derive(Resource)]
struct Offscreen(Handle<Image>);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned());
    let size = value("--size")
        .and_then(|s| s.split_once('x').map(|(w, h)| (w.parse().unwrap(), h.parse().unwrap())))
        .unwrap_or((1920u32, 1080u32));
    let options = Options {
        view: value("--view").unwrap_or_else(|| "calm".into()),
        screenshot: value("--screenshot"),
        bench: args.iter().any(|a| a == "--bench"),
        radius: value("--radius").and_then(|s| s.parse().ok()).unwrap_or(15.0),
        restart: value("--restart").and_then(|s| s.parse().ok()),
        size: size.into(),
        times: value("--times").map_or_else(Vec::new, |s| s.split(',').map(|t| t.parse().unwrap()).collect()),
        at: value("--at").and_then(|s| s.parse().ok()),
        suns: value("--suns").and_then(|s| s.parse().ok()).unwrap_or(1),
        weather: args.iter().any(|a| a == "--weather"),
        fog: args.iter().any(|a| a == "--fog"),
        over: value("--over").unwrap_or_else(|| "sand".into()),
        distance: value("--distance").and_then(|s| s.parse().ok()).unwrap_or(27.0),
        yaw: value("--yaw").and_then(|s| s.parse().ok()).unwrap_or(0.0),
        series: value("--series").and_then(|s| s.parse().ok()).unwrap_or(1),
        every: value("--every").and_then(|s| s.parse().ok()).unwrap_or(10),
        lightning: match value("--lightning").as_deref() {
            Some("off") => Lightning::Off,
            Some("held") => Lightning::Held,
            _ => Lightning::Storm,
        },
    };
    let quality = match value("--quality").as_deref() {
        Some("low") => Quality::Low,
        Some("medium") => Quality::Medium,
        _ => Quality::High,
    };
    let hidden = options.screenshot.is_some() || options.bench;
    let (width, height) = if hidden { (320, 180) } else { size };
    let window = Window {
        title: "Dryline world preview".into(),
        resolution: WindowResolution::new(width, height).with_scale_factor_override(1.0),
        present_mode: if options.bench { PresentMode::AutoNoVsync } else { PresentMode::AutoVsync },
        visible: !hidden,
        focused: !hidden,
        ..default()
    };

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(AssetPlugin { file_path: concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets").into(), ..default() })
            .set(WindowPlugin { primary_window: Some(window), ..default() }),
    )
    .insert_resource(WinitSettings::continuous())
    .add_plugins((ViewPlugin { seed: 7, human: Faction::Meridian, ai: Faction::Cinder }, WorldPlugin, ModelsPlugin))
    .insert_resource(quality)
    .insert_resource(options)
    .add_systems(Startup, setup)
    .add_systems(FixedPostUpdate, hold_weather)
    .add_systems(Update, (switch, restart, strike, kindle, finish));
    let lightning = app.world().resource::<Options>().lightning;
    app.insert_resource(lightning);
    let options = app.world().resource::<Options>();
    if options.series > 1 || !options.times.is_empty() || options.at.is_some() {
        app.insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1.0 / 60.0)));
    }
    if app.world().resource::<Options>().bench {
        // Per-pass GPU times suffer less from other programs than frame times do.
        app.add_plugins(RenderDiagnosticsPlugin);
    }
    app.run();
}

/// What the camera looks at and from where.
struct Preset {
    target: V2,
    offset: Vec3,
    fov: f32,
}

/// The centre of the 9x9 block that scores highest.
fn find(sim: &Sim, score: impl Fn(dryline_sim::Cell) -> f32) -> V2 {
    let map = &sim.world.map;
    let block = |c: Tile| {
        (-4..=4)
            .flat_map(|y| (-4..=4).map(move |x| Tile::new(c.x + x, c.y + y)))
            .map(|t| map.get(t).map_or(0.0, |&cell| score(cell)))
            .sum::<f32>()
    };
    (10..map.height - 10)
        .flat_map(|y| (10..map.width - 10).map(move |x| Tile::new(x, y)))
        .max_by(|&a, &b| block(a).total_cmp(&block(b)))
        .unwrap()
        .center()
}

/// The storm a view is about: where the player looks, the centre and heading.
fn weather(sim: &Sim, view: &str, radius: f32, age: f32) -> Option<(V2, V2, V2)> {
    let south = V2::new(0.45, 0.89);
    let focus = V2::new(46.0, 56.0);
    let ahead = |focus: V2, gap: f32| Some((focus, focus - south * gap, south));
    match view {
        "approach" => {
            let heading = V2::new(0.12, 0.99);
            Some((focus, focus - heading * (radius + 12.0), heading))
        }
        // Head on, the wall across the whole view.
        "front" => {
            let heading = V2::new(0.12, 0.99);
            Some((focus, focus - heading * (radius + 2.0), heading))
        }
        "inside" => ahead(focus, radius * 0.3),
        "base" => ahead(sim.world.map.base_sites()[0] + V2::new(5.0, 4.0), radius * 0.75),
        // Crosses the view from west to east and goes on its way.
        "aftermath" => {
            let east = V2::new(1.0, 0.0);
            let gone = (age * 0.3).min(1.0);
            Some((focus, focus + east * ((radius * 2.0 + 4.0) * (gone * 2.0 - 1.0)), east))
        }
        "overview" => Some((V2::new(48.0, 52.0), V2::new(46.0, 44.0), south)),
        "storm" => Some((V2::new(46.0, 48.0), V2::new(46.0, 46.0), V2::new(0.53, 0.85))),
        "horizon" => Some((V2::new(70.0, 55.0), V2::new(-20.0, 50.0), V2::new(1.0, 0.0))),
        "sun" => ahead(focus, radius * 0.3),
        _ => None,
    }
}

/// The game's own camera: pitch and lens as in the HUD.
fn game(target: V2, distance: f32) -> Preset {
    Preset { target, offset: Vec3::new(0.0, 0.96f32.sin(), 0.96f32.cos()) * distance, fov: 0.66f32.to_degrees() }
}

fn preset(sim: &Sim, view: &str, radius: f32) -> Preset {
    let base = sim.world.map.base_sites()[0];
    let rts = |target, distance: f32| Preset { target, offset: Vec3::new(0.0, 0.8, 0.6) * distance, fov: 45.0 };
    let glass = find(sim, |c| f32::from(c.glass));
    let cliffs = find(sim, |c| f32::from(c.ground == Ground::Cliff));
    let watched = weather(sim, view, radius, 0.0).map(|w| w.0);
    match view {
        "storm" => Preset { target: V2::new(46.0, 48.0), offset: Vec3::new(2.0, 25.0, 34.0), fov: 45.0 },
        "approach" => game(watched.unwrap(), 42.0),
        "front" => game(watched.unwrap(), 40.0),
        "inside" => game(watched.unwrap(), 30.0),
        "base" => game(watched.unwrap(), 30.0),
        "aftermath" => game(watched.unwrap(), 30.0),
        "sun" => game(watched.unwrap() + V2::new(0.0, -2.0), 36.0),
        "horizon" => Preset { target: V2::new(40.0, 55.0), offset: Vec3::new(30.0, 6.0, 0.0), fov: 55.0 },
        "fog" => rts(base + V2::new(9.0, 9.0), 40.0),
        "close" => Preset { target: glass, offset: Vec3::new(2.0, 5.0, 7.5), fov: 40.0 },
        "cliffs" => Preset { target: cliffs, offset: Vec3::new(5.0, 11.0, 13.0), fov: 42.0 },
        "vista" => Preset { target: V2::new(34.0, 40.0), offset: Vec3::new(14.0, 7.5, 24.0), fov: 55.0 },
        "units" => Preset { target: base + V2::new(5.0, 10.0), offset: Vec3::new(0.0, 8.0, 7.0), fov: 45.0 },
        "overview" | "billow" => rts(V2::new(48.0, 52.0), 120.0),
        _ => rts(base + V2::new(5.0, 4.0), 30.0),
    }
}

fn aim(sim: &Sim, view: &str, radius: f32) -> (Transform, Projection) {
    let p = preset(sim, view, radius);
    let target = sim.ground(p.target);
    (
        Transform::from_translation(target + p.offset).looking_at(target, Vec3::Y),
        PerspectiveProjection { fov: p.fov.to_radians(), ..default() }.into(),
    )
}

fn setup(
    mut commands: Commands,
    mut sim: ResMut<Sim>,
    options: Res<Options>,
    mut reveal: ResMut<RevealAll>,
    mut models: ResMut<ModelsConfig>,
    mut images: ResMut<Assets<Image>>,
) {
    // Send scouts out so there is explored ground to look at.
    let jackals: Vec<_> = sim
        .world
        .entities
        .iter()
        .filter(|e| e.owner == PlayerId(0) && matches!(e.kind, Kind::Unit(_)))
        .map(|e| e.id)
        .collect();
    for (ticks, to) in [(260, V2::new(34.0, 20.0)), (300, V2::new(44.0, 44.0)), (200, V2::new(16.0, 40.0))] {
        let order = (PlayerId(0), Command::Move { units: jackals.clone(), to });
        sim.world.step(&[order]);
        for _ in 0..ticks {
            sim.world.step(&[]);
        }
    }
    sim.world.drain_events();
    reveal.0 = options.view != "fog" && !options.fog;

    let (mut transform, projection) = aim(&sim, &options.view, options.radius);
    if options.view == "sun" {
        // The game's camera over the target, a little beyond it so the cap fits.
        let back = Vec3::new(options.yaw.sin(), 0.0, options.yaw.cos());
        let target = sim.ground(aimed(&sim, &options.over)) - back * 3.0;
        let offset = back * 0.96f32.cos() + Vec3::Y * 0.96f32.sin();
        transform = Transform::from_translation(target + offset * options.distance).looking_at(target, Vec3::Y);
    }
    let mut camera = commands.spawn((Camera3d::default(), MainCamera, transform, projection));
    if options.screenshot.is_some() || options.bench {
        let image = Image::new_target_texture(options.size.x, options.size.y, TextureFormat::Rgba8UnormSrgb, None);
        let handle = images.add(image);
        camera.insert(RenderTarget::Image(handle.clone().into()));
        commands.insert_resource(Offscreen(handle));
    }

    models.reveal_all = reveal.0;
    line_up(&mut sim);
}

/// Extra units of two factions: by the base, and where the storm preset stands.
fn line_up(sim: &mut Sim) {
    let base = sim.world.map.base_sites()[0];
    let kinds = [UnitKind::Mastiff, UnitKind::Gleaner, UnitKind::Jackal, UnitKind::Heron];
    let template = sim.world.entities.iter().find(|e| matches!(e.kind, Kind::Unit(_))).cloned().unwrap();
    let rows = [
        (PlayerId(0), base + V2::new(1.5, 9.0)),
        (PlayerId(1), base + V2::new(1.5, 11.0)),
        (PlayerId(0), V2::new(42.0, 45.0)),
        (PlayerId(1), V2::new(42.0, 49.0)),
        (PlayerId(0), V2::new(42.0, 55.0)),
        (PlayerId(1), V2::new(45.0, 59.0)),
        // In the shadow of the western cliffs.
        (PlayerId(1), base + V2::new(-4.5, 9.0)),
    ];
    let mut id = 10_000;
    for (owner, start) in rows {
        for (i, kind) in kinds.into_iter().enumerate() {
            id += 1;
            let pos = start + V2::new(i as f32 * 2.2, 0.0);
            // Too tough to die if they open fire on each other.
            let entity = dryline_sim::Entity {
                id: EntityId(id),
                owner,
                kind: Kind::Unit(kind),
                pos,
                prev_pos: pos,
                hp: 1e9,
                facing: 0.5,
                prev_facing: 0.5,
                ..template.clone()
            };
            sim.world.entities.push(entity);
        }
    }
}

fn hold_weather(mut sim: ResMut<Sim>, options: Res<Options>, time: Res<Time>, mut age: Local<f32>) {
    *age += time.delta_secs();
    let storm = weather(&sim, &options.view, options.radius, *age).filter(|_| options.view != "sun" || options.weather);
    // Fused glass where the storm has passed, so there is some to see cooling.
    if options.view == "aftermath" && *age > 2.0 {
        // A rich patch beside poorer tiles, to compare their sizes.
        let fused = [(43, 54, 1200), (44, 54, 1200), (44, 55, 1200), (49, 58, 500), (50, 58, 500), (41, 60, 200), (51, 52, 200)];
        for (x, y, amount) in fused {
            if let Some(cell) = sim.world.map.get_mut(Tile::new(x, y))
                && matches!(cell.ground, Ground::Sand | Ground::Dune)
            {
                cell.glass = amount;
            }
        }
    }
    // In a series it travels as in a match.
    let travelled = if options.series > 1 { (*age - 6.0) * 1.7 } else { 0.0 };
    sim.world.storm = storm.map(|(_, center, heading)| Storm {
        center: center + heading * travelled,
        velocity: heading * 1.7,
        radius: options.radius,
        intensity: 1.0,
    });
}

/// Where the first sun is aimed: open sand, a mesa or the player's base.
fn aimed(sim: &Sim, over: &str) -> V2 {
    match over {
        "rock" => find(sim, |c| f32::from(c.ground == Ground::Rock)),
        "base" => sim.world.map.base_sites()[0],
        _ => V2::new(46.0, 54.0),
    }
}

/// Seconds into the preview at which the first sun is kindled.
const KINDLE: f32 = 1.0;

/// The preview's Crucibles fire: the first from the north-west, a second from
/// the other side two seconds later.
fn kindle(mut sim: ResMut<Sim>, time: Res<Time>, options: Res<Options>, mut fired: Local<usize>) {
    if options.view != "sun" || *fired >= options.suns || time.elapsed_secs() < KINDLE + 2.0 * *fired as f32 {
        return;
    }
    let target = aimed(&sim, &options.over);
    let (from, at) = [
        (target + V2::new(-13.0, -8.0), target),
        (target + V2::new(16.0, -9.0), target + V2::new(9.0, 4.0)),
    ][*fired];
    let owner = PlayerId(*fired as u8);
    sim.world.suns.push(SmallSun { owner, from, at, prev_at: at, fall: 0.0 });
    *fired += 1;
}

/// What the menu does: a new world, `MatchStarted`, and virtual time paused.
fn restart(
    keys: Res<ButtonInput<KeyCode>>,
    real: Res<Time<Real>>,
    options: Res<Options>,
    mut sim: ResMut<Sim>,
    mut setup: ResMut<Setup>,
    mut time: ResMut<Time<Virtual>>,
    mut models: ResMut<ModelsConfig>,
    mut started: MessageWriter<MatchStarted>,
    mut done: Local<bool>,
) {
    let automatic = options.restart.filter(|_| !*done && real.elapsed_secs() > 2.5);
    let Some(seed) = automatic.or_else(|| keys.just_pressed(KeyCode::KeyR).then_some(setup.seed + 1)) else {
        return;
    };
    *done = true;
    setup.seed = seed;
    sim.world = dryline_sim::World::skirmish(seed, setup.human, setup.ai);
    models.reveal_all = options.view != "fog";
    started.write(MatchStarted(*setup));
    if automatic.is_some() {
        time.pause();
    }
}

/// Strikes a few times a second in stills, so they show the lit dust.
fn strike(
    sim: Res<Sim>,
    time: Res<Time>,
    options: Res<Options>,
    mut wait: Local<f32>,
    mut count: Local<i32>,
    mut events: MessageWriter<SimEvent>,
) {
    *wait -= time.delta_secs();
    let Some(storm) = sim.world.storm else { return };
    if options.screenshot.is_some() && *wait <= 0.0 {
        *wait = 0.22;
        *count += 1;
        let angle = *count as f32 * 2.4;
        let at = storm.center + V2::new(angle.cos(), angle.sin()) * storm.radius * 0.7;
        events.write(SimEvent(dryline_sim::Event::Lightning { at }));
    }
}

fn switch(
    keys: Res<ButtonInput<KeyCode>>,
    sim: Res<Sim>,
    mut options: ResMut<Options>,
    mut reveal: ResMut<RevealAll>,
    mut models: ResMut<ModelsConfig>,
    mut camera: Query<(&mut Transform, &mut Projection), With<MainCamera>>,
) {
    let Some(view) = KEYS.iter().position(|&k| keys.just_pressed(k)).map(|i| VIEWS[i]) else {
        return;
    };
    options.view = view.into();
    reveal.0 = view != "fog";
    models.reveal_all = reveal.0;
    if let Ok((mut transform, mut projection)) = camera.single_mut() {
        (*transform, *projection) = aim(&sim, view, options.radius);
    }
}

#[derive(Default)]
struct Progress {
    started: Option<Instant>,
    frames: Vec<f32>,
    shot_at: Option<Instant>,
    frame: u32,
    taken: u32,
}

/// Lets the scene settle, then takes the screenshot or reports frame times.
fn finish(
    mut commands: Commands,
    options: Res<Options>,
    mut progress: Local<Progress>,
    mut exit: MessageWriter<AppExit>,
    target: Option<Res<Offscreen>>,
    captured: Option<Res<Captured>>,
    diagnostics: Res<DiagnosticsStore>,
    mut virtual_time: ResMut<Time<Virtual>>,
    game: Res<Time>,
) {
    if options.screenshot.is_none() && !options.bench {
        return;
    }
    let age = progress.started.get_or_insert_with(Instant::now).elapsed().as_secs_f32();
    if options.bench {
        // A held moment: game time stops there and only the drawing repeats.
        let moment = options.at.map(|at| at + KINDLE);
        if moment.is_some_and(|m| game.elapsed_secs() >= m) && !virtual_time.is_paused() {
            virtual_time.pause();
        }
        let held = moment.is_none() || virtual_time.is_paused();
        // Wall clock: game time may be driven by hand.
        let now = Instant::now();
        let last = progress.shot_at.replace(now);
        if age > 8.0
            && held
            && let Some(last) = last
        {
            progress.frames.push((now - last).as_secs_f32() * 1000.0);
        }
        if progress.frames.len() >= 1500 {
            let size = options.size;
            let f = &mut progress.frames;
            f.sort_by(f32::total_cmp);
            let mean = f.iter().sum::<f32>() / f.len() as f32;
            println!(
                "bench {} at {}: mean {mean:.2} ms, median {:.2}, p99 {:.2} over {} frames",
                options.view,
                size,
                f[f.len() / 2],
                f[f.len() * 99 / 100],
                f.len()
            );
            let mut passes: Vec<_> = diagnostics
                .iter()
                .filter(|d| d.path().as_str().ends_with("elapsed_gpu"))
                .filter_map(|d| Some((d.path().as_str(), d.average()?)))
                .collect();
            passes.sort_by(|a, b| b.1.total_cmp(&a.1));
            println!("bench gpu passes, total {:.2} ms", passes.iter().map(|p| p.1).sum::<f64>());
            for (path, ms) in passes.iter().enumerate().filter(|(i, p)| *i < 8 || p.0.contains("storm") || p.0.contains("sun_")).map(|p| p.1) {
                println!("bench   {ms:.2} ms {path}");
            }
            exit.write(AppExit::Success);
        }
    } else if !options.times.is_empty() {
        let shot = options.times.get(progress.taken as usize).copied();
        if let Some(at) = shot.filter(|at| game.elapsed_secs() >= at + KINDLE) {
            let path = options.screenshot.clone().unwrap().replace(".png", &format!("_{at}.png"));
            let image = target.expect("stills render off screen").0.clone();
            commands.spawn(Screenshot::image(image)).observe(save_to_disk(path));
            progress.taken += 1;
            progress.shot_at = Some(Instant::now());
        }
        // The pictures are written on other threads.
        if shot.is_none() && progress.shot_at.is_some_and(|at| at.elapsed().as_secs_f32() > 3.0) {
            exit.write(AppExit::Success);
        }
    } else {
        progress.frame += 1;
        let series = options.series > 1;
        // A still waits for the scene to settle; a series counts game frames.
        let ready = if series { progress.frame >= 360 + progress.taken * options.every } else { age > 6.0 };
        if ready && progress.taken < options.series {
            let mut path = options.screenshot.clone().unwrap();
            if series {
                path = path.replace(".png", &format!("_{:02}.png", progress.taken));
            }
            let image = target.expect("stills render off screen").0.clone();
            commands
                .spawn(Screenshot::image(image))
                .observe(save_to_disk(path))
                .observe(|_: On<ScreenshotCaptured>, captured: Option<ResMut<Captured>>, mut commands: Commands| match captured {
                    Some(mut captured) => captured.0 += 1,
                    None => commands.insert_resource(Captured(1)),
                });
            progress.taken += 1;
            progress.shot_at = Some(Instant::now());
        }
        // Leave once the pictures are on disk; give up rather than hang.
        let saved = captured.map_or(0, |c| c.0);
        if saved >= options.series || progress.shot_at.is_some_and(|at| at.elapsed().as_secs_f32() > 60.0) {
            exit.write(AppExit::Success);
        }
    }
}
