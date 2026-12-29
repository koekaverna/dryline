use bevy::prelude::*;
use dryline_sim::{Command, Crater, Difficulty, EntityId, Faction, Kind, PlayerId, SmallSun, StructureKind, TICK_HZ, Tile, UnitKind, V2, World};
use dryline_view::{MatchStarted, Orders, Selection, Setup, Sim, SimEvent};

use crate::build::{self, Block};
use crate::camera::{Rig, View, pan_direction};
use crate::control::{Mode, use_card};
use crate::gamepad::sector;
use crate::orders::{OrderKind, context};
use crate::pick;
use crate::session::{self, StartMatch};
use crate::strings::{Lang, bearing};
use crate::ui::hud::{clock, grouped, storm_threatens};

const ME: PlayerId = PlayerId(0);

fn sim() -> Sim {
    Sim { world: World::skirmish(1, Faction::Meridian, Faction::Cinder), local: ME, alpha: 1.0 }
}

fn mine(world: &World, kind: Kind) -> EntityId {
    world.entities.iter().find(|e| e.owner == ME && e.kind == kind).unwrap().id
}

fn view_on(at: V2) -> View {
    let mut rig = Rig::default();
    rig.focus = Vec2::new(at.x, at.y);
    View::new(&rig, Vec2::new(1280.0, 720.0))
}

#[test]
fn the_address_of_the_page_chooses_the_language() {
    assert_eq!(Lang::asked_for("?lang=en"), Some(Lang::En));
    assert_eq!(Lang::asked_for("?from=site&lang=ru"), Some(Lang::Ru));
    for other in ["", "?", "?lang=", "?lang=de", "?slang=en", "?lang=en-GB"] {
        assert_eq!(Lang::asked_for(other), None, "{other}");
    }
}

#[test]
fn projection_and_ground_ray_agree() {
    let sim = sim();
    let base = sim.world.map.base_sites()[0];
    let view = view_on(base);
    for offset in [V2::new(0.0, 0.0), V2::new(4.0, -3.0), V2::new(-5.0, 5.0)] {
        let p = base + offset;
        let screen = view.project(sim.ground(p)).unwrap();
        let back = view.ground(screen, &sim.world.map).unwrap();
        assert!(back.distance(p) < 0.1, "{p:?} came back as {back:?}");
    }
}

#[test]
fn panning_follows_the_screen_when_rotated() {
    let mut rig = Rig::default();
    rig.yaw = 0.6;
    let view = View::new(&rig, Vec2::new(1280.0, 720.0));
    let moved = pan_direction(Vec2::X, rig.yaw);
    let on_screen = view.screen_direction(V2::new(moved.x, moved.y));
    assert!(on_screen.distance(Vec2::X) < 1e-3, "{on_screen:?}");
}

#[test]
fn a_click_picks_the_unit_under_it() {
    let sim = sim();
    let id = mine(&sim.world, Kind::Unit(UnitKind::Mastiff));
    let tank = sim.world.entity(id).unwrap();
    let view = view_on(tank.pos);
    let at = view.project(sim.smooth_pos(tank) + Vec3::Y * 0.35).unwrap();
    assert_eq!(pick::pick(&sim, &view, at), Some(id));
}

#[test]
fn a_box_prefers_fighters_then_units_then_structures() {
    let sim = sim();
    let view = view_on(sim.world.map.base_sites()[0]);
    let everything = Rect::from_corners(Vec2::ZERO, view.size);
    let picked = pick::in_rect(&sim, &view, everything);
    assert_eq!(picked, pick::army(&sim));
    assert_eq!(picked.len(), 2);

    let gleaner = sim.world.entity(mine(&sim.world, Kind::Unit(UnitKind::Gleaner))).unwrap();
    let at = view.project(sim.smooth_pos(gleaner) + Vec3::Y * 0.3).unwrap();
    assert_eq!(pick::in_rect(&sim, &view, Rect::from_center_size(at, Vec2::splat(8.0))), [gleaner.id]);
}

#[test]
fn merge_toggles_one_and_extends_with_many() {
    let [a, b, c] = [1, 2, 3].map(EntityId);
    assert_eq!(pick::merge(&[a], vec![b], false), [b]);
    assert_eq!(pick::merge(&[a], vec![b], true), [a, b]);
    assert_eq!(pick::merge(&[a, b], vec![a], true), [b]);
    assert_eq!(pick::merge(&[a], vec![a, c], true), [a, c]);
}

#[test]
fn context_orders_depend_on_what_is_selected_and_clicked() {
    let sim = sim();
    let w = &sim.world;
    let gleaner = mine(w, Kind::Unit(UnitKind::Gleaner));
    let tank = mine(w, Kind::Unit(UnitKind::Mastiff));
    let at = V2::new(20.0, 20.0);

    let (kind, commands) = context(w, ME, &[tank], None, at, false).unwrap();
    assert_eq!((kind, &commands[..]), (OrderKind::Move, &[Command::Move { units: vec![tank], to: at }][..]));

    let (kind, commands) = context(w, ME, &[tank], None, at, true).unwrap();
    assert_eq!((kind, &commands[..]), (OrderKind::AttackMove, &[Command::AttackMove { units: vec![tank], to: at }][..]));

    let enemy = w.entities.iter().find(|e| e.owner != ME).unwrap().id;
    let (kind, commands) = context(w, ME, &[gleaner, tank], Some(enemy), at, false).unwrap();
    assert_eq!(kind, OrderKind::Attack);
    assert_eq!(commands[0], Command::Attack { units: vec![tank], target: enemy });
    assert_eq!(commands[1], Command::Move { units: vec![gleaner], to: at });

    let near = w.entity(gleaner).unwrap().pos;
    let glass = (-30..30)
        .flat_map(|y| (-30..30).map(move |x| Tile::containing(near + V2::new(x as f32, y as f32))))
        .find(|&t| w.map.get(t).is_some_and(|c| c.glass > 0) && w.visibility(ME, t) != dryline_sim::Visibility::Hidden);
    let glass = glass.expect("glass in sight of the base");
    let (kind, commands) = context(w, ME, &[gleaner], None, glass.center(), false).unwrap();
    assert_eq!((kind, &commands[..]), (OrderKind::Harvest, &[Command::Harvest { units: vec![gleaner], at: glass }][..]));

    let enemy_only = context(w, ME, &[enemy], None, at, false);
    assert!(enemy_only.is_none(), "enemies take no orders");
}

#[test]
fn cards_explain_why_they_are_unavailable() {
    let mut sim = sim();
    let kiln = build::card(&sim.world, ME, Kind::Structure(StructureKind::Kiln));
    assert_eq!(kiln.block, Some(Block::Missing(vec![StructureKind::Vane])));
    sim.world.players[0].credits = 100;
    let vane = build::card(&sim.world, ME, Kind::Structure(StructureKind::Vane));
    assert_eq!(vane.block, Some(Block::Credits(200)));
}

#[test]
fn a_card_queues_places_and_cancels() {
    let mut sim = sim();
    let vane = Kind::Structure(StructureKind::Vane);
    let (mut mode, mut orders) = (Mode::Normal, Orders::default());
    use_card(&sim, vane, false, 1, &mut mode, &mut orders);
    assert_eq!(orders.0, [Command::Build(vane)]);

    sim.world.step(&[(ME, Command::Build(vane))]);
    orders.0.clear();
    use_card(&sim, vane, false, 1, &mut mode, &mut orders);
    assert!(orders.0.is_empty(), "no second order while building");

    for _ in 0..200 {
        sim.world.step(&[]);
    }
    use_card(&sim, vane, false, 1, &mut mode, &mut orders);
    assert_eq!(mode, Mode::Place(StructureKind::Vane));

    use_card(&sim, vane, true, 1, &mut mode, &mut orders);
    assert_eq!((mode, &orders.0[..]), (Mode::Normal, &[Command::CancelBuild(vane)][..]));
}

/// A match with a finished Crucible, enough Vanes and an opponent who sits still.
fn with_crucible() -> (Sim, EntityId) {
    let mut sim = sim();
    sim.world.players[1].defeated = true;
    let anchor = sim.world.entity(mine(&sim.world, Kind::Structure(StructureKind::Anchor))).unwrap().clone();
    let id = EntityId(9000);
    for (n, kind) in [StructureKind::Crucible, StructureKind::Vane, StructureKind::Vane].into_iter().enumerate() {
        let pos = anchor.pos + V2::new(0.0, -4.0 * (n + 1) as f32);
        let kind = Kind::Structure(kind);
        let id = EntityId(id.0 + n as u32);
        sim.world.entities.push(dryline_sim::Entity { id, kind, pos, prev_pos: pos, hp: dryline_sim::stats(kind).hp, ..anchor.clone() });
    }
    (sim, id)
}

#[test]
fn the_crucible_card_charges_then_opens_the_aim() {
    let kind = Kind::Structure(StructureKind::Crucible);
    let (mut sim, id) = with_crucible();
    let (mut mode, mut orders) = (Mode::Normal, Orders::default());
    for _ in 0..200 {
        sim.world.step(&[]);
    }
    let card = build::card(&sim.world, ME, kind);
    assert_eq!((card.crucible, card.armed, card.stalled, card.count), (Some(id), false, false, 0));
    assert!(card.progress.is_some_and(|c| c > 0.0 && c < 0.1), "{:?}", card.progress);
    use_card(&sim, kind, false, 1, &mut mode, &mut orders);
    assert_eq!((mode, orders.0.len()), (Mode::Normal, 0), "not charged yet, and no second one either");

    for _ in 0..(dryline_sim::sun::CHARGE as u32 * dryline_sim::TICK_HZ) {
        sim.world.step(&[]);
    }
    assert!(build::card(&sim.world, ME, kind).armed);
    use_card(&sim, kind, false, 1, &mut mode, &mut orders);
    assert_eq!(mode, Mode::Kindle(id));
    use_card(&sim, kind, true, 1, &mut mode, &mut orders);
    assert_eq!((mode, orders.0.len()), (Mode::Normal, 0), "the other button puts it away");

    // The base goes dark: the card says so and stops offering the launch.
    sim.world.entities.retain(|e| e.kind != Kind::Structure(StructureKind::Vane));
    sim.world.step(&[]);
    let card = build::card(&sim.world, ME, kind);
    assert_eq!((card.armed, card.stalled), (false, true));
}

#[test]
fn the_super_weapon_can_be_switched_off() {
    let kind = Kind::Structure(StructureKind::Crucible);
    let setup = Setup { seed: 3, human: Faction::Meridian, ai: Faction::Cinder, difficulty: Difficulty::Normal, small_sun: false, seat: None };
    assert_eq!(build::card(&setup.world(), ME, kind).block, Some(Block::Disabled));
    let allowed = Setup { small_sun: true, ..setup };
    assert_eq!(build::card(&allowed.world(), ME, kind).block, Some(Block::Missing(vec![StructureKind::Spire])));
}

#[test]
fn the_result_waits_for_the_last_explosion() {
    let mut world = sim().world;
    let mut waits = |crater: Option<f32>, falling: Option<f32>, seconds: u32| {
        let (at, owner) = (V2::new(20.0, 20.0), ME);
        world.craters = crater.map(|heat| Crater { at, radius: 3.0, heat }).into_iter().collect();
        world.suns = falling.map(|fall| SmallSun { owner, from: at, at, prev_at: at, fall }).into_iter().collect();
        world.tick = 5000 + u64::from(seconds * TICK_HZ);
        session::still_playing_out(&world, 5000)
    };
    assert!(waits(None, None, 1), "the last building still falls apart");
    assert!(!waits(None, None, 3));
    assert!(waits(Some(0.95), None, 3), "the cloud has only begun to rise");
    assert!(!waits(Some(0.7), None, 3));
    assert!(!waits(Some(0.0), None, 3), "an old crater holds nothing up");
    assert!(waits(None, Some(0.8), 3), "about to land");
    assert!(!waits(None, Some(0.1), 3));
}

#[test]
fn footprint_is_centred_on_the_cursor() {
    assert_eq!(build::footprint_at(StructureKind::Anchor, V2::new(10.5, 10.5)), Tile::new(9, 9));
    assert_eq!(build::footprint_at(StructureKind::Lance, V2::new(10.9, 10.1)), Tile::new(10, 10));
    assert_eq!(build::footprint_at(StructureKind::Vane, V2::new(11.0, 11.0)), Tile::new(10, 10));
}

/// The level only shows in how the computer plays, so play a few minutes.
#[test]
fn the_chosen_difficulty_reaches_the_match() {
    let setup = |difficulty| Setup { seed: 3, human: Faction::Meridian, ai: Faction::Cinder, difficulty, small_sun: true, seat: None };
    let play = |mut world: World| {
        for _ in 0..5 * 60 * dryline_sim::TICK_HZ {
            world.step(&[]);
        }
        world.entities.iter().map(|e| (e.id, e.pos, e.hp)).collect::<Vec<_>>()
    };
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
        .insert_resource(sim())
        .insert_resource(setup(Difficulty::Normal))
        .init_resource::<Orders>()
        .init_resource::<Selection>()
        .add_message::<SimEvent>()
        .add_message::<MatchStarted>()
        .add_plugins(session::plugin);
    app.world_mut().write_message(StartMatch(setup(Difficulty::Hard)));
    app.update();
    let started = play(std::mem::replace(&mut app.world_mut().resource_mut::<Sim>().world, sim().world));
    assert!(started == play(setup(Difficulty::Hard).world()));
    assert!(started != play(setup(Difficulty::Easy).world()));
}

#[test]
fn a_captured_cursor_stops_at_the_edges_and_comes_back_at_once() {
    use crate::input::pushed;
    let size = Vec2::new(1280.0, 720.0);
    assert_eq!(pushed(None, Vec2::new(5.0, 0.0), size), Vec2::new(645.0, 360.0));
    let edge = pushed(Some(Vec2::new(1200.0, 300.0)), Vec2::new(900.0, -900.0), size);
    assert_eq!(edge, Vec2::new(1280.0, 0.0));
    assert_eq!(pushed(Some(edge), Vec2::new(-10.0, 10.0), size), Vec2::new(1270.0, 10.0));
}

/// Chrome on a screen at 150%: positions and motion are both in page pixels.
#[test]
fn a_captured_cursor_keeps_the_speed_of_the_system_one() {
    let mut gauge = crate::input::Gauge::default();
    assert_eq!(gauge.factor(1.5), 1.0 / 1.5, "the documented unit until something is known");
    gauge.note(Vec2::new(300.0, 300.0), Vec2::new(500.0, 360.0), Vec2::new(200.0, 60.0));
    assert!((gauge.factor(1.5) - 1.0).abs() < 1e-3);
    let mut physical = crate::input::Gauge::default();
    physical.note(Vec2::new(300.0, 300.0), Vec2::new(500.0, 300.0), Vec2::new(300.0, 0.0));
    assert!((physical.factor(1.5) - 1.0 / 1.5).abs() < 1e-3);
}

/// S used to move the camera, but with machines selected it stopped them instead.
#[test]
fn no_key_both_moves_the_camera_and_gives_orders() {
    use crate::control::{Groups, Notices, SellAsked, hotkeys};
    use crate::input::{Keys, keyboard};
    use bevy::ecs::system::RunSystemOnce;
    use bevy::state::app::StatesPlugin;

    let press = |key: KeyCode| {
        let sim = sim();
        let tank = mine(&sim.world, Kind::Unit(UnitKind::Mastiff));
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .insert_state(session::Screen::Playing)
            .insert_resource(sim)
            .insert_resource(Selection(vec![tank]))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Keys>()
            .init_resource::<Mode>()
            .init_resource::<Orders>()
            .init_resource::<Groups>()
            .init_resource::<Rig>()
            .init_resource::<SellAsked>()
            .init_resource::<Notices>();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
        app.world_mut().run_system_once(keyboard).unwrap();
        app.world_mut().run_system_once(hotkeys).unwrap();
        let world = app.world_mut();
        let stops = world.resource::<Orders>().0.iter().any(|c| matches!(c, Command::Stop { units } if *units == [tank]));
        assert_eq!(world.resource::<Orders>().0.len(), usize::from(stops), "{key:?} gives other orders");
        (world.resource::<Keys>().pan, stops, *world.resource::<Mode>() == Mode::AttackMove)
    };
    for (key, pan) in [
        (KeyCode::ArrowUp, Vec2::NEG_Y),
        (KeyCode::ArrowLeft, Vec2::NEG_X),
        (KeyCode::ArrowDown, Vec2::Y),
        (KeyCode::ArrowRight, Vec2::X),
    ] {
        assert_eq!(press(key), (pan, false, false), "{key:?}");
    }
    assert_eq!(press(KeyCode::KeyS), (Vec2::ZERO, true, false));
    assert_eq!(press(KeyCode::KeyA), (Vec2::ZERO, false, true));
}

#[test]
fn small_helpers() {
    assert_eq!(grouped(5), "5");
    assert_eq!(clock(300.0), "5:00");
    assert_eq!(clock(59.2), "1:00");
    assert_eq!(clock(0.0), "0:00");
    assert_eq!(grouped(2500), "2 500");
    assert_eq!(grouped(1234567), "1 234 567");
    assert_eq!(sector(Vec2::Y, 10), 0);
    assert_eq!(sector(Vec2::NEG_Y, 10), 5);
    assert_eq!(sector(Vec2::new(-0.6, 0.8), 10), 9);
    assert_eq!(bearing(Lang::En, Vec2::X), "east");
    assert_eq!(bearing(Lang::En, Vec2::new(0.0, -1.0)), "north");
    let (from, v) = (V2::new(0.0, 0.0), V2::new(1.0, 0.0));
    assert!(storm_threatens(from, v, 5.0, V2::new(40.0, 4.0)));
    assert!(!storm_threatens(from, v, 5.0, V2::new(40.0, 8.0)));
    assert!(!storm_threatens(from, v, 5.0, V2::new(-20.0, 0.0)));
}

#[test]
fn all_painted_art_can_be_read() {
    let all = crate::art::sources();
    assert_eq!(all.len(), 22 + 3 * 11);
    for (art, bytes) in all {
        let image = crate::art::decode(bytes, true);
        let (w, h) = (image.width(), image.height());
        assert_eq!(image.texture_descriptor.mip_level_count, w.max(h).ilog2() + 1, "{art:?}");
        let expected: u32 = (0..=w.max(h).ilog2()).map(|i| (w >> i).max(1) * (h >> i).max(1) * 4).sum();
        assert_eq!(image.data.map(|d| d.len() as u32), Some(expected), "{art:?}");
    }
}
