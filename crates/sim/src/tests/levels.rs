//! Difficulty levels: strength order, pace and fair play.

use super::*;
use crate::ai::Ai;
use crate::stats::UNLOAD_PER_TICK;
use Difficulty::{Easy, Hard, Normal};

const MINUTE: u64 = 60 * TICK_HZ as u64;

fn minutes(tick: u64) -> f32 {
    tick as f32 / MINUTE as f32
}

/// Two computer players of the given levels; returns the winner's index and the length.
fn duel(seed: u64, levels: [Difficulty; 2]) -> (Option<usize>, f32) {
    let mut w = World::skirmish(seed, Faction::Meridian, Faction::Meridian);
    w.players[0].is_ai = true;
    w.ai = levels.map(Ai::new).into();
    for _ in 0..45 * MINUTE {
        w.step(&[]);
        for e in w.drain_events() {
            if let Event::Defeated { player } = e {
                return (Some(1 - player.0 as usize), minutes(w.tick));
            }
        }
    }
    (None, 45.0)
}

/// Matches won, lost and drawn by the first level, and their mean length. Every seed is
/// played twice, with the levels swapping corners.
fn score(strong: Difficulty, weak: Difficulty, seeds: u64) -> ([u32; 3], f32) {
    let next = std::sync::atomic::AtomicU64::new(0);
    let total = std::sync::Mutex::new(([0; 3], 0.0));
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                loop {
                    let game = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if game >= seeds * 2 {
                        return;
                    }
                    let side = (game % 2) as usize;
                    let levels = [[strong, weak], [weak, strong]][side];
                    let (winner, at) = duel(game / 2 + 1, levels);
                    let result = winner.map_or(2, |w| usize::from(w != side));
                    let mut total = total.lock().unwrap();
                    total.0[result] += 1;
                    total.1 += at;
                }
            });
        }
    });
    let (results, length) = total.into_inner().unwrap();
    (results, length / (seeds * 2) as f32)
}

/// Single seeds swing widely, hence the many of them.
fn series(strong: Difficulty, weak: Difficulty, seeds: u64) -> bool {
    let ([won, lost, drawn], length) = score(strong, weak, seeds);
    println!(
        "{strong:?} v {weak:?}: {won} won, {lost} lost, {drawn} drawn, {length:.1} min on average"
    );
    won * 5 >= (won + lost + drawn) * 3
}

/// The same on more maps, for tuning.
#[test]
#[ignore = "a measurement"]
fn strength_of_hard() {
    series(Hard, Normal, 100);
}

#[test]
#[ignore = "a measurement"]
fn strength_of_levels() {
    series(Normal, Easy, 100);
    series(Hard, Normal, 100);
}

#[test]
fn normal_beats_easy() {
    assert!(series(Normal, Easy, 32));
}

#[test]
fn hard_beats_normal() {
    assert!(series(Hard, Normal, 32));
}

/// Against an idle player: when the first enemy shows up near their base, when they
/// are first hit, and when a wave of three or more arrives. In minutes.
fn contact(seed: u64, level: Difficulty) -> [f32; 3] {
    let mut w = World::skirmish_with(seed, Faction::Meridian, Faction::Cinder, level);
    let home = w.map.base_sites()[0];
    let (mut seen, mut hit) = (None, None);
    for _ in 0..20 * MINUTE {
        w.step(&[]);
        // Storm strikes are not reported as attacks.
        if w.drain_events()
            .iter()
            .any(|e| matches!(e, Event::UnderAttack { owner: P0, .. }))
        {
            hit.get_or_insert(minutes(w.tick));
        }
        let near = w
            .entities
            .iter()
            .filter(|e| e.owner == P1 && matches!(e.kind, Kind::Unit(k) if k != UnitKind::Gleaner))
            .filter(|e| e.pos.distance(home) < 22.0)
            .count();
        if near >= 1 {
            seen.get_or_insert(minutes(w.tick));
        }
        if near >= 3 {
            let now = minutes(w.tick);
            return [seen.unwrap_or(now), hit.unwrap_or(now), now];
        }
    }
    panic!("no army came; first blow {hit:?}");
}

/// Each window is (earliest, latest) in minutes.
fn pace(level: Difficulty, windows: [(f32, f32); 3]) {
    for seed in [1, 2, 3, 5, 7] {
        let times = contact(seed, level);
        println!(
            "PACE {level:?} seed {seed}: scouted {:.1}, first blow {:.1}, wave {:.1} min",
            times[0], times[1], times[2]
        );
        for (what, (at, (from, to))) in ["scout", "blow", "wave"]
            .iter()
            .zip(times.iter().zip(windows))
        {
            assert!(
                (from..=to).contains(at),
                "{level:?} seed {seed}: {what} at {at}"
            );
        }
    }
}

#[test]
fn easy_leaves_time_to_learn() {
    // Over forty maps the first wave comes at 11.4 on average, one in ten after 15.
    pace(Easy, [(7.0, 9.5), (7.0, 9.5), (7.3, 15.0)]);
}

#[test]
fn normal_harasses_early_and_attacks_around_minute_five() {
    pace(Normal, [(2.5, 4.2), (2.8, 4.8), (4.5, 6.0)]);
}

#[test]
fn hard_presses_sooner() {
    // Raiders turn back from a garrison, so the first blow may wait for the wave.
    pace(Hard, [(1.6, 3.0), (1.8, 6.0), (3.8, 6.2)]);
}

/// No level earns, builds or sees anything the rules do not give it.
fn plays_fair(level: Difficulty) {
    let mut w = World::skirmish_with(4, Faction::Meridian, Faction::Cinder, level);
    let mut last = w.players[1].clone();
    let mut structures = 1;
    for _ in 0..12 * MINUTE {
        w.step(&[]);
        let p = w.players[1].clone();
        let unloading = w
            .entities
            .iter()
            .filter(|e| e.owner == P1 && e.activity == Activity::Unloading)
            .count() as u32;
        let now = w
            .entities
            .iter()
            .filter(|e| e.owner == P1 && matches!(e.kind, Kind::Structure(_)))
            .count();
        let cancelled =
            last.structure_job.is_some() && p.structure_job.is_none() && now == structures;
        if now >= structures && !cancelled {
            assert!(
                p.credits <= last.credits + unloading * UNLOAD_PER_TICK,
                "money from nowhere at {}",
                w.tick
            );
        }
        if let (Some(a), Some(b)) = (last.structure_job, p.structure_job)
            && a.kind == b.kind
        {
            assert!(b.done_ticks <= a.done_ticks + 1);
        }
        (last, structures) = (p, now);
    }
}

#[test]
fn easy_plays_fair() {
    plays_fair(Easy);
}

#[test]
fn normal_plays_fair() {
    plays_fair(Normal);
}

#[test]
fn hard_plays_fair() {
    plays_fair(Hard);
}

#[test]
fn every_level_is_deterministic() {
    for level in [Easy, Normal, Hard] {
        let play = || {
            let mut w = World::skirmish_with(6, Faction::Windward, Faction::Cinder, level);
            w.players[0].is_ai = true;
            run(&mut w, 9 * MINUTE);
            format!("{:?}{:?}{:?}", w.entities, w.players, w.storm)
        };
        assert_eq!(play(), play(), "{level:?}");
    }
}

#[test]
fn skirmish_without_a_level_is_normal() {
    let w = World::skirmish(1, Faction::Meridian, Faction::Cinder);
    let normal = World::skirmish_with(1, Faction::Meridian, Faction::Cinder, Normal);
    assert_eq!(w.ai[1].profile.first_wave, normal.ai[1].profile.first_wave);
    assert_eq!(Difficulty::default(), Normal);
}

/// How the first contact spreads over many maps.
#[test]
#[ignore = "a measurement"]
fn spread_of_first_contact() {
    for level in [Easy, Normal, Hard] {
        let mut all: Vec<[f32; 3]> = (1..=40).map(|seed| contact(seed, level)).collect();
        for (n, what) in ["scout", "blow", "wave"].into_iter().enumerate() {
            all.sort_by(|a, b| a[n].total_cmp(&b[n]));
            println!(
                "SPREAD {level:?} {what}: least {:.1}, median {:.1}, 90% {:.1}, most {:.1}",
                all[0][n], all[20][n], all[36][n], all[39][n]
            );
        }
    }
}
