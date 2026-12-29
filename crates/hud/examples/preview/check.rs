//! Scripted run through real input: select, move, build a Vane, place it.

use bevy::input::gamepad::{GamepadConnection, GamepadConnectionEvent, RawGamepadButtonChangedEvent, RawGamepadEvent};
use bevy::prelude::*;
use dryline_hud::{Screen, Setup, StartMatch};
use dryline_sim::{Kind, StructureKind, UnitKind, V2};
use dryline_view::{Selection, Sim};

use crate::scenes::{arm, key, mouse, move_cursor, on_screen, site};

#[derive(Resource, Default)]
struct Script {
    step: usize,
    wait: u32,
    total: u32,
    target: V2,
    pad: Option<Entity>,
    tick: u64,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Script>().add_systems(First, drive);
}

/// A step returns true once its condition holds.
type Step = (&'static str, fn(&mut World, u32) -> bool);

fn tank(world: &mut World) -> Option<(dryline_sim::EntityId, V2)> {
    let sim = world.resource::<Sim>();
    sim.world
        .entities
        .iter()
        .find(|e| e.owner == sim.local && e.kind == Kind::Unit(UnitKind::Mastiff))
        .map(|e| (e.id, e.pos))
}

fn click(world: &mut World, frame: u32, at: Vec2, button: MouseButton) {
    match frame {
        1 => move_cursor(world, at),
        3 => mouse(world, button, true),
        5 => mouse(world, button, false),
        _ => {}
    }
}

/// Centre of the Vane card in the tray.
fn vane_card(world: &mut World) -> Vec2 {
    let name = format!("card {:?}", Kind::Structure(StructureKind::Vane));
    let mut cards = world.query::<(&Name, &ComputedNode, &UiGlobalTransform)>();
    // The other one, in the gamepad's wheel, is hidden and has no size.
    let shown = cards.iter(world).find(|(n, node, _)| n.as_str() == name && node.size.x > 0.0);
    let at = shown.map_or(Vec2::ZERO, |(_, _, at)| at.translation);
    let size = world.resource::<dryline_hud::camera::View>().size;
    // Nodes are in pixels, the cursor in window units.
    at * size.x / world.resource::<Assets<Image>>().get(&world.resource::<crate::scenes::Canvas>().0).map_or(size.x, |i| i.width() as f32)
}

const STEPS: &[Step] = &[
    ("start a match", |world, frame| {
        if frame == 2 {
            let setup = *world.resource::<Setup>();
            world.write_message(StartMatch(setup));
        }
        frame > 20 && *world.resource::<State<Screen>>().get() == Screen::Playing
    }),
    ("select a tank by clicking it", |world, frame| {
        let Some((id, pos)) = tank(world) else { return false };
        let at = on_screen(world, pos, 0.35);
        click(world, frame, at, MouseButton::Left);
        world.resource::<Selection>().0 == [id]
    }),
    ("order it to move with the right button", |world, frame| {
        if frame == 1 {
            let target = tank(world).map_or_default(|t| t.1) + V2::new(3.0, 2.0);
            world.resource_mut::<Script>().target = target;
        }
        let target = world.resource::<Script>().target;
        let at = on_screen(world, target, 0.0);
        click(world, frame, at, MouseButton::Right);
        frame > 6 && tank(world).is_some_and(|t| t.1.distance(target) < 0.8)
    }),
    ("queue a Vane from the build tray", |world, frame| {
        let at = vane_card(world);
        click(world, frame, at, MouseButton::Left);
        world.resource::<Sim>().world.players[0].structure_job.is_some_and(|j| j.kind == Kind::Structure(StructureKind::Vane))
    }),
    ("wait for it to be ready", |world, _| {
        world.resource::<Sim>().world.players[0].structure_job.is_some_and(|j| j.ready)
    }),
    ("open the placement ghost with its hotkey", |world, frame| {
        if frame == 1 {
            key(world, KeyCode::KeyZ, true);
        }
        if frame == 3 {
            key(world, KeyCode::KeyZ, false);
        }
        frame > 4
    }),
    ("place it on bedrock", |world, frame| {
        let Some(tile) = site(&world.resource::<Sim>().world, StructureKind::Vane) else {
            return world.resource::<Sim>().world.players[0].structure_job.is_none();
        };
        if frame < 8 {
            let at = on_screen(world, tile.center() + V2::new(0.5, 0.5), 0.0);
            click(world, frame, at, MouseButton::Left);
        }
        let sim = world.resource::<Sim>();
        sim.world.entities.iter().any(|e| e.owner == sim.local && e.kind == Kind::Structure(StructureKind::Vane))
    }),
    ("take the army with Tab and attack-move with A", |world, frame| {
        match frame {
            1 => key(world, KeyCode::Tab, true),
            3 => key(world, KeyCode::Tab, false),
            5 => key(world, KeyCode::KeyA, true),
            7 => key(world, KeyCode::KeyA, false),
            _ => {}
        }
        if frame == 8 {
            let target = tank(world).map_or_default(|t| t.1) + V2::new(1.0, -5.0);
            world.resource_mut::<Script>().target = target;
        }
        let target = world.resource::<Script>().target;
        if frame >= 8 {
            let at = on_screen(world, target, 0.0);
            click(world, frame - 8, at, MouseButton::Left);
        }
        let normal = *world.resource::<dryline_hud::Mode>() == dryline_hud::Mode::Normal;
        frame > 20 && normal && world.resource::<Selection>().0.len() == 2 && tank(world).is_some_and(|t| t.1.distance(target) < 2.5)
    }),
    ("save a group with Ctrl+1, clear, recall it", |world, frame| {
        match frame {
            1 => key(world, KeyCode::ControlLeft, true),
            3 => key(world, KeyCode::Digit1, true),
            5 => key(world, KeyCode::Digit1, false),
            7 => key(world, KeyCode::ControlLeft, false),
            9 => key(world, KeyCode::Escape, true),
            11 => key(world, KeyCode::Escape, false),
            13 => assert!(world.resource::<Selection>().0.is_empty()),
            15 => key(world, KeyCode::Digit1, true),
            17 => key(world, KeyCode::Digit1, false),
            _ => {}
        }
        frame > 18 && world.resource::<Selection>().0.len() == 2
    }),
    ("open the radial menu on a gamepad and queue a Vane", |world, frame| {
        if frame == 1 {
            let pad = world.spawn_empty().id();
            world.resource_mut::<Script>().pad = Some(pad);
            let connection = GamepadConnection::Connected { name: "test".into(), vendor_id: None, product_id: None };
            world.write_message(GamepadConnectionEvent { gamepad: pad, connection });
        }
        let Some(gamepad) = world.resource::<Script>().pad else { return false };
        let mut press = |button, value| {
            world.write_message(RawGamepadEvent::Button(RawGamepadButtonChangedEvent { gamepad, button, value }));
        };
        // Sector 0 is the Vane.
        match frame {
            5 => press(GamepadButton::North, 1.0),
            7 => press(GamepadButton::North, 0.0),
            9 => press(GamepadButton::South, 1.0),
            11 => press(GamepadButton::South, 0.0),
            13 => press(GamepadButton::East, 1.0),
            15 => press(GamepadButton::East, 0.0),
            _ => {}
        }
        frame > 20 && world.resource::<Sim>().world.players[0].structure_job.is_some()
    }),
    ("pause with Start, which freezes the match", |world, frame| {
        let Some(gamepad) = world.resource::<Script>().pad else { return false };
        if frame == 1 || frame == 3 {
            let value = if frame == 1 { 1.0 } else { 0.0 };
            let button = GamepadButton::Start;
            world.write_message(RawGamepadEvent::Button(RawGamepadButtonChangedEvent { gamepad, button, value }));
        }
        if frame == 10 {
            world.resource_mut::<Script>().tick = world.resource::<Sim>().world.tick;
        }
        if frame < 40 {
            return false;
        }
        assert_eq!(*world.resource::<State<Screen>>().get(), Screen::Paused);
        assert_eq!(world.resource::<Sim>().world.tick, world.resource::<Script>().tick);
        true
    }),
    ("restart from the pause screen", |world, frame| {
        if frame == 1 {
            let setup = *world.resource::<Setup>();
            world.write_message(StartMatch(setup));
        }
        let fresh = world.resource::<Sim>().world.tick < world.resource::<Script>().tick;
        frame > 20 && fresh && world.resource::<Selection>().0.is_empty()
    }),
    ("charge a Crucible, aim with M and launch with a click", |world, frame| {
        if frame == 1 {
            arm(&mut world.resource_mut::<Sim>().world);
        }
        if frame == 10 || frame == 12 {
            key(world, KeyCode::KeyM, frame == 10);
        }
        if frame == 14 {
            assert!(matches!(*world.resource::<dryline_hud::Mode>(), dryline_hud::Mode::Kindle(_)));
            let target = world.resource::<Sim>().world.map.base_sites()[0] + V2::new(8.0, 5.0);
            world.resource_mut::<Script>().target = target;
        }
        let target = world.resource::<Script>().target;
        if frame > 14 {
            let at = on_screen(world, target, 0.0);
            click(world, frame - 14, at, MouseButton::Left);
        }
        let aimed = *world.resource::<dryline_hud::Mode>() == dryline_hud::Mode::Normal;
        frame > 22 && aimed && world.resource::<Sim>().world.suns.first().is_some_and(|s| s.at.distance(target) < 1.0)
    }),
    ("the Small Sun lands and leaves a crater", |world, _| {
        let sim = world.resource::<Sim>();
        sim.world.suns.is_empty() && sim.world.craters.len() == 1
    }),
];

fn drive(world: &mut World) {
    let (step, frame, total) = {
        let mut s = world.resource_mut::<Script>();
        s.wait += 1;
        s.total += 1;
        (s.step, s.wait, s.total)
    };
    let Some(&(name, run)) = STEPS.get(step) else {
        println!("check passed in {total} frames");
        world.write_message(AppExit::Success);
        return;
    };
    if run(world, frame) {
        println!("ok: {name}");
        let mut s = world.resource_mut::<Script>();
        (s.step, s.wait) = (s.step + 1, 0);
    } else if frame > 3000 {
        println!("FAILED: {name}");
        let near = tank(world).map(|t| t.1);
        let (sim, script) = (&world.resource::<Sim>().world, world.resource::<Script>());
        let selected = world.resource::<Selection>().0.len();
        let mode = *world.resource::<dryline_hud::Mode>();
        println!("  tick {}, {selected} selected, tank at {near:?}, target {:?}, {mode:?}", sim.tick, script.target);
        world.write_message(AppExit::error());
    }
}
