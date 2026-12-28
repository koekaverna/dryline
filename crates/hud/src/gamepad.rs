//! Virtual cursor, button mapping and the radial build menu.

use bevy::prelude::*;
use dryline_sim::{Command, Kind};
use dryline_view::{Orders, Selection, Sim};

use crate::build::STRUCTURES;
use crate::camera::{Rig, View};
use crate::control::{Clicked, Hover, Markers, Mode, Notices, UNITS, UiAction, send_order};
use crate::input::{Button, Device, Pointer, PointerRead};
use crate::session::Screen;
use crate::{HudSet, pick};

const CURSOR_SPEED: f32 = 850.0;
const SNAP: f32 = 34.0;
const DEAD: f32 = 0.18;

#[derive(Resource, Debug, Default)]
pub struct Radial {
    pub open: bool,
    pub sector: usize,
    /// Set for the frame it closes, so B does not also clear the selection.
    closing: bool,
}

pub fn radial_items() -> impl Iterator<Item = Kind> {
    STRUCTURES.into_iter().map(Kind::Structure).chain(UNITS.into_iter().map(Kind::Unit))
}

/// Sector under a stick direction (+y up), sector 0 at the top, clockwise.
pub fn sector(stick: Vec2, count: usize) -> usize {
    let turn = stick.x.atan2(stick.y) / std::f32::consts::TAU;
    (turn * count as f32).round().rem_euclid(count as f32) as usize
}

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Radial>()
        .add_systems(PreUpdate, cursor.after(PointerRead))
        .add_systems(Update, buttons.in_set(HudSet::Control));
}

fn stick(v: Vec2) -> Vec2 {
    let len = v.length();
    if len < DEAD { Vec2::ZERO } else { v / len * ((len - DEAD) / (1.0 - DEAD)).min(1.0) }
}

fn cursor(
    pads: Query<&Gamepad>,
    time: Res<Time<Real>>,
    view: Res<View>,
    sim: Res<Sim>,
    screen: Res<State<Screen>>,
    mut radial: ResMut<Radial>,
    mut pointer: ResMut<Pointer>,
    mut clicks: MessageWriter<Clicked>,
) {
    let Some(pad) = pads.iter().find(|p| {
        p.get_just_pressed().next().is_some() || p.left_stick().length() > DEAD || p.right_stick().length() > DEAD
    })
    .or_else(|| (pointer.device == Device::Pad).then(|| pads.iter().next()).flatten()) else {
        pointer.pad_pan = Vec2::ZERO;
        (pointer.pad_zoom, pointer.pad_rotate) = (0.0, 0.0);
        return;
    };
    if pointer.device != Device::Pad {
        pointer.device = Device::Pad;
        pointer.pos = Some(view.size * 0.5);
    }
    let dt = time.delta_secs().min(0.05);
    let axis = |plus, minus| pad.get(plus).unwrap_or(0.0) - pad.get(minus).unwrap_or(0.0);
    let held = |b| f32::from(u8::from(pad.pressed(b)));
    let left = stick(pad.left_stick());
    let right = stick(pad.right_stick());
    pointer.pad_pan = Vec2::new(right.x, -right.y);
    pointer.pad_zoom = axis(GamepadButton::RightTrigger2, GamepadButton::LeftTrigger2);
    pointer.pad_rotate = (held(GamepadButton::DPadRight) - held(GamepadButton::DPadLeft)) * 1.6;
    pointer.scroll = 0.0;
    pointer.camera_drag = false;

    radial.closing = false;
    if *screen.get() != Screen::Playing {
        radial.open = false;
    } else if pad.just_pressed(GamepadButton::North) {
        radial.closing = radial.open;
        radial.open = !radial.open;
    }
    if radial.open {
        let count = radial_items().count();
        if pad.left_stick().length() > 0.5 {
            radial.sector = sector(pad.left_stick(), count);
        }
        let confirm = pad.just_pressed(GamepadButton::South);
        let cancel = pad.just_pressed(GamepadButton::West);
        if let Some(kind) = radial_items().nth(radial.sector)
            && (confirm || cancel)
        {
            clicks.write(Clicked { action: UiAction::Card(kind), secondary: cancel });
            // A ready structure goes straight to the ghost.
            let card = crate::build::card(&sim.world, sim.local, kind);
            if confirm && (card.ready || card.armed) {
                radial.open = false;
            }
        }
        if pad.just_pressed(GamepadButton::East) {
            radial.open = false;
            radial.closing = true;
        }
        pointer.primary = Button::default();
        pointer.secondary = Button::default();
        return;
    }

    pointer.primary = Button::read(pad.digital(), GamepadButton::South);
    pointer.secondary = Button::read(pad.digital(), GamepadButton::West);

    let Some(mut pos) = pointer.pos else { return };
    let scale = view.size.y / 720.0;
    pos += Vec2::new(left.x, -left.y) * left.length() * CURSOR_SPEED * scale * dt;
    // Gentle pull toward whatever is nearly under a resting cursor.
    if left == Vec2::ZERO && right == Vec2::ZERO && *screen.get() == Screen::Playing {
        let near = sim
            .world
            .entities
            .iter()
            .filter(|e| pick::visible(&sim.world, sim.local, e))
            .filter_map(|e| view.project(sim.smooth_pos(e) + Vec3::Y * 0.35))
            .filter(|p| p.distance(pos) < SNAP * scale)
            .min_by(|a, b| a.distance(pos).total_cmp(&b.distance(pos)));
        if let Some(target) = near {
            pos = pos.lerp(target, 1.0 - (-9.0 * dt).exp());
        }
    }
    pointer.previous = pointer.pos;
    pointer.pos = Some(pos.clamp(Vec2::ZERO, view.size));
}

fn buttons(
    pads: Query<&Gamepad>,
    screen: Res<State<Screen>>,
    radial: Res<Radial>,
    hover: Res<Hover>,
    sim: Res<Sim>,
    mut mode: ResMut<Mode>,
    mut selection: ResMut<Selection>,
    mut orders: ResMut<Orders>,
    mut markers: ResMut<Markers>,
    notices: Res<Notices>,
    mut rig: ResMut<Rig>,
) {
    if *screen.get() != Screen::Playing || radial.open || radial.closing {
        return;
    }
    let pressed = |b| pads.iter().any(|p| p.just_pressed(b));
    if pressed(GamepadButton::East) {
        if *mode != Mode::Normal {
            *mode = Mode::Normal;
        } else {
            selection.0.clear();
        }
    }
    if pressed(GamepadButton::RightTrigger)
        && let Some(at) = hover.ground
    {
        send_order(&sim, &selection.0, hover.entity, at, true, &mut orders, &mut markers);
    }
    if pressed(GamepadButton::LeftTrigger) {
        orders.0.push(Command::Stop { units: selection.0.clone() });
    }
    if pressed(GamepadButton::DPadUp) {
        selection.0 = pick::army(&sim);
    }
    if pressed(GamepadButton::DPadDown) {
        match notices.0.iter().find_map(|n| n.at) {
            Some(at) => rig.focus = Vec2::new(at.x, at.y),
            None => crate::camera::home(&sim, &mut rig),
        }
    }
}
