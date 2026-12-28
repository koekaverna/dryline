//! Income measurements on a controlled field.

use super::*;

/// Glass delivered per minute by `gleaners` working one field about 13 tiles from `kilns`.
pub fn income(kilns: usize, gleaners: usize) -> u32 {
    let mut w = arena();
    building(&mut w, P0, StructureKind::Vane, 16, 20);
    building(&mut w, P0, StructureKind::Vane, 16, 24);
    for k in 0..kilns {
        building(&mut w, P0, StructureKind::Kiln, 20, 20 + 7 * k as i32);
    }
    fill(&mut w, 35, 16, 10, 16, |c| c.glass = 60_000);
    for g in 0..gleaners {
        unit(
            &mut w,
            P0,
            UnitKind::Gleaner,
            26.0 + (g % 2) as f32 * 2.0,
            18.0 + (g / 2) as f32 * 2.0,
        );
    }
    // A minute to settle, then measure four.
    run(&mut w, 60 * u64::from(TICK_HZ));
    let total: u32 = run(&mut w, 240 * u64::from(TICK_HZ))
        .iter()
        .filter_map(|e| match e {
            Event::GlassDelivered { amount, .. } => Some(*amount),
            _ => None,
        })
        .sum();
    total / 4
}

#[test]
#[ignore]
fn print_income_table() {
    for kilns in [1, 2] {
        for gleaners in [1, 2, 4, 8] {
            println!(
                "INCOME kilns {kilns} gleaners {gleaners}: {}",
                income(kilns, gleaners)
            );
        }
    }
}

#[test]
fn income_flattens_once_a_dock_is_busy_and_rises_with_another() {
    let one: Vec<u32> = [1, 2, 4, 8].map(|n| income(1, n)).to_vec();
    let two: Vec<u32> = [4, 8].map(|n| income(2, n)).to_vec();
    println!("income per minute, one Kiln {one:?}, two Kilns (4 and 8) {two:?}");
    // Linear while the dock is idle half the time.
    assert!(one[1] * 10 >= one[0] * 18);
    // A dock is full at about three Gleaners.
    assert!(one[2] * 10 < one[1] * 19);
    assert!(
        one[3] * 10 < one[2] * 12,
        "eight should add little over four"
    );
    assert!(two[1] * 10 > one[3] * 16, "a second Kiln should pay off");
}
