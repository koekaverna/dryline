//! Raw input gathered into one pointer and one set of key intents.

use bevy::input::InputSystems;
use bevy::input::mouse::{MouseMotion, MouseScrollUnit, MouseWheel};
use bevy::prelude::*;
use bevy::window::{CursorLeft, CursorMoved, PrimaryWindow};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Device {
    #[default]
    Mouse,
    Pad,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Button {
    pub down: bool,
    pub pressed: bool,
    pub released: bool,
}

impl Button {
    pub fn read<T: Copy + Eq + std::hash::Hash + Send + Sync + 'static>(input: &ButtonInput<T>, button: T) -> Self {
        Self { down: input.pressed(button), pressed: input.just_pressed(button), released: input.just_released(button) }
    }
}

/// The mouse cursor or the gamepad's virtual one.
#[derive(Resource, Debug, Default)]
pub struct Pointer {
    pub device: Device,
    /// The browser handed us the mouse: the system cursor is gone, ours replaces it.
    pub captured: bool,
    /// Logical pixels from the top left.
    pub pos: Option<Vec2>,
    pub previous: Option<Vec2>,
    /// Select and confirm.
    pub primary: Button,
    /// Context order and cancel.
    pub secondary: Button,
    pub camera_drag: bool,
    /// Wheel notches this frame.
    pub scroll: f32,
    pub pad_pan: Vec2,
    pub pad_zoom: f32,
    pub pad_rotate: f32,
}

/// Held keys that steer the camera or modify clicks.
#[derive(Resource, Debug, Default)]
pub struct Keys {
    pub pan: Vec2,
    pub rotate: f32,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

/// Set by control when A and S mean orders rather than panning.
#[derive(Resource, Debug, Default)]
pub struct OrderKeysActive(pub bool);

/// Set in `PreUpdate` that fills [`Pointer`] from mouse and keyboard.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct PointerRead;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Pointer>()
        .init_resource::<Keys>()
        .init_resource::<OrderKeysActive>()
        .add_systems(PreUpdate, (mouse, keyboard).in_set(PointerRead).after(InputSystems));
}

/// Browsers disagree on the unit of mouse motion. While the system cursor is still
/// there, in the menu, its path shows how far one unit goes on screen.
#[derive(Debug, Default)]
pub struct Gauge {
    shown: f32,
    reported: f32,
}

impl Gauge {
    pub fn note(&mut self, from: Vec2, to: Vec2, by: Vec2) {
        // A stop at the edge of the screen would show less than was reported.
        if from != to && by != Vec2::ZERO {
            self.shown += from.distance(to);
            self.reported += by.length();
        }
    }

    /// Logical pixels per unit.
    pub fn factor(&self, scale_factor: f32) -> f32 {
        if self.reported < 40.0 { 1.0 / scale_factor } else { (self.shown / self.reported).clamp(0.25, 4.0) }
    }
}

/// A captured mouse only reports how far it moved. Stops at the window's edges.
pub fn pushed(from: Option<Vec2>, by: Vec2, size: Vec2) -> Vec2 {
    (from.unwrap_or(size * 0.5) + by).clamp(Vec2::ZERO, size)
}

fn mouse(
    mut moves: MessageReader<CursorMoved>,
    mut motion: MessageReader<MouseMotion>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut left: MessageReader<CursorLeft>,
    mut wheel: MessageReader<MouseWheel>,
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut pointer: ResMut<Pointer>,
    mut gauge: Local<Gauge>,
) {
    pointer.previous = pointer.pos;
    let mut moved = moves.read().last().map(|m| m.position);
    let by: Vec2 = motion.read().map(|m| m.delta).sum();
    if pointer.captured {
        moved = windows
            .iter()
            .next()
            .filter(|_| by != Vec2::ZERO || pointer.pos.is_none())
            .map(|w| pushed(pointer.pos, by * gauge.factor(w.scale_factor()), w.size()));
    } else if let (Some(from), Some(to)) = (pointer.pos, moved) {
        gauge.note(from, to, by);
    }
    let clicked = buttons.get_just_pressed().next().is_some();
    let scroll: f32 = wheel
        .read()
        .map(|w| match w.unit {
            MouseScrollUnit::Line => w.y,
            MouseScrollUnit::Pixel => w.y / 100.0,
        })
        .sum();
    if moved.is_some() || clicked || scroll != 0.0 || keys.get_just_pressed().next().is_some() {
        pointer.device = Device::Mouse;
    }
    let gone = left.read().next().is_some() && !pointer.captured;
    if pointer.device != Device::Mouse {
        return;
    }
    if let Some(p) = moved {
        pointer.pos = Some(p);
    } else if gone {
        pointer.pos = None;
    }
    pointer.primary = Button::read(&buttons, MouseButton::Left);
    pointer.secondary = Button::read(&buttons, MouseButton::Right);
    pointer.camera_drag = buttons.pressed(MouseButton::Middle);
    pointer.scroll = scroll.clamp(-4.0, 4.0);
}

fn keyboard(input: Res<ButtonInput<KeyCode>>, orders: Res<OrderKeysActive>, mut keys: ResMut<Keys>) {
    use KeyCode::*;
    let any = |codes: &[KeyCode]| input.any_pressed(codes.iter().copied());
    let axis = |plus: bool, minus: bool| f32::from(u8::from(plus)) - f32::from(u8::from(minus));
    keys.ctrl = any(&[ControlLeft, ControlRight, SuperLeft]);
    keys.shift = any(&[ShiftLeft, ShiftRight]);
    keys.alt = any(&[AltLeft, AltRight]);
    let letters = !orders.0 && !keys.ctrl;
    keys.pan = Vec2::new(
        axis(any(&[ArrowRight]) || any(&[KeyD]), any(&[ArrowLeft]) || letters && any(&[KeyA])),
        axis(any(&[ArrowDown]) || letters && any(&[KeyS]), any(&[ArrowUp]) || any(&[KeyW])),
    );
    keys.rotate = axis(any(&[KeyE]), any(&[KeyQ]));
}
