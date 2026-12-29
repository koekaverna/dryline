//! Combat and weather effects, synthesised audio.
//!
//! Everything is driven by `SimEvent` messages and the state in `Sim`.

pub mod audio;
pub mod effects;
mod events;
mod lights;
mod reset;
pub mod particles;

use bevy::light::DirectionalLight;
use bevy::prelude::*;
use dryline_view::{MainCamera, MatchStarted, Sim, SimEvent};

use effects::{Fx, ambient, explosions, lightning, smallsun, storm, visible, weapons};
use particles::Shape;
use particles::render::{FrameInstances, ParticleRenderPlugin, SunLight};

pub use audio::AudioSettings;
pub use effects::smallsun::SunShow;
pub use effects::storm::Tempest;
pub use lights::Focus;

/// How hard the camera should be shaking. The camera owner applies it.
///
/// Unitless, `0.0` (still) to `1.0` (the hardest jolt). Scale it linearly into
/// an offset; a quarter of a tile at `1.0` suits the default camera height. It
/// decays by itself and is `0.0` while `Time<Virtual>` is paused.
#[derive(Resource, Default, Debug)]
pub struct CameraShake(pub f32);

pub struct FxPlugin;

impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((ParticleRenderPlugin, audio::FxAudioPlugin))
            .add_message::<SimEvent>()
            .add_message::<MatchStarted>()
            .init_resource::<Fx>()
            .init_resource::<CameraShake>()
            .init_resource::<Focus>()
            .init_resource::<weapons::Projectiles>()
            .init_resource::<weapons::Streaks>()
            .init_resource::<explosions::Fires>()
            .init_resource::<explosions::Doomed>()
            .init_resource::<SunShow>()
            .init_resource::<smallsun::Flames>()
            .init_resource::<lightning::Bolts>()
            .init_resource::<lightning::BoltInstances>()
            .init_resource::<ambient::Tracks>()
            .init_resource::<Tempest>()
            .add_systems(Update, reset::on_match_start.before(FxSystems))
            .add_systems(Startup, lights::spawn_pool)
            .add_systems(
                Update,
                (
                    lights::track_focus,
                    storm::weather,
                    events::react,
                    ambient::life,
                    storm::debris,
                    storm::creak,
                    smallsun::run,
                    weapons::fly,
                    explosions::burn,
                    lightning::animate,
                    lights::flash,
                    lights::shake,
                )
                    .chain()
                    .in_set(FxSystems)
                    .run_if(resource_exists::<Sim>),
            )
            .add_systems(PostUpdate, (sun, collect.run_if(resource_exists::<Sim>)));
    }
}

/// The effect systems in `Update`; write `SimEvent`s before them to see them the same frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct FxSystems;

/// Smoke is lit by whatever sun the world has.
fn sun(lights: Query<(&GlobalTransform, &DirectionalLight)>, mut out: ResMut<SunLight>) {
    let Some((transform, light)) = lights.iter().next() else { return };
    out.direction = (-*transform.forward()).extend(0.0);
    let color = light.color.to_linear();
    out.light = Vec4::new(color.red, color.green, color.blue, 0.0) * 1.25;
}

fn is_decal(shape: f32) -> bool {
    [Shape::Ring, Shape::Scorch, Shape::Pool].iter().any(|&s| s as u8 as f32 == shape)
}

/// Ages the particles and writes out what the local player may see.
#[allow(clippy::too_many_arguments)]
fn collect(
    mut fx: ResMut<Fx>,
    mut frame: ResMut<FrameInstances>,
    streaks: Res<weapons::Streaks>,
    bolts: Res<lightning::BoltInstances>,
    flames: Res<smallsun::Flames>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    sim: Res<Sim>,
    time: Res<Time>,
) {
    fx.particles.update(time.delta_secs());
    fx.heat *= (-time.delta_secs() / 6.0).exp();
    frame.0.clear();
    for decals in [true, false] {
        frame.0.extend(
            fx.particles
                .live
                .iter()
                .filter(|p| p.shape.is_decal() == decals && p.age >= 0.0)
                .filter(|p| p.through_fog || visible(&sim, p.pos))
                .map(particles::Particle::instance),
        );
    }
    // Smoke must cover what is behind it: far to near. Decals stay first.
    let standing = frame.0.partition_point(|i| is_decal(i.params[0]));
    if let Some(camera) = camera.iter().next() {
        let eye = camera.translation();
        frame.0[standing..].sort_by_cached_key(|i| {
            let p = Vec3::new(i.pos_size[0], i.pos_size[1], i.pos_size[2]);
            std::cmp::Reverse((p.distance_squared(eye) * 16.0) as u32)
        });
    }
    frame.0.extend_from_slice(&flames.0);
    frame.0.extend_from_slice(&streaks.0);
    frame.0.extend_from_slice(&bolts.0);
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::time::TimeUpdateStrategy;
    use dryline_sim::{EntityId, Event, Faction, Kind, PlayerId, SmallSun, StructureKind, V2, World};
    use dryline_view::Setup;

    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, FxPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)))
            .insert_resource(Sim {
                world: World::skirmish(1, Faction::Meridian, Faction::Cinder),
                local: PlayerId(0),
                alpha: 1.0,
            });
        // No sound card in a test.
        app.world_mut().non_send_mut::<audio::Device>().tried = true;
        app.update();
        app
    }

    fn fight(app: &mut App) {
        let base = app.world().resource::<Sim>().world.map.base_sites()[0];
        let near = base + V2::new(3.0, 2.0);
        let unit = app.world().resource::<Sim>().world.entities.iter().find(|e| {
            e.owner == PlayerId(0) && e.kind == Kind::Unit(dryline_sim::UnitKind::Mastiff)
        });
        let (shooter, from) = unit.map(|e| (e.id, e.pos)).unwrap();
        for event in [
            Event::Destroyed { id: EntityId(90), owner: PlayerId(0), kind: Kind::Structure(StructureKind::Kiln), at: near },
            Event::Lightning { at: near },
            Event::Shot { shooter, kind: Kind::Unit(dryline_sim::UnitKind::Mastiff), from, to: from + V2::new(5.0, 0.0) },
        ] {
            app.world_mut().write_message(SimEvent(event));
        }
        app.update();
    }

    fn live(app: &App) -> [usize; 5] {
        let w = app.world();
        [
            w.resource::<Fx>().particles.live.len(),
            w.resource::<explosions::Fires>().0.len(),
            w.resource::<lightning::Bolts>().0.len(),
            w.resource::<weapons::Projectiles>().0.len(),
            w.resource::<FrameInstances>().0.len(),
        ]
    }

    #[test]
    fn a_new_match_starts_clean() {
        let mut app = app();
        fight(&mut app);
        assert!(live(&app).iter().all(|&n| n > 0), "{:?}", live(&app));
        assert!(app.world().resource::<Fx>().heat > 0.0);
        app.world_mut().resource_mut::<CameraShake>().0 = 0.8;
        *app.world_mut().resource_mut::<Tempest>() = Tempest { near: 1.0, inside: 1.0 };
        // A stale event from the old match must not survive the restart.
        let at = app.world().resource::<Sim>().world.map.base_sites()[0];
        app.world_mut().write_message(SimEvent(Event::Lightning { at }));
        app.world_mut().write_message(MatchStarted(Setup {
            seed: 2,
            human: Faction::Meridian,
            ai: Faction::Cinder,
            difficulty: default(),
            small_sun: true,
            seat: None,
        }));
        app.update();
        assert_eq!(live(&app), [0; 5]);
        assert_eq!(app.world().resource::<Fx>().heat, 0.0);
        assert_eq!(app.world().resource::<CameraShake>().0, 0.0);
        assert_eq!(*app.world().resource::<Tempest>(), Tempest::default());
        assert!(app.world().resource::<audio::Audio>().bus.lock().unwrap().reset);
        let mut lights = app.world_mut().query::<&PointLight>();
        assert!(lights.iter(app.world()).all(|l| l.intensity == 0.0));
    }

    #[test]
    fn a_crowd_of_dead_explodes_over_a_moment_and_within_budget() {
        let mut app = app();
        let at = app.world().resource::<Sim>().world.map.base_sites()[0];
        let kind = Kind::Structure(StructureKind::Kiln);
        app.world_mut().write_message(SimEvent(Event::SunBurst { owner: PlayerId(0), at, radius: 7.0 }));
        // Two suns at once, a whole base under each.
        app.world_mut().write_message(SimEvent(Event::SunBurst { owner: PlayerId(1), at, radius: 7.0 }));
        for i in 0..40 {
            let id = EntityId(1000 + i);
            app.world_mut().write_message(SimEvent(Event::Destroyed { id, owner: PlayerId(0), kind, at }));
        }
        app.update();
        let waiting = |app: &App| app.world().resource::<explosions::Doomed>().0.len();
        assert!(waiting(&app) >= 35, "{}", waiting(&app));
        for _ in 0..40 {
            app.update();
        }
        assert_eq!(waiting(&app), 0);
        let live = app.world().resource::<Fx>().particles.live.len();
        println!("particles after two bursts and forty buildings: {live}");
        assert!(live < particles::CAPACITY, "{live}");
        assert!(!app.world().resource::<SunShow>().is_quiet());
        assert!(app.world().resource::<CameraShake>().0 <= 1.0);
        app.world_mut().write_message(MatchStarted(Setup { seed: 2, human: Faction::Meridian, ai: Faction::Cinder, difficulty: Default::default(), small_sun: true, seat: None }));
        app.update();
        assert!(app.world().resource::<SunShow>().is_quiet());
        assert_eq!(app.world().resource::<Fx>().quake, 0.0);
    }

    #[test]
    fn a_missile_leaves_an_unbroken_column_and_clears_with_the_match() {
        let mut app = app();
        let at = app.world().resource::<Sim>().world.map.base_sites()[0];
        let sun = SmallSun { owner: PlayerId(0), from: at, at: V2::new(at.x + 20.0, at.y), prev_at: at, fall: 0.0 };
        app.world_mut().resource_mut::<Sim>().world.suns.push(sun);
        // The preview camera is not here: give smoke no reason to be skipped.
        for tick in 0..200 {
            app.world_mut().resource_mut::<Sim>().world.suns[0].fall = tick as f32 * 0.016 / 10.0;
            app.update();
        }
        let fx = app.world().resource::<Fx>();
        let mut heights: Vec<f32> = fx
            .particles
            .live
            .iter()
            .filter(|p| p.shape == Shape::Smoke && p.life >= 3.9 && p.additive == 0.0 && p.pos.y > 2.0 && p.pos.y < 25.0)
            .map(|p| p.pos.y)
            .collect();
        heights.sort_by(f32::total_cmp);
        assert!(heights.len() > 60, "{}", heights.len());
        let widest = heights.windows(2).map(|w| w[1] - w[0]).fold(0.0, f32::max);
        assert!(widest < 0.6, "a gap of {widest} tiles in the column");
        app.world_mut().write_message(MatchStarted(Setup { seed: 2, human: Faction::Meridian, ai: Faction::Cinder, difficulty: Default::default(), small_sun: true, seat: None }));
        app.world_mut().resource_mut::<Sim>().world.suns.clear();
        app.update();
        assert!(app.world().resource::<SunShow>().is_quiet());
        assert!(app.world().resource::<smallsun::Flames>().0.is_empty());
    }

    #[test]
    fn pausing_freezes_the_effects() {
        let mut app = app();
        fight(&mut app);
        app.world_mut().resource_mut::<Time<Virtual>>().pause();
        app.update();
        let ages = |app: &App| -> Vec<f32> { app.world().resource::<Fx>().particles.live.iter().map(|p| p.age).collect() };
        let before = (ages(&app), live(&app));
        for _ in 0..120 {
            app.update();
        }
        assert_eq!((ages(&app), live(&app)), before);
        assert_eq!(app.world().resource::<CameraShake>().0, 0.0);
        assert!(app.world().resource::<audio::Audio>().bus.lock().unwrap().paused);
    }
}
