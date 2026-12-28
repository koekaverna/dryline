//! The generated files must carry the node and material names the code relies on.

use std::path::{Path, PathBuf};

fn asset(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/models")
        .join(path)
}

fn json(path: &str) -> String {
    let path = asset(path);
    let glb = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let length = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    String::from_utf8(glb[20..20 + length].to_vec()).unwrap()
}

fn table() -> [(&'static str, String); 12] {
    let wheels = |names: &[&str]| {
        names
            .iter()
            .map(|n| format!("wheel_{n}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let pods = ["fl", "fr", "bl", "br"]
        .map(|p| format!("tread_top_{p} tread_bot_{p} wheel_{p}0 wheel_{p}1"))
        .join(" ");
    [
        (
            "gleaner",
            format!(
                "comb cargo exhaust_0 exhaust_1 lamp_0 {}",
                wheels(&["l0", "l1", "l2", "r0", "r1", "r2"])
            ),
        ),
        (
            "jackal",
            format!(
                "turret barrel muzzle_0 muzzle_1 exhaust_0 {}",
                wheels(&["fl", "fr", "bl", "br"])
            ),
        ),
        (
            "mastiff",
            format!("turret barrel muzzle_0 exhaust_0 exhaust_1 {pods}"),
        ),
        (
            "heron",
            "body turret barrel muzzle_0 hip_l hip_r knee_l knee_r foot_l foot_r exhaust_0".into(),
        ),
        ("anchor", "lamp_0".into()),
        ("vane", "rotor lamp_0".into()),
        ("kiln", "exhaust_0 exhaust_1 exhaust_2 lamp_0".into()),
        ("foundry", "roof_l roof_r exhaust_0 exhaust_1 lamp_0".into()),
        ("spire", "dish lamp_0".into()),
        ("lance", "turret barrel muzzle_0 lamp_0".into()),
        ("crucible", "door_l door_r arm_0 arm_1 arm_2 boom_0 boom_1 clamp_0 clamp_1 clamp_2 clamp_3 mast lamp_0".into()),
        ("missile", "missile".into()),
    ]
}

#[test]
fn every_model_has_its_moving_parts_in_both_sets() {
    for (name, nodes) in table() {
        for set in ["hi", "lo"] {
            let json = json(&format!("{set}/{name}.glb"));
            for node in nodes.split_whitespace() {
                assert!(
                    json.contains(&format!("\"name\":\"{node}\"")),
                    "{set}/{name} lacks {node}"
                );
            }
            let paint = if name == "missile" {
                "hull"
            } else {
                "paint_primary"
            };
            assert!(
                json.contains(&format!("\"name\":\"{paint}\"")),
                "{set}/{name} is not paintable"
            );
            for attribute in ["COLOR_0", "TEXCOORD_0", "TEXCOORD_1"] {
                assert!(json.contains(attribute), "{set}/{name} lacks {attribute}");
            }
        }
    }
}

#[test]
fn draw_entities_stay_in_budget() {
    // The game merges each node into one mesh, so meshes in the file are what gets drawn.
    for (name, _) in table() {
        for set in ["hi", "lo"] {
            let json = json(&format!("{set}/{name}.glb"));
            let drawn = json.matches("\"mesh\":").count();
            let limit = if name == "mastiff" { 25 } else { 20 };
            assert!(drawn <= limit, "{set}/{name} draws {drawn} meshes");
        }
    }
}

#[test]
fn download_sizes_stay_in_budget() {
    let size = |set: &str| {
        std::fs::read_dir(asset(set))
            .unwrap()
            .map(|f| f.unwrap().metadata().unwrap().len())
            .sum::<u64>()
    };
    let (light, full) = (size("lo"), size("hi"));
    assert!(light < 20 << 20, "the light set weighs {light} bytes");
    assert!(full < 80 << 20, "the full set weighs {full} bytes");
}
