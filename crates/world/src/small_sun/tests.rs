use dryline_sim::{Faction, PlayerId, World};
use dryline_view::{MatchStarted, Quality, Setup, Sim, SimEvent};

use super::*;

/// The silhouette that must not fail: a wide cap on a narrow stem, on screen.
#[test]
fn the_cloud_is_a_mushroom() {
    for age in [3.5, 5.0, 7.0, 9.0] {
        let m = Mushroom::at(age);
        let wide = m.ring + m.tube;
        assert!(wide > 2.9 && wide > 2.5 * m.stem, "cap at {age}");
        assert!(m.drawn >= 1.0 && m.cap > 2.0 * m.tube, "no stem to see at {age}");
        assert!((6.5..7.8).contains(&(m.cap + 0.8 * wide)), "height at {age}");
    }
}

#[test]
fn the_cloud_is_see_through_in_time() {
    assert!(Mushroom::at(12.0).density < 0.4);
    assert_eq!(Mushroom::at(mushroom::LIFE).density, 0.0);
}

#[test]
fn a_cooling_crater_is_handed_over_once() {
    let at = dryline_sim::V2::new(9.0, 4.0);
    let crater = |seconds: f32| [Crater { at, radius: CORE, heat: (1.0 - seconds / COOLING).max(0.0) }];
    // Across the hour, where the shaders' clock starts again.
    let (start, mut shown, mut changes) = (3585.0, Craters::default(), 0);
    for i in 0..1200 {
        let seconds = i as f32 * 0.05;
        if let Some(next) = cooling(&crater(seconds), &shown, (start + seconds) % 3600.0) {
            (shown, changes) = (next, changes + 1);
        }
    }
    assert!(changes <= 3, "changed {changes} times");
    assert!(cooling(&[], &shown, 0.0).is_some_and(|c| c.count.x == 0), "gone with the match");
}

#[test]
fn a_new_match_clears_the_sky() {
    let (human, ai) = (Faction::Meridian, Faction::Cinder);
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_message::<MatchStarted>()
        .add_message::<SimEvent>()
        .init_resource::<Bursts>()
        .init_resource::<Mood>()
        .insert_resource(Quality::High)
        .insert_resource(Sim { world: World::skirmish(7, human, ai), local: PlayerId(0), alpha: 0.0 })
        .add_systems(Update, update);
    app.world_mut().resource_mut::<Bursts>().0.push(Burst { at: Vec3::ZERO, age: 1.0, axis: Vec3::Y });
    app.update();
    assert_eq!(app.world().resource::<Bursts>().0.len(), 1);
    app.world_mut().write_message(MatchStarted(Setup { seed: 8, human, ai, difficulty: default(), small_sun: true, seat: None }));
    app.update();
    assert!(app.world().resource::<Bursts>().0.is_empty());
}
