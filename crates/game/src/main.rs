//! Dryline: an original real-time strategy game about a desert of storm-made glass.

#[cfg(any(not(target_arch = "wasm32"), feature = "capture"))]
mod capture;
#[cfg(any(not(target_arch = "wasm32"), feature = "capture"))]
mod rehearsal;

use bevy::asset::AssetMetaCheck;
use bevy::prelude::*;
use dryline_fx::{CameraShake, FxSystems};
use dryline_hud::{CameraOffset, HudSet};
use dryline_sim::Faction;
use dryline_view::ViewPlugin;

/// Cargo runs the game from `crates/game`, the web build serves assets next to the page.
const ASSETS: &str = if cfg!(target_arch = "wasm32") { "assets" } else { "../../assets" };

/// Camera travel in tiles at full shake.
const SHAKE_REACH: f32 = 0.22;

fn main() {
    let window = Window {
        title: "Dryline".into(),
        canvas: Some("#dryline".into()),
        fit_canvas_to_parent: true,
        ..default()
    };
    let mut app = App::new();
    app
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin { primary_window: Some(window), ..default() })
                .set(AssetPlugin { file_path: ASSETS.into(), meta_check: AssetMetaCheck::Never, ..default() }),
        )
        .add_plugins(ViewPlugin { seed: 7, human: Faction::Meridian, ai: Faction::Cinder })
        .add_plugins((
            dryline_world::WorldPlugin,
            dryline_models::ModelsPlugin,
            dryline_fx::FxPlugin,
            dryline_hud::HudPlugin,
        ))
        .add_systems(Update, shake_camera.after(FxSystems).before(HudSet::Camera));
    #[cfg(any(not(target_arch = "wasm32"), feature = "capture"))]
    app.add_plugins(capture::plugin);
    app.run();
}

fn shake_camera(shake: Res<CameraShake>, time: Res<Time>, mut offset: ResMut<CameraOffset>) {
    let t = time.elapsed_secs();
    let wobble = Vec3::new((t * 61.0).sin(), (t * 73.0).cos(), (t * 47.0).sin());
    offset.0 = wobble * shake.0 * SHAKE_REACH;
}
