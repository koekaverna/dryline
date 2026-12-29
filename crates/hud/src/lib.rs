//! Camera, selection, orders, build panel, minimap, gamepad and screens.
//!
//! Input is gathered into [`input::Pointer`], so mouse, gamepad and injected
//! test input take the same path to a [`dryline_sim::Command`].

// Bevy systems take what they take.
#![allow(clippy::too_many_arguments, clippy::type_complexity)]

mod art;
pub mod build;
pub mod camera;
mod control;
mod cursor;
mod gamepad;
mod icons;
pub mod input;
mod lobby;
mod overlay;
pub mod pick;
pub mod orders;
mod session;
pub mod strings;
mod theme;
mod ui;

#[cfg(test)]
mod tests;

use bevy::prelude::*;

pub use camera::{CameraOffset, Rig};
pub use control::{Mode, Selecting};
pub use session::{MatchStarted, Screen, Setup, StartMatch};
pub use strings::Lang;

/// Order in which the HUD runs inside `Update`.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum HudSet {
    Input,
    Control,
    Camera,
    Draw,
}

#[derive(Resource, Debug, Clone)]
pub struct HudConfig {
    pub edge_scroll: bool,
}

impl Default for HudConfig {
    fn default() -> Self {
        Self { edge_scroll: true }
    }
}

/// Needs `DefaultPlugins` and `dryline_view::ViewPlugin`.
pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudConfig>()
            .insert_resource(Lang::at_start())
            .configure_sets(Update, (HudSet::Input, HudSet::Control, HudSet::Camera, HudSet::Draw).chain())
            .add_plugins((
                session::plugin,
                lobby::plugin,
                theme::plugin,
                icons::plugin,
                art::plugin,
                input::plugin,
                camera::plugin,
                cursor::plugin,
                control::plugin,
                gamepad::plugin,
                overlay::plugin,
                ui::plugin,
            ));
    }
}
