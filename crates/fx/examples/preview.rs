//! Every effect on a flat test ground.
//!
//! Keys: 1 jackal, 2 mastiff, 3 heron, 4 lance, 5 jackal dies, 6 mastiff dies,
//! 7 kiln dies, 8 lightning, 9 glass forms, H harvest, M drive, K place,
//! G delivery, B battle, F lightning in the fog, R bring the dead back.
//!
//! Also strike_structure, strike_vane and late_death, and for the Small Sun:
//! crucible (charged, launches nothing), launch and sunfall (the whole flight from
//! ignition, onto bare ground or a crowd of buildings), burst (the same, joined
//! two seconds before the end) and crater. `--storm` puts the whole
//! stage inside a full grown storm and wears the units down.
//!
//! `--effect NAME --screenshot PATH [--at SECONDS]` renders one frame,
//! `--effect NAME --series PREFIX --times 0.05,0.2,0.6` several,
//! `--bench [COUNT]` measures frame time with COUNT live particles.

use std::time::{Duration, Instant};

use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::diagnostic::RenderDiagnosticsPlugin;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::time::TimeUpdateStrategy;
use bevy::window::{PresentMode, WindowResolution};
use bevy::winit::{UpdateMode, WinitSettings};

use dryline_fx::effects::Fx;
use dryline_fx::particles::render::FrameInstances;
use dryline_fx::particles::{Particle, Shape};
use dryline_fx::{AudioSettings, CameraShake, FxPlugin, FxSystems, SunShow};
use dryline_sim::{
    Activity, Entity as Actor, EntityId, Event, Faction, Ground, Kind, PlayerId, SmallSun, Crater, StructureKind, Storm, Tile,
    UnitKind, V2, World, stats,
};
use dryline_sim::sun::FALL;
use dryline_view::missile::PAD;
use dryline_view::{MainCamera, Sim, SimEntity, SimEvent};

const STAGE: Vec3 = Vec3::new(17.0, 0.0, 17.0);
const DT: f32 = 1.0 / 60.0;
/// Frames before a capture starts, for shaders to compile and models to load.
const WARMUP: u32 = 90;

const JACKAL: u32 = 1;
const MASTIFF: u32 = 2;
const HERON: u32 = 3;
const LANCE: u32 = 4;
const GLEANER: u32 = 5;
const KILN: u32 = 6;
const VICTIM: u32 = 7;
const DRIVER: u32 = 8;
const ROCKDRIVER: u32 = 9;
const VANE: u32 = 10;
const CRUCIBLE: u32 = 11;
/// First of the buildings put up for the sun to fall on.
const CROWD: u32 = 100;

#[derive(Resource, Default)]
struct Script {
    effect: Option<String>,
    shots: Vec<(f32, String)>,
    bench: Option<usize>,
    distance: f32,
    frame: u32,
    taken: usize,
    pending: Vec<String>,
    driving: bool,
    harvesting: bool,
    storm: bool,
    samples: Vec<f32>,
    /// Most particles alive while sampling.
    peak: usize,
    clock: Option<Instant>,
}

fn args() -> Script {
    let mut s = Script { distance: 14.0, ..default() };
    let mut path = None;
    let mut prefix = None;
    let (mut at, mut times) = (0.3_f32, vec![]);
    let mut it = std::env::args().skip(1).peekable();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--effect" => s.effect = it.next(),
            "--screenshot" => path = it.next(),
            "--series" => prefix = it.next(),
            "--at" => at = it.next().and_then(|v| v.parse().ok()).unwrap_or(at),
            "--times" => times = it.next().unwrap_or_default().split(',').filter_map(|v| v.parse().ok()).collect(),
            "--distance" => s.distance = it.next().and_then(|v| v.parse().ok()).unwrap_or(14.0),
            "--storm" => s.storm = true,
            "--bench" => s.bench = Some(it.peek().and_then(|v| v.parse().ok()).unwrap_or(20_000)),
            _ => {}
        }
    }
    if let Some(path) = path {
        s.shots.push((at, path));
    }
    if let Some(prefix) = prefix {
        s.shots = times.iter().map(|&t| (t, format!("{prefix}_{:04}.png", (t * 1000.0) as u32))).collect();
    }
    s
}

fn main() {
    let script = args();
    let capturing = !script.shots.is_empty();
    let bench = script.bench.is_some();
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(AssetPlugin { file_path: "../../assets".into(), ..default() })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Dryline fx preview".into(),
                    // Unattended runs must not take the keyboard from a player.
                    focused: !(capturing || bench),
                    resolution: WindowResolution::new(1280, 720),
                    present_mode: if bench { PresentMode::AutoNoVsync } else { PresentMode::AutoVsync },
                    ..default()
                }),
                ..default()
            }),
    )
    .insert_resource(WinitSettings { focused_mode: UpdateMode::Continuous, unfocused_mode: UpdateMode::Continuous })
    .insert_resource(sim())
    .insert_resource(script)
    .add_plugins(FxPlugin)
    .insert_resource(AudioSettings { master: if capturing || bench { 0.0 } else { 0.9 }, ..default() })
    .add_systems(Startup, setup)
    .add_systems(Update, (keys, run_script, animate).chain().before(FxSystems))
    .add_systems(Update, (camera_shake, missiles).after(FxSystems));
    // Fixed steps, so a frame time means the same thing on every machine.
    if capturing || bench {
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(DT)));
    }
    if capturing {
        app.add_systems(Last, capture);
    }
    if bench {
        app.add_plugins((FrameTimeDiagnosticsPlugin::default(), RenderDiagnosticsPlugin)).add_systems(Last, measure);
    }
    app.run();
}

fn actor(id: u32, owner: u8, kind: Kind, x: f32, z: f32, facing: f32) -> Actor {
    let pos = V2::new(x, z);
    Actor {
        id: EntityId(id),
        owner: PlayerId(owner),
        kind,
        pos,
        prev_pos: pos,
        facing,
        prev_facing: facing,
        aim: facing,
        hp: stats(kind).hp,
        activity: Activity::Idle,
        cargo: 0,
        rally: None,
    }
}

fn cast() -> Vec<Actor> {
    use StructureKind::{Kiln, Lance, Vane};
    use UnitKind::*;
    vec![
        actor(JACKAL, 0, Kind::Unit(Jackal), 13.5, 14.5, 0.25),
        actor(MASTIFF, 0, Kind::Unit(Mastiff), 13.5, 17.0, 0.0),
        actor(HERON, 0, Kind::Unit(Heron), 11.5, 19.5, -0.2),
        actor(LANCE, 0, Kind::Structure(Lance), 14.5, 21.0, -0.6),
        actor(GLEANER, 0, Kind::Unit(Gleaner), 17.5, 20.5, 0.0),
        actor(KILN, 0, Kind::Structure(Kiln), 17.5, 12.0, 0.0),
        actor(VICTIM, 1, Kind::Unit(Mastiff), 19.0, 17.0, std::f32::consts::PI),
        actor(DRIVER, 0, Kind::Unit(Jackal), 14.0, 18.7, 0.0),
        actor(ROCKDRIVER, 0, Kind::Unit(Mastiff), 10.0, 12.3, 0.0),
        actor(VANE, 0, Kind::Structure(Vane), 16.3, 16.2, 0.0),
    ]
}

/// The skirmish map flattened around the first base, which the fog already reveals.
fn sim() -> Sim {
    let mut world = World::skirmish(1, Faction::Meridian, Faction::Cinder);
    for y in 0..world.map.height {
        for x in 0..world.map.width {
            if let Some(cell) = world.map.get_mut(Tile::new(x, y)) {
                cell.elevation = 0.0;
                cell.ground = if y < 13 { Ground::Rock } else if y >= 20 { Ground::Dune } else { Ground::Sand };
                cell.glass = 0;
            }
        }
    }
    world.entities = cast();
    Sim { world, local: PlayerId(0), alpha: 1.0 }
}

fn model_name(kind: Kind) -> String {
    match kind {
        Kind::Unit(u) => format!("{u:?}"),
        Kind::Structure(s) => format!("{s:?}"),
    }
    .to_lowercase()
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    assets: Res<AssetServer>,
    sim: Res<Sim>,
    script: Res<Script>,
) {
    let eye = STAGE + Vec3::new(0.0, 0.8, 0.62) * script.distance;
    commands.spawn((
        Camera3d::default(),
        MainCamera,
        Projection::Perspective(PerspectiveProjection { fov: 0.7, ..default() }),
        Transform::from_translation(eye).looking_at(STAGE, Vec3::Y),
        Tonemapping::TonyMcMapface,
        Bloom::NATURAL,
        AmbientLight { color: Color::srgb(0.6, 0.65, 0.9), brightness: 900.0, ..default() },
    ));
    commands.spawn((
        DirectionalLight { color: Color::srgb(1.0, 0.82, 0.6), illuminance: 9000.0, shadow_maps_enabled: true, ..default() },
        Transform::from_xyz(8.0, 5.0, 4.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    for (z, depth, color) in [
        (6.5, 13.0, Color::srgb(0.36, 0.27, 0.22)),
        (16.5, 7.0, Color::srgb(0.72, 0.5, 0.27)),
        (32.0, 24.0, Color::srgb(0.8, 0.56, 0.28)),
    ] {
        commands.spawn((
            Mesh3d(meshes.add(Plane3d::new(Vec3::Y, Vec2::new(48.0, depth * 0.5)))),
            MeshMaterial3d(materials.add(StandardMaterial { base_color: color, perceptual_roughness: 1.0, ..default() })),
            Transform::from_xyz(16.0, 0.0, z),
        ));
    }
    for e in &sim.world.entities {
        spawn_model(&mut commands, &assets, e);
    }
}

fn spawn_model(commands: &mut Commands, assets: &AssetServer, e: &Actor) {
    let name = model_name(e.kind);
    let path = format!("models/hi/{name}.glb");
    commands.spawn((
        WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(path))),
        Transform::from_xyz(e.pos.x, 0.12, e.pos.y).with_rotation(Quat::from_rotation_y(-e.facing)),
        SimEntity(e.id),
    ));
}

fn keys(keys: Res<ButtonInput<KeyCode>>, mut script: ResMut<Script>) {
    use KeyCode::*;
    for (key, name) in [
        (Digit1, "jackal"),
        (Digit2, "mastiff"),
        (Digit3, "heron"),
        (Digit4, "lance"),
        (Digit5, "die_jackal"),
        (Digit6, "die_mastiff"),
        (Digit7, "die_kiln"),
        (Digit8, "lightning"),
        (Digit9, "glass"),
        (KeyH, "harvest"),
        (KeyM, "drive"),
        (KeyK, "place"),
        (KeyG, "delivery"),
        (KeyB, "battle"),
        (KeyF, "far_lightning"),
        (KeyR, "restore"),
    ] {
        if keys.just_pressed(key) {
            script.pending.push(name.into());
        }
    }
}

fn shot(events: &mut MessageWriter<SimEvent>, sim: &Sim, shooter: u32, to: V2, splash: f32) {
    let Some(e) = sim.world.entity(EntityId(shooter)) else { return };
    events.write(SimEvent(Event::Shot { shooter: e.id, kind: e.kind, from: e.pos, to }));
    events.write(SimEvent(Event::Impact { at: to, splash }));
}

#[allow(clippy::too_many_arguments)]
fn run_script(
    mut script: ResMut<Script>,
    mut sim: ResMut<Sim>,
    mut events: MessageWriter<SimEvent>,
    mut fx: ResMut<Fx>,
    mut commands: Commands,
    models: Query<(Entity, &SimEntity)>,
    assets: Res<AssetServer>,
    mut show: ResMut<SunShow>,
) {
    script.frame += 1;
    // Captures and benchmarks start their effect once things have settled.
    if script.frame == WARMUP && let Some(effect) = script.effect.clone() {
        script.pending.push(effect);
    }
    // Aim everyone's turret at whatever they are about to shoot.
    for e in &mut sim.world.entities {
        let target = match e.id.0 {
            JACKAL | MASTIFF => Some(V2::new(19.0, 17.0)),
            HERON => Some(V2::new(21.0, 18.0)),
            LANCE => Some(V2::new(20.0, 19.0)),
            _ => None,
        };
        if let Some(t) = target {
            e.aim = (t - e.pos).angle();
            if e.id.0 == HERON {
                e.facing = e.aim;
            }
        }
    }
    // The sun comes down and takes the crowd with it.
    let mut landed = Vec::new();
    for sun in &mut sim.world.suns {
        sun.fall += DT / FALL;
        if sun.fall >= 1.0 {
            landed.push(*sun);
        }
    }
    sim.world.suns.retain(|s| s.fall < 1.0);
    for sun in landed {
        let dead: Vec<Actor> = sim.world.entities.iter().filter(|e| e.id.0 >= CROWD && e.pos.distance(sun.at) < 7.0).cloned().collect();
        sim.world.entities.retain(|e| !dead.iter().any(|d| d.id == e.id));
        for (entity, s) in &models {
            if dead.iter().any(|d| d.id == s.0) {
                commands.entity(entity).despawn();
            }
        }
        sim.world.craters.push(Crater { at: sun.at, radius: 3.0, heat: 1.0 });
        events.write(SimEvent(Event::SunBurst { owner: sun.owner, at: sun.at, radius: 7.0 }));
        for d in dead {
            events.write(SimEvent(Event::Destroyed { id: d.id, owner: d.owner, kind: d.kind, at: d.pos }));
        }
    }
    for name in std::mem::take(&mut script.pending) {
        let victim = V2::new(19.0, 17.0);
        match name.as_str() {
            "jackal" => shot(&mut events, &sim, JACKAL, victim, 0.0),
            "mastiff" => shot(&mut events, &sim, MASTIFF, victim, 0.4),
            "heron" => shot(&mut events, &sim, HERON, V2::new(21.0, 18.0), 1.3),
            "lance" => shot(&mut events, &sim, LANCE, V2::new(20.0, 19.0), 0.0),
            "die_jackal" | "die_mastiff" | "die_kiln" => {
                let (kind, id) = match name.as_str() {
                    "die_jackal" => (Kind::Unit(UnitKind::Jackal), JACKAL),
                    "die_kiln" => (Kind::Structure(StructureKind::Kiln), KILN),
                    _ => (Kind::Unit(UnitKind::Mastiff), VICTIM),
                };
                let at = sim.world.entity(EntityId(id)).map_or(victim, |e| e.pos);
                sim.world.entities.retain(|e| e.id.0 != id);
                for (entity, s) in &models {
                    if s.0.0 == id {
                        commands.entity(entity).despawn();
                    }
                }
                events.write(SimEvent(Event::Destroyed { id: EntityId(id), owner: PlayerId(0), kind, at }));
            }
            "lightning" => {
                events.write(SimEvent(Event::Lightning { at: V2::new(18.0, 18.5) }));
            }
            "strike_structure" => {
                events.write(SimEvent(Event::Lightning { at: V2::new(17.5, 12.0) }));
            }
            "strike_vane" => {
                events.write(SimEvent(Event::Lightning { at: V2::new(16.3, 16.2) }));
            }
            "late_death" => {
                let id = EntityId(VICTIM);
                shot(&mut events, &sim, HERON, victim, 1.3);
                sim.world.entities.retain(|e| e.id != id);
                for (entity, s) in &models {
                    if s.0 == id {
                        commands.entity(entity).despawn();
                    }
                }
                let kind = Kind::Unit(UnitKind::Mastiff);
                events.write(SimEvent(Event::Destroyed { id, owner: PlayerId(1), kind, at: victim }));
            }
            "crucible" | "launch" | "sunfall" | "burst" => {
                let e = actor(CRUCIBLE, 0, Kind::Structure(StructureKind::Crucible), 12.0, 16.0, 0.0);
                spawn_model(&mut commands, &assets, &e);
                sim.world.entities.push(e);
                if name == "crucible" {
                    show.preview_charge = Some(1.0);
                    let scene = assets.load(GltfAssetLabel::Scene(0).from_asset("models/hi/missile.glb"));
                    commands.spawn((WorldAssetRoot(scene), Transform::from_xyz(12.0, PAD, 16.0)));
                }
                if name != "crucible" {
                    let (from, at) = (V2::new(12.0, 16.0), V2::new(21.0, 16.0));
                    use StructureKind::*;
                    let crowd = if name == "launch" { &[][..] } else { &[Kiln, Foundry, Vane, Lance, Spire, Lance, Vane, Lance][..] };
                    for (i, &kind) in crowd.iter().enumerate() {
                        let a = i as f32 * 0.785;
                        let r = if i % 2 == 0 { 4.5 } else { 2.6 };
                        let e = actor(CROWD + i as u32, 1, Kind::Structure(kind), at.x + a.cos() * r, at.y + a.sin() * r, 0.0);
                        spawn_model(&mut commands, &assets, &e);
                        sim.world.entities.push(e);
                    }
                    let fall = if name == "burst" { 0.8 } else { 0.0 };
                    sim.world.suns.push(SmallSun { owner: PlayerId(0), from, at, prev_at: at, fall });
                    events.write(SimEvent(Event::SunKindled { owner: PlayerId(0), from, at }));
                }
            }
            "crater" => {
                sim.world.craters.push(Crater { at: V2::new(18.0, 17.0), radius: 3.0, heat: 1.0 });
            }
            "far_lightning" => {
                events.write(SimEvent(Event::Lightning { at: V2::new(30.0, 12.0) }));
            }
            "glass" => {
                for (x, y) in [(17, 17), (18, 17), (18, 18), (19, 18)] {
                    events.write(SimEvent(Event::GlassFormed { at: Tile::new(x, y), amount: 200 }));
                }
            }
            "harvest" => script.harvesting = !script.harvesting,
            "drive" => script.driving = !script.driving,
            "place" => {
                events.write(SimEvent(Event::StructurePlaced {
                    id: EntityId(KILN),
                    owner: PlayerId(0),
                    kind: StructureKind::Kiln,
                }));
            }
            "delivery" => {
                events.write(SimEvent(Event::GlassDelivered { owner: PlayerId(0), amount: 500 }));
            }
            "battle" => {
                for (i, to) in [(JACKAL, victim), (MASTIFF, victim), (HERON, V2::new(21.0, 15.0)), (LANCE, V2::new(20.0, 19.0))] {
                    shot(&mut events, &sim, i, to, if i == HERON { 1.3 } else { 0.0 });
                }
                script.pending.extend(["die_mastiff".into(), "lightning".into()]);
                script.driving = true;
                script.harvesting = true;
            }
            "restore" => {
                for e in cast() {
                    if sim.world.entity(e.id).is_none() {
                        spawn_model(&mut commands, &assets, &e);
                        sim.world.entities.push(e);
                    }
                }
                sim.world.entities.sort_by_key(|e| e.id);
            }
            "stress" => fill(&mut fx, 20_000),
            other => warn!("no effect called {other}"),
        }
    }
}

/// Long-lived particles of every kind spread over the view.
fn fill(fx: &mut Fx, count: usize) {
    let shapes = [Shape::Glow, Shape::Smoke, Shape::Smoke, Shape::Streak, Shape::Shard, Shape::Chip];
    while fx.particles.live.len() < count {
        let pos = STAGE + Vec3::new(fx.rng.signed() * 6.5, fx.rng.range(0.1, 2.0), fx.rng.signed() * 4.0);
        let shape = shapes[fx.particles.live.len() % shapes.len()];
        let vel = fx.rng.in_ball() * 0.1;
        fx.particles.spawn(Particle {
            pos,
            vel,
            life: 1e6,
            size: [0.15, 0.15],
            color: [Vec4::new(0.5, 0.35, 0.2, 0.25); 2],
            shape,
            additive: if shape == Shape::Smoke { 0.0 } else { 1.0 },
            ground: 0.0,
            softness: 0.1,
            stretch: if shape == Shape::Streak { 0.5 } else { 0.0 },
            ..default()
        });
    }
}

/// Stand-in for the sim: drives the movers and runs the Gleaner.
fn animate(
    script: Res<Script>,
    mut sim: ResMut<Sim>,
    time: Res<Time>,
    mut models: Query<(Entity, &SimEntity, &mut Transform)>,
    children: Query<&Children>,
    mut turrets: Query<(&Name, &mut Transform), Without<SimEntity>>,
) {
    let t = time.elapsed_secs();
    let storm = script.storm.then(|| Storm { center: V2::new(20.0, 17.0), velocity: V2::new(1.7, 0.0), radius: 24.0, intensity: 1.0 });
    sim.world.storm = storm;
    for e in &mut sim.world.entities {
        e.prev_pos = e.pos;
        // Wear down whoever stands in the open, as the sim does.
        if storm.is_some() && matches!(e.kind, Kind::Unit(_)) && e.pos.y >= 13.0 {
            e.hp = (e.hp - 9.0 * time.delta_secs()).max(stats(e.kind).hp * 0.7);
        }
        if script.driving && (e.id.0 == DRIVER || e.id.0 == ROCKDRIVER) {
            let speed = if e.id.0 == DRIVER { 3.0 } else { 1.8 };
            e.pos.x += speed * time.delta_secs();
            let (from, to) = if e.id.0 == DRIVER { (13.0, 22.0) } else { (9.0, 15.0) };
            if e.pos.x > to {
                e.pos.x = from;
            }
        }
        if e.id.0 == GLEANER {
            e.activity = if script.harvesting { Activity::Harvesting } else { Activity::Idle };
            if script.harvesting {
                e.pos.x = 17.5 + (t * 0.4).sin();
            }
        }
    }
    for (root, s, mut transform) in &mut models {
        let Some(e) = sim.world.entity(s.0) else { continue };
        transform.translation.x = e.pos.x;
        transform.translation.z = e.pos.y;
        for child in children.iter_descendants(root) {
            if let Ok((name, mut local)) = turrets.get_mut(child)
                && name.as_str() == "turret"
            {
                local.rotation = Quat::from_rotation_y(-(e.aim - e.facing));
            }
        }
    }
}

#[derive(Component)]
struct Flying(PlayerId);

/// Stand-in for `models`: stands the missile wherever `view` says it is.
fn missiles(
    mut commands: Commands,
    sim: Res<Sim>,
    assets: Res<AssetServer>,
    mut models: Query<(Entity, &Flying, &mut Transform, &mut Visibility)>,
) {
    for (entity, flying, mut transform, mut shown) in &mut models {
        let Some(sun) = sim.world.suns.iter().find(|s| s.owner == flying.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        let missile = sim.missile(sun);
        *shown = if missile.is_some() { Visibility::Inherited } else { Visibility::Hidden };
        if let Some(m) = missile {
            *transform = Transform::from_translation(m.tail).with_rotation(Quat::from_rotation_arc(Vec3::Y, m.nose));
        }
    }
    for sun in &sim.world.suns {
        if !models.iter().any(|m| m.1.0 == sun.owner) {
            let scene = assets.load(GltfAssetLabel::Scene(0).from_asset("models/hi/missile.glb"));
            commands.spawn((WorldAssetRoot(scene), Flying(sun.owner), Transform::default(), Visibility::Hidden));
        }
    }
}

fn camera_shake(
    shake: Res<CameraShake>,
    script: Res<Script>,
    time: Res<Time>,
    mut camera: Single<&mut Transform, With<MainCamera>>,
) {
    let t = time.elapsed_secs() * 60.0;
    let offset = Vec3::new((t * 1.7).sin(), (t * 2.3).sin(), 0.0) * shake.0 * 0.25;
    camera.translation = STAGE + Vec3::new(0.0, 0.8, 0.62) * script.distance + offset;
}

fn capture(mut commands: Commands, mut script: ResMut<Script>, mut exit: MessageWriter<AppExit>) {
    if script.frame < WARMUP {
        return;
    }
    let since = (script.frame - WARMUP) as f32 * DT;
    if let Some((at, path)) = script.shots.get(script.taken).cloned() {
        if since + DT * 0.5 >= at {
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
            script.taken += 1;
        }
    } else if since > script.shots.last().map_or(0.0, |s| s.0) + 0.6 {
        exit.write(AppExit::Success);
    }
}

fn measure(
    mut script: ResMut<Script>,
    mut fx: ResMut<Fx>,
    store: Res<DiagnosticsStore>,
    drawn: Res<FrameInstances>,
    mut exit: MessageWriter<AppExit>,
) {
    let count = script.bench.unwrap_or(0);
    if script.frame >= 30 && count > 0 {
        fill(&mut fx, count);
    }
    let now = Instant::now();
    // "burst" lands two seconds in: watch the three seconds that start there.
    let (first, frames) = match script.effect.as_deref() {
        Some("burst") => (WARMUP + 118, 180),
        Some("launch") => (WARMUP + 60, 180),
        _ => (240, 600),
    };
    if let Some(last) = script.clock.replace(now)
        && script.frame > first
    {
        script.peak = script.peak.max(fx.particles.live.len());
        script.samples.push(now.duration_since(last).as_secs_f32() * 1000.0);
    }
    if script.samples.len() >= frames {
        let mut v = std::mem::take(&mut script.samples);
        v.sort_by(f32::total_cmp);
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        info!(
            "BENCH peak={} particles={} drawn={} frames={} mean={mean:.3}ms median={:.3}ms p95={:.3}ms max={:.3}ms",
            script.peak,
            fx.particles.live.len(),
            drawn.0.len(),
            v.len(),
            v[v.len() / 2],
            v[v.len() * 95 / 100],
            v[v.len() - 1],
        );
        for d in store.iter() {
            let path = d.path().as_str();
            if (path.ends_with("elapsed_cpu") || path.ends_with("elapsed_gpu"))
                && let Some(value) = d.average()
            {
                info!("BENCH {path} = {value:.3}ms");
            }
        }
        exit.write(AppExit::Success);
    }
}
