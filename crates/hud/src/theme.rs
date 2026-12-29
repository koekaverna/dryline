//! Look of the instrument panel: smoked glass, etched lines, amber and teal.

use bevy::prelude::*;
use dryline_sim::Faction;

pub const GLASS: Color = Color::srgba(0.022, 0.040, 0.047, 0.965);
pub const GLASS_HOVER: Color = Color::srgba(0.17, 0.25, 0.26, 0.97);
pub const ETCH: Color = Color::srgba(0.72, 0.78, 0.72, 0.22);
pub const AMBER: Color = Color::srgb(1.0, 0.72, 0.29);
pub const TEAL: Color = Color::srgb(0.33, 0.89, 0.80);
pub const INK: Color = Color::srgb(0.91, 0.93, 0.89);
pub const DIM: Color = Color::srgb(0.58, 0.65, 0.63);
/// Lilac of the front, as on the map and in the warnings.
pub const STORM: Color = Color::srgb(0.78, 0.74, 1.0);
pub const DANGER: Color = Color::srgb(1.0, 0.38, 0.30);

pub fn accent(f: Faction) -> Color {
    match f {
        Faction::Meridian => Color::srgb(0.42, 0.62, 1.0),
        Faction::Cinder => Color::srgb(1.0, 0.44, 0.27),
        Faction::Windward => Color::srgb(0.72, 0.55, 1.0),
    }
}

#[derive(Resource)]
pub struct UiFont(pub Handle<Font>);

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(PreStartup, load_font);
}

fn load_font(mut commands: Commands, mut fonts: ResMut<Assets<Font>>) {
    let bytes = include_bytes!("../../../assets/fonts/FiraSans-Medium.ttf");
    commands.insert_resource(UiFont(fonts.add(Font::from_bytes(bytes.to_vec()))));
}
