//! Unattended runs for screenshots and measurements:
//! `dryline --shot PATH | --bench [--minutes N] [--storm N] [--view front|inside|crucible|base|battle]
//! [--sun SECONDS] [--settle SECONDS] [--quality low|medium|high] [--lang ru|en]`.
//!
//! With `--minutes` the AI plays both sides and the match is fast-forwarded.
//! `--storm` goes on to the middle of the Nth storm and keeps the camera on it.
//! `--sun` drops a Small Sun on the enemy base and waits that long after the launch;
//! `--sun 8,10.3,13` takes several pictures, with the time added to their names.
//! `--view crucible` waits for a charged Crucible and looks at it; with `--sun` it is
//! the one that launches, and the camera moves on to the target halfway.
//! `--view base` looks at our own base. `--view battle` plays on to the next big fight
//! and looks at that.
//! `--last` leaves the enemy only what that missile will destroy, so it ends the match.
//! `--menu` stays in the menu.
//! `--bench` turns vsync off and reports frame times, over `--for SECONDS`.
//! Matches over the network that play themselves: see `rehearsal.rs`.
//! In a browser, built with `--features capture`, the same words go after the
//! address: `/#--bench&--sun&9.5`.

use std::path::PathBuf;

use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::window::PresentMode;
use bevy::winit::WinitSettings;
use dryline_hud::{HudConfig, HudSet, Lang, Rig, StartMatch};
use dryline_sim::{Command, Event, Kind, PlayerId, SmallSun, TICK_HZ, V2, stats};
use dryline_view::{MatchStarted, Orders, Quality, Setup, Sim, SimEvent};

#[derive(Resource)]
struct Capture {
    /// `None` measures instead of taking a picture.
    path: Option<PathBuf>,
    minutes: f32,
    storm: u32,
    inside: bool,
    crucible: bool,
    base: bool,
    battle: bool,
    last: bool,
    /// Launch time of a Small Sun.
    launch: Option<f32>,
    settle: f32,
    /// Seconds to measure over.
    span: f32,
    /// Later pictures of the same run: seconds after the launch.
    more: Vec<f32>,
    taken: bool,
}

#[cfg(not(target_arch = "wasm32"))]
fn arguments() -> Vec<String> {
    std::env::args().collect()
}

#[cfg(target_arch = "wasm32")]
fn arguments() -> Vec<String> {
    let hash = web_sys::window().and_then(|w| w.location().hash().ok()).unwrap_or_default();
    hash.trim_start_matches('#').split('&').map(String::from).collect()
}

pub fn plugin(app: &mut App) {
    let args = arguments();
    crate::rehearsal::plugin(app, &args);
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
    let number = |name: &str, default: f32| value(name).and_then(|v| v.parse().ok()).unwrap_or(default);
    let path = value("--shot").map(PathBuf::from);
    let bench = args.iter().any(|a| a == "--bench");
    if path.is_none() && !bench {
        return;
    }
    match value("--quality").map(String::as_str) {
        Some("low") => _ = app.insert_resource(Quality::Low),
        Some("medium") => _ = app.insert_resource(Quality::Medium),
        Some("high") => _ = app.insert_resource(Quality::High),
        _ => {}
    }
    if let Some(lang) = value("--lang").and_then(|name| Lang::asked_for(&format!("lang={name}"))) {
        app.insert_resource(lang);
    }
    // Someone may be working at this computer meanwhile.
    for mut window in app.world_mut().query::<&mut Window>().iter_mut(app.world_mut()) {
        window.focused = false;
    }
    // Windows without focus are held at 60 frames per second otherwise.
    app.insert_resource(WinitSettings::continuous());
    let settle = number("--settle", 10.0);
    let menu = args.iter().any(|a| a == "--menu");
    let mut more: Vec<f32> = value("--sun").map_or(Vec::new(), |v| v.split(',').filter_map(|t| t.parse().ok()).collect());
    let sun = (!more.is_empty()).then(|| if bench { more[0] } else { 0.0 });
    if bench {
        more.clear();
    }
    // Leave the mouse alone: nobody is playing.
    app.insert_resource(HudConfig { edge_scroll: false });
    app.insert_resource(Capture {
        path,
        minutes: number("--minutes", 0.0),
        storm: number("--storm", 0.0) as u32,
        inside: value("--view").is_some_and(|v| v == "inside"),
        crucible: value("--view").is_some_and(|v| v == "crucible"),
        base: value("--view").is_some_and(|v| v == "base"),
        battle: value("--view").is_some_and(|v| v == "battle"),
        last: args.iter().any(|a| a == "--last"),
        launch: sun.map(|_| settle),
        settle: settle + sun.unwrap_or(0.0),
        span: number("--for", 9.0),
        more,
        taken: false,
    })
    .add_systems(PostStartup, move |setup: Res<Setup>, mut start: MessageWriter<StartMatch>| {
        if !menu {
            start.write(StartMatch(*setup));
        }
    })
    .add_systems(PreUpdate, fast_forward)
    .add_systems(Update, (shoot, launch_sun, (follow_storm, look_at_base, look_at_us).before(HudSet::Camera)));
    if bench {
        app.add_systems(Startup, |mut window: Single<&mut Window>| window.present_mode = PresentMode::AutoNoVsync)
            .add_systems(Update, measure);
    }
}

fn fast_forward(mut started: MessageReader<MatchStarted>, capture: Res<Capture>, mut sim: ResMut<Sim>) {
    if started.read().last().is_none() || (capture.minutes <= 0.0 && capture.storm == 0) {
        return;
    }
    for player in &mut sim.world.players {
        player.is_ai = true;
    }
    let mut ticks: Vec<f32> = (0..(capture.minutes * 60.0 * TICK_HZ as f32) as u32)
        .map(|_| {
            let begin = Instant::now();
            sim.world.step(&[]);
            begin.elapsed().as_secs_f32() * 1000.0
        })
        .collect();
    let rising = |events: Vec<Event>| events.iter().filter(|e| matches!(e, Event::StormRising)).count() as u32;
    let mut seen = rising(sim.world.drain_events());
    // Ten minutes per storm is plenty: matches have one every few minutes.
    for _ in 0..capture.storm * 600 * TICK_HZ {
        let map = &sim.world.map;
        let middle = V2::new(map.width as f32, map.height as f32) * 0.5;
        let there = sim.world.storm.is_some_and(|s| s.center.distance(middle) < 26.0);
        if seen >= capture.storm && there {
            break;
        }
        let begin = Instant::now();
        sim.world.step(&[]);
        ticks.push(begin.elapsed().as_secs_f32() * 1000.0);
        seen += rising(sim.world.drain_events());
    }
    if capture.battle {
        for _ in 0..25 * 60 * TICK_HZ {
            if fight(&sim.world).is_some_and(|(_, size)| size >= 4) {
                break;
            }
            sim.world.step(&[]);
        }
        sim.world.drain_events();
    }
    if capture.crucible {
        // On to the first full charge in clear weather, and nobody launches it.
        let charged = |w: &dryline_sim::World| w.entities.iter().any(|e| w.charge(e.id).is_some_and(|c| c >= 1.0));
        for _ in 0..25 * 60 * TICK_HZ {
            // Once it is charged nobody plays on: only the weather still has to clear.
            if charged(&sim.world) {
                sim.world.players.iter_mut().for_each(|p| p.is_ai = false);
                if sim.world.storm.is_none() {
                    break;
                }
            }
            // Neither side may lose while we wait.
            for e in sim.world.entities.iter_mut().filter(|e| matches!(e.kind, Kind::Structure(_))) {
                e.hp = stats(e.kind).hp;
            }
            sim.world.step(&[]);
        }
        for player in &mut sim.world.players {
            player.is_ai = false;
        }
        info!("a Crucible is charged: {}", charged(&sim.world));
        sim.world.drain_events();
    }
    info!("storm {seen}: {:?}", sim.world.storm);
    info!("fast-forwarded to tick {} with {} entities", sim.world.tick, sim.world.entities.len());
    info!("sim tick: {}", summary(&mut ticks));
}

/// Where most machines of both sides are at each other, and how many the weaker side has there.
fn fight(world: &dryline_sim::World) -> Option<(V2, usize)> {
    let armed = |e: &&dryline_sim::Entity| matches!(e.kind, Kind::Unit(_)) && stats(e.kind).weapon.is_some();
    let near = |at: V2, owner: PlayerId| world.entities.iter().filter(armed).filter(|e| e.owner == owner && e.pos.distance(at) < 7.0).count();
    let places = world.entities.iter().filter(armed).map(|e| (e.pos, near(e.pos, PlayerId(0)).min(near(e.pos, PlayerId(1)))));
    places.max_by_key(|p| p.1).filter(|p| p.1 > 0)
}

fn look_at_us(capture: Res<Capture>, sim: Res<Sim>, mut rig: ResMut<Rig>, mut last: Local<Option<V2>>) {
    if capture.battle {
        *last = fight(&sim.world).map(|f| f.0).or(*last);
    } else if capture.base {
        *last = Some(sim.world.map.base_sites()[0]);
    }
    if let Some(at) = *last {
        let at = Vec2::new(at.x, at.y);
        rig.focus = if capture.battle && rig.focus.distance(at) < 12.0 { rig.focus.lerp(at, 0.05) } else { at };
    }
}

fn follow_storm(capture: Res<Capture>, sim: Res<Sim>, mut rig: ResMut<Rig>) {
    let Some(storm) = sim.world.storm.filter(|_| capture.storm > 0) else { return };
    let ahead = if capture.inside { 0.0 } else { storm.radius + 3.0 };
    let at = storm.center + storm.velocity * (ahead / storm.velocity.length().max(0.01));
    rig.focus = Vec2::new(at.x, at.y);
}

fn launch_sun(
    mut capture: ResMut<Capture>,
    time: Res<Time<Real>>,
    mut sim: ResMut<Sim>,
    mut orders: ResMut<Orders>,
    mut out: MessageWriter<SimEvent>,
) {
    if capture.launch.is_none_or(|t| time.elapsed_secs() < t) {
        return;
    }
    capture.launch = None;
    let [from, at] = sim.world.map.base_sites();
    let owner = PlayerId(0);
    if capture.last {
        let local = sim.local;
        sim.world.entities.retain(|e| e.owner == local || e.pos.distance(at) < 5.0);
        sim.world.entities.iter_mut().filter(|e| e.owner != local).for_each(|e| e.hp = e.hp.min(100.0));
    }
    let ready = sim.world.entities.iter().find(|e| sim.world.can_kindle(sim.local, e.id));
    if let Some(crucible) = ready.filter(|_| capture.crucible) {
        orders.0.push(Command::Kindle { crucible: crucible.id, at });
        return;
    }
    sim.world.suns.push(SmallSun { owner, from, at, prev_at: at, fall: 0.0 });
    out.write(SimEvent(Event::SunKindled { owner, from, at }));
}

/// Keeps the camera on the Crucible or on the base that is about to be hit.
fn look_at_base(capture: Res<Capture>, time: Res<Time<Real>>, sim: Res<Sim>, mut rig: ResMut<Rig>, mut since: Local<Option<V2>>) {
    let world = &sim.world;
    let struck = world.suns.first().is_some_and(|s| s.fall > 0.5) || !world.craters.is_empty();
    if capture.crucible && !struck {
        let best = world.entities.iter().filter_map(|e| Some((world.charge(e.id)?, e.pos))).max_by(|a, b| a.0.total_cmp(&b.0));
        *since = best.map(|b| b.1).or(*since);
    } else if let Some(sun) = world.suns.first() {
        *since = Some(sun.at);
    } else if capture.launch.is_some_and(|t| time.elapsed_secs() > t - 4.0) {
        *since = Some(world.map.base_sites()[1]);
    }
    if let Some(at) = *since {
        rig.focus = Vec2::new(at.x, at.y);
    }
}

fn shoot(mut commands: Commands, mut capture: ResMut<Capture>, time: Res<Time<Real>>) {
    let Some(path) = capture.path.clone() else { return };
    let due = capture.settle + capture.more.first().copied().unwrap_or(0.0);
    if capture.taken || time.elapsed_secs() < due {
        return;
    }
    if !capture.more.is_empty() {
        let after = capture.more.remove(0);
        let name = format!("{}_{after}.png", path.with_extension("").display());
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(name));
        return;
    }
    capture.taken = true;
    info!("frame time {:.1} ms", time.delta_secs() * 1000.0);
    commands
        .spawn(Screenshot::primary_window())
        .observe(save_to_disk(path))
        .observe(|_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
            exit.write(AppExit::Success);
        });
}

fn measure(
    capture: Res<Capture>,
    time: Res<Time<Real>>,
    mut frames: Local<Vec<f32>>,
    meshes: Query<&ViewVisibility, With<Mesh3d>>,
    mut exit: MessageWriter<AppExit>,
) {
    if time.elapsed_secs() < capture.settle {
        return;
    }
    frames.push(time.delta_secs() * 1000.0);
    if time.elapsed_secs() > capture.settle + capture.span {
        // Where in the run the slow frames are.
        let (mut at, mut worst) = (0.0, Vec::new());
        for ms in frames.iter() {
            let second = (at / 500.0) as usize;
            worst.resize(worst.len().max(second + 1), 0.0f32);
            worst[second] = worst[second].max(*ms);
            at += ms;
        }
        info!("worst of each half second: {worst:.0?}");
        let visible = meshes.iter().filter(|v| v.get()).count();
        info!("frame: {}; {visible} of {} meshes visible", summary(&mut frames), meshes.iter().count());
        exit.write(AppExit::Success);
    }
}

fn summary(ms: &mut [f32]) -> String {
    ms.sort_by(f32::total_cmp);
    let at = |q: f32| ms.get(((ms.len() as f32 - 1.0) * q) as usize).copied().unwrap_or(0.0);
    let mean = ms.iter().sum::<f32>() / ms.len().max(1) as f32;
    format!("mean {mean:.2}, p50 {:.2}, p99 {:.2}, worst {:.2} ms over {}", at(0.5), at(0.99), at(1.0), ms.len())
}
