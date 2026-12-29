//! Panels and screens, built from a few shared pieces. Hit testing is our own
//! so that the gamepad cursor clicks exactly like the mouse.

pub(crate) mod hud;
mod minimap;
mod screens;

use bevy::prelude::*;
use bevy::text::FontSource;
use bevy::ui::{ComputedStackIndex, UiGlobalTransform, UiScale};
use dryline_sim::Faction;
use dryline_view::MainCamera;

use crate::art::{Art, Gallery, Skin};
use crate::camera::View;
use crate::control::{Clicked, Hover, UiAction};
use crate::input::Pointer;
use crate::theme::{self, UiFont};
use crate::{HudSet, Lang};

/// Logical window pixels per interface unit.
#[derive(Resource, Debug, Clone, Copy)]
pub struct UiSize {
    pub scale: f32,
}

/// Stops world clicks from going through a panel.
#[derive(Component, Default)]
pub struct Blocker;

/// Background that lights up under the pointer.
#[derive(Component)]
pub struct Hoverable(pub Color);

pub fn scale_for(size: Vec2) -> f32 {
    (size.x / 1280.0).min(size.y / 720.0).max(0.6)
}

pub fn text(font: &UiFont, size: f32, color: Color, content: impl Into<String>) -> impl Bundle {
    (
        Text::new(content),
        TextFont { font: FontSource::Handle(font.0.clone()), font_size: FontSize::Px(size), ..default() },
        TextColor(color),
    )
}

pub fn absolute() -> Node {
    Node { position_type: PositionType::Absolute, ..default() }
}

pub fn row(gap: f32) -> Node {
    Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(gap), align_items: AlignItems::Center, ..default() }
}

pub fn column(gap: f32) -> Node {
    Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(gap), ..default() }
}

/// What every piece of the interface is made of.
pub struct Kit<'a> {
    pub font: &'a UiFont,
    pub art: &'a Gallery,
    pub lang: Lang,
    pub pad: bool,
    pub faction: Faction,
}

/// Keeps bright letters legible over a picture.
pub fn shadow() -> TextShadow {
    TextShadow { offset: Vec2::splat(1.0), color: Color::srgba(0.0, 0.0, 0.0, 0.85) }
}

/// A plate of smoked glass in a brass and steel frame.
pub fn panel(commands: &mut Commands, parent: Entity, kit: &Kit, node: Node) -> Entity {
    commands.spawn((node, kit.art.picture(Art::Panel), Blocker, ChildOf(parent))).id()
}

pub fn picture(commands: &mut Commands, parent: Entity, kit: &Kit, art: Art, size: Vec2) -> Entity {
    let node = Node { width: Val::Px(size.x), height: Val::Px(size.y), flex_shrink: 0.0, ..default() };
    commands.spawn((node, kit.art.picture(art), ChildOf(parent))).id()
}

/// A button with a centred caption, and a sign before it if there is one.
pub fn button(
    commands: &mut Commands,
    parent: Entity,
    kit: &Kit,
    action: UiAction,
    mut node: Node,
    sign: Option<Art>,
    size: f32,
    caption: impl Into<String>,
) -> Entity {
    node.justify_content = JustifyContent::Center;
    node.align_items = AlignItems::Center;
    node.column_gap = Val::Px(6.0);
    if node.padding == UiRect::ZERO {
        node.padding = UiRect::axes(Val::Px(13.0), Val::Px(6.0));
    }
    let skin = Skin::BUTTON;
    let id = commands.spawn((node, action, skin, kit.art.picture(skin.art(false)), ChildOf(parent))).id();
    if let Some(sign) = sign {
        picture(commands, id, kit, sign, Vec2::splat(size * 1.35));
    }
    let caption = caption.into();
    if !caption.is_empty() {
        commands.spawn((text(kit.font, size, theme::INK, caption), shadow(), ChildOf(id)));
    }
    id
}

pub(crate) fn plugin(app: &mut App) {
    app.insert_resource(UiSize { scale: 1.0 })
        .add_systems(Update, (rescale, hit).chain().in_set(HudSet::Input))
        .add_systems(Update, highlight.in_set(HudSet::Draw))
        .add_plugins((hud::plugin, minimap::plugin, screens::plugin));
}

fn rescale(view: Res<View>, mut size: ResMut<UiSize>, mut scale: ResMut<UiScale>) {
    size.scale = scale_for(view.size);
    if scale.0 != size.scale {
        scale.0 = size.scale;
    }
}

type Hit = (Entity, &'static ComputedNode, &'static UiGlobalTransform, &'static ComputedStackIndex, &'static InheritedVisibility, Option<&'static UiAction>);

/// Finds the topmost interface node under the pointer and reports clicks on it.
fn hit(
    pointer: Res<Pointer>,
    camera: Query<&Camera, With<MainCamera>>,
    nodes: Query<Hit, Or<(With<UiAction>, With<Blocker>)>>,
    parents: Query<&ChildOf>,
    actions: Query<&UiAction>,
    mut hover: ResMut<Hover>,
    mut hovered: Local<Option<Entity>>,
    mut clicks: MessageWriter<Clicked>,
) {
    let factor = camera.iter().next().and_then(Camera::target_scaling_factor).unwrap_or(1.0);
    let top = pointer.pos.and_then(|p| {
        nodes
            .iter()
            .filter(|(_, node, at, _, shown, _)| shown.get() && node.size.x > 0.0 && node.contains_point(**at, p * factor))
            .max_by_key(|n| n.3.0)
            .map(|n| n.0)
    });
    // A click on a child belongs to the closest ancestor with an action.
    let found = top.and_then(|mut e| {
        loop {
            if let Ok(&action) = actions.get(e) {
                return Some((e, action));
            }
            e = parents.get(e).ok()?.parent();
        }
    });
    hover.over_ui = top.is_some();
    hover.action = found.map(|f| f.1);
    *hovered = found.map(|f| f.0);
    if let Some((_, action)) = found {
        if pointer.primary.pressed {
            clicks.write(Clicked { action, secondary: false });
        }
        if pointer.secondary.pressed {
            clicks.write(Clicked { action, secondary: true });
        }
    }
}

fn highlight(
    hover: Res<Hover>,
    art: Res<Gallery>,
    mut buttons: Query<(&UiAction, &Hoverable, &mut BackgroundColor)>,
    mut skins: Query<(&UiAction, &Skin, &mut ImageNode)>,
) {
    for (&action, skin, mut image) in &mut skins {
        let wanted = art.get(skin.art(hover.action == Some(action)));
        if image.image != wanted {
            image.image = wanted;
        }
    }
    for (&action, base, mut color) in &mut buttons {
        let wanted = if hover.action == Some(action) { theme::GLASS_HOVER } else { base.0 };
        if color.0 != wanted {
            color.0 = wanted;
        }
    }
}
