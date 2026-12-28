//! Panels and screens, built from a few shared pieces. Hit testing is our own
//! so that the gamepad cursor clicks exactly like the mouse.

pub(crate) mod hud;
mod minimap;
mod screens;

use bevy::prelude::*;
use bevy::text::FontSource;
use bevy::ui::{ComputedStackIndex, UiGlobalTransform, UiScale};
use dryline_view::MainCamera;

use crate::HudSet;
use crate::camera::View;
use crate::control::{Clicked, Hover, UiAction};
use crate::input::Pointer;
use crate::theme::{self, ETCH, UiFont};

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

/// A smoked glass plate with an etched edge and surveyor's corner marks.
pub fn panel(commands: &mut Commands, parent: Entity, mut node: Node, accent: Color) -> Entity {
    node.border = UiRect::all(Val::Px(1.0));
    let id = commands
        .spawn((node, BackgroundColor(theme::GLASS), BorderColor::all(ETCH), Blocker, ChildOf(parent)))
        .id();
    for (right, bottom) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut mark = Node { width: Val::Px(9.0), height: Val::Px(9.0), ..absolute() };
        let edge = Val::Px(-1.0);
        if right { mark.right = edge } else { mark.left = edge }
        if bottom { mark.bottom = edge } else { mark.top = edge }
        let line = |on: bool| Val::Px(if on { 2.0 } else { 0.0 });
        mark.border = UiRect { left: line(!right), right: line(right), top: line(!bottom), bottom: line(bottom) };
        commands.spawn((mark, BorderColor::all(accent), ChildOf(id)));
    }
    id
}

/// A button with a centred caption.
pub fn button(
    commands: &mut Commands,
    parent: Entity,
    font: &UiFont,
    action: UiAction,
    mut node: Node,
    size: f32,
    caption: impl Into<String>,
) -> Entity {
    node.border = UiRect::all(Val::Px(1.0));
    node.justify_content = JustifyContent::Center;
    node.align_items = AlignItems::Center;
    if node.padding == UiRect::ZERO {
        node.padding = UiRect::axes(Val::Px(10.0), Val::Px(5.0));
    }
    commands
        .spawn((
            node,
            action,
            Hoverable(theme::GLASS_LIGHT),
            BackgroundColor(theme::GLASS_LIGHT),
            BorderColor::all(ETCH),
            ChildOf(parent),
            children![text(font, size, theme::INK, caption)],
        ))
        .id()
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

fn highlight(hover: Res<Hover>, mut buttons: Query<(&UiAction, &Hoverable, &mut BackgroundColor)>) {
    for (&action, base, mut color) in &mut buttons {
        let wanted = if hover.action == Some(action) { theme::GLASS_HOVER } else { base.0 };
        if color.0 != wanted {
            color.0 = wanted;
        }
    }
}
