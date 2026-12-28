//! Off-screen rendering and prepared situations for screenshots.

use bevy::camera::{ImageRenderTarget, RenderTarget};
use bevy::input::ButtonState;
use bevy::input::gamepad::{GamepadConnection, GamepadConnectionEvent, RawGamepadButtonChangedEvent, RawGamepadEvent};
use bevy::input::mouse::MouseButtonInput;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy::window::CursorMoved;
use dryline_hud::camera::View;
use dryline_hud::{Rig, Screen, Setup, StartMatch};
use dryline_sim::{Command, EntityId, Kind, PlayerId, StructureKind, Tile, UnitKind, V2, World};
use dryline_view::{MainCamera, Sim};

#[derive(Resource)]
pub struct Canvas(pub Handle<Image>);

/// Window scale factor to imitate, as on a high-density screen.
#[derive(Resource, Clone, Copy)]
struct Density(f32);

pub fn offscreen(size: UVec2, density: f32) -> impl Plugin {
    move |app: &mut App| {
        app.insert_resource(Density(density)).add_systems(PreStartup, move |mut commands: Commands, mut images: ResMut<Assets<Image>>| {
            let image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
            commands.insert_resource(Canvas(images.add(image)));
        })
        .add_systems(PostStartup, retarget);
    }
}

fn retarget(mut commands: Commands, canvas: Res<Canvas>, density: Res<Density>, camera: Single<Entity, With<MainCamera>>) {
    let target = ImageRenderTarget { handle: canvas.0.clone(), scale_factor: density.0 };
    commands.entity(*camera).insert(RenderTarget::Image(target));
}

/// Input as a player's hardware would report it.
pub fn move_cursor(world: &mut bevy::ecs::world::World, position: Vec2) {
    world.write_message(CursorMoved { window: Entity::PLACEHOLDER, position, delta: None });
}

pub fn mouse(world: &mut bevy::ecs::world::World, button: MouseButton, down: bool) {
    let state = if down { ButtonState::Pressed } else { ButtonState::Released };
    world.write_message(MouseButtonInput { button, state, window: Entity::PLACEHOLDER });
}

pub fn key(world: &mut bevy::ecs::world::World, key_code: KeyCode, down: bool) {
    use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
    let state = if down { ButtonState::Pressed } else { ButtonState::Released };
    world.write_message(KeyboardInput {
        key_code,
        logical_key: Key::Unidentified(NativeKey::Unidentified),
        state,
        text: None,
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
}

fn run(sim: &mut World, ticks: u32) {
    for _ in 0..ticks {
        sim.step(&[]);
    }
}

fn command(sim: &mut World, c: Command) {
    sim.step(&[(PlayerId(0), c)]);
}

/// The legal site nearest to the Anchor.
pub fn site(sim: &World, kind: StructureKind) -> Option<Tile> {
    let base = sim.entities.iter().find(|e| e.owner == PlayerId(0) && e.kind == Kind::Structure(StructureKind::Anchor))?;
    let c = Tile::containing(base.pos);
    let mut spots: Vec<Tile> = (-12..=12).flat_map(|y| (-12..=12).map(move |x| Tile::new(c.x + x, c.y + y))).collect();
    spots.sort_by_key(|t| (t.x - c.x).pow(2) + (t.y - c.y).pow(2));
    // Leave a lane around the base so units can pass.
    spots.into_iter().find(|&t| (t.x - c.x).abs().max((t.y - c.y).abs()) >= 3 && sim.can_place(PlayerId(0), kind, t).is_ok())
}

fn raise(sim: &mut World, kind: StructureKind) {
    command(sim, Command::Build(Kind::Structure(kind)));
    for _ in 0..40 {
        run(sim, 100);
        if sim.players[0].structure_job.is_some_and(|j| j.ready) {
            break;
        }
    }
    if let Some(at) = site(sim, kind) {
        command(sim, Command::Place { kind, at });
        run(sim, 100);
    }
}

fn own(sim: &World, kind: Kind) -> Vec<EntityId> {
    sim.entities.iter().filter(|e| e.owner == PlayerId(0) && e.kind == kind).map(|e| e.id).collect()
}

/// A developed base: every building, a few machines, jobs under way.
fn develop(sim: &mut World) {
    use StructureKind::*;
    sim.players[0].credits = 60_000;
    // The computer player sits still so the picture is repeatable.
    sim.players[1].is_ai = false;
    sim.players[1].credits = 0;
    sim.players[0].is_ai = false;
    for kind in [Vane, Kiln, Vane, Foundry, Spire, Lance] {
        raise(sim, kind);
    }
    for unit in [UnitKind::Mastiff, UnitKind::Jackal, UnitKind::Jackal, UnitKind::Heron, UnitKind::Mastiff] {
        command(sim, Command::Build(Kind::Unit(unit)));
    }
    run(sim, 500);
    let army: Vec<_> = sim
        .entities
        .iter()
        .filter(|e| e.owner == PlayerId(0) && matches!(e.kind, Kind::Unit(k) if k != UnitKind::Gleaner))
        .map(|e| e.id)
        .collect();
    let base = sim.map.base_sites()[0];
    command(sim, Command::Move { units: army, to: base + V2::new(5.0, 6.0) });
    run(sim, 200);
    command(sim, Command::Build(Kind::Unit(UnitKind::Mastiff)));
    command(sim, Command::Build(Kind::Unit(UnitKind::Mastiff)));
    command(sim, Command::Build(Kind::Unit(UnitKind::Jackal)));
    run(sim, 90);
    sim.players[0].credits = 2150;
}

/// Adds a Crucible to a base that has everything it needs.
fn add_crucible(sim: &mut World) {
    sim.players[0].credits = 60_000;
    raise(sim, StructureKind::Vane);
    raise(sim, StructureKind::Crucible);
}

/// Waits for its charge.
fn charge_up(sim: &mut World) {
    let id = own(sim, Kind::Structure(StructureKind::Crucible))[0];
    for _ in 0..80 {
        if sim.can_kindle(PlayerId(0), id) {
            return;
        }
        run(sim, 100);
    }
    println!("the Crucible did not charge: {:?}", sim.charge(id));
}

/// From a bare base to a charged Crucible.
pub fn arm(sim: &mut World) {
    use StructureKind::*;
    sim.players[0].credits = 60_000;
    (sim.players[0].is_ai, sim.players[1].is_ai) = (false, false);
    for kind in [Vane, Kiln, Vane, Foundry, Spire] {
        raise(sim, kind);
    }
    add_crucible(sim);
    charge_up(sim);
}

#[derive(Resource)]
struct Plan {
    scene: String,
    path: String,
    frame: u32,
    saved: Option<u32>,
}

pub fn plugin(scene: String, path: String) -> impl Plugin {
    move |app: &mut App| {
        app.insert_resource(Plan { scene: scene.clone(), path: path.clone(), frame: 0, saved: None })
            .add_systems(First, direct);
    }
}

/// Screen position of a map point with the current camera.
pub fn on_screen(world: &mut bevy::ecs::world::World, p: V2, lift: f32) -> Vec2 {
    let at = world.resource::<Sim>().ground(p) + Vec3::Y * lift;
    world.resource::<View>().project(at).unwrap_or_default()
}

fn direct(world: &mut bevy::ecs::world::World) {
    let (scene, frame) = {
        let mut plan = world.resource_mut::<Plan>();
        plan.frame += 1;
        (plan.scene.clone(), plan.frame)
    };
    if let Some(saved) = world.resource::<Plan>().saved {
        if frame > saved + 20 {
            world.write_message(AppExit::Success);
        }
        return;
    }
    if frame == 3 && scene != "menu" {
        let setup = *world.resource::<Setup>();
        world.write_message(StartMatch(setup));
    }
    if frame == 8 {
        prepare(world, &scene);
    }
    if frame >= 8 {
        act(world, &scene, frame);
    }
    if frame == 90 {
        let image = world.resource::<Canvas>().0.clone();
        let path = world.resource::<Plan>().path.clone();
        world
            .spawn(Screenshot::image(image))
            .observe(save_to_disk(path))
            .observe(|_: On<ScreenshotCaptured>, mut plan: ResMut<Plan>| plan.saved = Some(plan.frame));
    }
    if frame > 600 {
        world.write_message(AppExit::error());
    }
}

fn prepare(world: &mut bevy::ecs::world::World, scene: &str) {
    if matches!(scene, "menu" | "start") {
        return;
    }
    let mut sim = world.resource_mut::<Sim>();
    let sim = &mut sim.world;
    match scene {
        "victory" => {
            sim.entities.retain(|e| e.owner == PlayerId(0));
            run(sim, 2);
        }
        "defeat" => {
            sim.entities.retain(|e| e.owner != PlayerId(0));
            run(sim, 2);
        }
        _ => {
            develop(sim);
            if scene == "storm" {
                // The first front rises after two minutes; let it close in.
                while sim.storm.is_none() {
                    run(sim, 10);
                }
                run(sim, 100);
                let base = sim.map.base_sites()[0];
                if let Some(storm) = &mut sim.storm {
                    storm.center = base + V2::new(22.0, 6.0);
                    storm.velocity = V2::new(-1.7, -0.3);
                }
            }
            if scene.starts_with("queue") {
                sim.players[0].credits = 20_000;
                for _ in 0..4 {
                    command(sim, Command::Build(Kind::Unit(UnitKind::Gleaner)));
                }
                run(sim, 2400);
                for e in &mut sim.entities {
                    if e.owner == PlayerId(0) && e.kind == Kind::Unit(UnitKind::Gleaner) {
                        e.cargo = dryline_sim::GLEANER_CAPACITY;
                    }
                }
                let kiln = own(sim, Kind::Structure(StructureKind::Kiln))[0];
                for _ in 0..200 {
                    if sim.dock_queue(kiln).len() > 3 {
                        break;
                    }
                    run(sim, 5);
                }
                println!("queue: {:?}", sim.dock_queue(kiln));
            }
            if scene.starts_with("sun") {
                add_crucible(sim);
                run(sim, 2000);
                if scene == "sun-aim" || scene == "sun-ready" {
                    charge_up(sim);
                }
                if scene == "sun-fall" {
                    let at = sim.map.base_sites()[0] + V2::new(5.0, 3.0);
                    let from = sim.map.base_sites()[1];
                    sim.suns.push(dryline_sim::SmallSun { owner: PlayerId(1), from, at, prev_at: at, fall: 0.35 });
                }
                sim.players[0].credits = 4100;
            }
            if scene == "low" {
                for id in own(sim, Kind::Structure(StructureKind::Vane)) {
                    command(sim, Command::Sell(id));
                }
                command(sim, Command::Build(Kind::Structure(StructureKind::Lance)));
                run(sim, 60);
            }
            if scene == "place" || scene == "refuse" {
                command(sim, Command::Build(Kind::Structure(StructureKind::Kiln)));
                run(sim, 700);
            }
            if scene == "army" {
                command(sim, Command::Build(Kind::Structure(StructureKind::Lance)));
                run(sim, 50);
            }
        }
    }
}

fn act(world: &mut bevy::ecs::world::World, scene: &str, frame: u32) {
    let base = world.resource::<Sim>().world.map.base_sites()[0];
    let click = |world: &mut bevy::ecs::world::World, at: Vec2, button: MouseButton, start: u32| {
        if frame == start {
            move_cursor(world, at);
        } else if frame == start + 2 {
            mouse(world, button, true);
        } else if frame == start + 4 {
            mouse(world, button, false);
        }
    };
    let size = world.resource::<View>().size;
    let find = |world: &mut bevy::ecs::world::World, kind: Kind| {
        let sim = world.resource::<Sim>();
        sim.world.entities.iter().find(|e| e.owner == sim.local && e.kind == kind).map(|e| (e.pos, e.id))
    };
    match scene {
        "army" => {
            // Drag a box over the whole neighbourhood, then point at the ground.
            if frame == 10 {
                move_cursor(world, size * Vec2::new(0.12, 0.14));
            }
            if frame == 12 {
                mouse(world, MouseButton::Left, true);
            }
            if frame == 16 {
                move_cursor(world, size * Vec2::new(0.88, 0.68));
            }
            if frame == 20 {
                mouse(world, MouseButton::Left, false);
            }
            if frame == 30 {
                let at = on_screen(world, base + V2::new(9.0, 3.0), 0.0);
                move_cursor(world, at);
            }
            if frame == 60 {
                mouse(world, MouseButton::Right, true);
            }
            if frame == 62 {
                mouse(world, MouseButton::Right, false);
            }
        }
        "box" => {
            if frame == 10 {
                move_cursor(world, size * Vec2::new(0.3, 0.3));
            }
            if frame == 12 {
                mouse(world, MouseButton::Left, true);
            }
            if frame == 16 {
                move_cursor(world, size * Vec2::new(0.72, 0.7));
            }
        }
        "base" => {
            if let Some((pos, _)) = find(world, Kind::Structure(StructureKind::Foundry)) {
                if frame == 10 {
                    let at = on_screen(world, pos, 0.8);
                    move_cursor(world, at);
                }
                if frame == 12 {
                    mouse(world, MouseButton::Left, true);
                }
                if frame == 14 {
                    mouse(world, MouseButton::Left, false);
                }
                // Hover a card to show its tooltip.
                if frame == 40 {
                    let scale = size.y / 720.0;
                    move_cursor(world, size - Vec2::new(130.0, 150.0) * scale);
                }
            }
        }
        "sun" | "sun-ready" => {
            if let Some((pos, _)) = find(world, Kind::Structure(StructureKind::Crucible)) {
                let at = on_screen(world, pos, 0.8);
                click(world, at, MouseButton::Left, 10);
                if frame == 40 {
                    let scale = size.y / 720.0;
                    move_cursor(world, size - Vec2::new(50.0, 150.0) * scale);
                }
            }
        }
        "sun-aim" => {
            if frame == 10 || frame == 12 {
                key(world, KeyCode::KeyM, frame == 10);
            }
            if frame == 20 {
                let at = on_screen(world, base + V2::new(8.0, 5.0), 0.0);
                move_cursor(world, at);
            }
        }
        "queue" => {
            if let Some((pos, _)) = find(world, Kind::Structure(StructureKind::Kiln)) {
                let at = on_screen(world, pos, 0.8);
                click(world, at, MouseButton::Left, 10);
            }
        }
        "queue-gleaner" => {
            let sim = &world.resource::<Sim>().world;
            let second = own(sim, Kind::Structure(StructureKind::Kiln)).first().and_then(|&k| sim.dock_queue(k).get(1).copied());
            if let Some(pos) = second.and_then(|id| sim.entity(id)).map(|e| e.pos) {
                let at = on_screen(world, pos, 0.35);
                click(world, at, MouseButton::Left, 10);
            }
        }
        "gleaner" => {
            if let Some((pos, _)) = find(world, Kind::Unit(UnitKind::Gleaner)) {
                if frame == 10 {
                    world.resource_mut::<Rig>().focus = Vec2::new(pos.x, pos.y);
                }
                if frame >= 40 {
                    let pos = find(world, Kind::Unit(UnitKind::Gleaner)).map_or(pos, |f| f.0);
                    let at = on_screen(world, pos, 0.35);
                    click(world, at, MouseButton::Left, 40);
                }
            }
        }
        "place" => {
            if frame == 10 {
                key(world, KeyCode::KeyX, true);
            }
            if frame == 12 {
                key(world, KeyCode::KeyX, false);
            }
            if frame == 20 {
                let tile = site(&world.resource::<Sim>().world, StructureKind::Kiln);
                if let Some(t) = tile {
                    let at = on_screen(world, t.center() + V2::new(1.0, 0.5), 0.0);
                    move_cursor(world, at);
                }
            }
        }
        "refuse" => {
            if frame == 10 {
                key(world, KeyCode::KeyX, true);
            }
            if frame == 12 {
                key(world, KeyCode::KeyX, false);
            }
            if frame == 20 {
                let at = on_screen(world, base + V2::new(1.0, 0.5), 0.0);
                move_cursor(world, at);
            }
        }
        "radial" | "pad" => {
            if frame == 9 {
                let pad = world.spawn_empty().id();
                world.insert_resource(Pad(pad));
                let connection = GamepadConnection::Connected { name: "test".into(), vendor_id: None, product_id: None };
                world.write_message(GamepadConnectionEvent { gamepad: pad, connection });
            }
            let button = if scene == "radial" { GamepadButton::North } else { GamepadButton::DPadUp };
            if frame == 14 || frame == 16 {
                let pad = world.resource::<Pad>().0;
                let value = if frame == 14 { 1.0 } else { 0.0 };
                world.write_message(RawGamepadEvent::Button(RawGamepadButtonChangedEvent { gamepad: pad, button, value }));
            }
        }
        "pause" => {
            if frame == 40 {
                world.resource_mut::<NextState<Screen>>().set(Screen::Paused);
            }
        }
        _ => {}
    }
}

#[derive(Resource)]
struct Pad(Entity);
