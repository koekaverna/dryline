//! Angled strategy camera. All projection maths lives in [`View`], so picking
//! works the same with and without a renderer.

use bevy::camera::PerspectiveProjection;
use bevy::prelude::*;
use dryline_sim::{Kind, Map, StructureKind, V2};
use dryline_view::{MainCamera, Sim};

use crate::input::{Device, Keys, Pointer};
use crate::session::{MatchStarted, Screen};
use crate::{HudConfig, HudSet};

const FOV: f32 = 0.66;
const PITCH: f32 = 0.96;
pub const YAW_LIMIT: f32 = 0.8;
pub const ZOOM: (f32, f32) = (13.0, 46.0);
const EDGE: f32 = 6.0;

/// Extra camera translation, for screen shake and the like.
#[derive(Resource, Default, Debug, Clone, Copy)]
pub struct CameraOffset(pub Vec3);

/// Where the camera wants to be.
#[derive(Resource, Debug, Clone, Copy)]
pub struct Rig {
    pub focus: Vec2,
    pub distance: f32,
    pub yaw: f32,
    /// Smoothed zoom and focus height actually on screen.
    pub shown_distance: f32,
    pub height: f32,
    /// Cursor position that must stay over the same ground while zooming.
    anchor: Option<Vec2>,
    velocity: Vec2,
}

impl Default for Rig {
    fn default() -> Self {
        Self { focus: Vec2::splat(16.0), distance: 27.0, yaw: 0.0, shown_distance: 27.0, height: 0.9, anchor: None, velocity: Vec2::ZERO }
    }
}

/// Snapshot of the camera for projecting between screen and map.
#[derive(Resource, Debug, Clone, Copy)]
pub struct View {
    pub eye: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub forward: Vec3,
    tan_half: f32,
    /// Logical size of the viewport.
    pub size: Vec2,
}

impl View {
    pub fn new(rig: &Rig, size: Vec2) -> Self {
        let target = Vec3::new(rig.focus.x, rig.height, rig.focus.y);
        let back = Vec3::new(rig.yaw.sin() * PITCH.cos(), PITCH.sin(), rig.yaw.cos() * PITCH.cos());
        let eye = target + back * rig.shown_distance;
        let forward = -back;
        let right = forward.cross(Vec3::Y).normalize();
        Self { eye, right, up: right.cross(forward), forward, tan_half: (FOV * 0.5).tan(), size }
    }

    fn aspect(&self) -> f32 {
        self.size.x / self.size.y
    }

    pub fn project(&self, p: Vec3) -> Option<Vec2> {
        let d = p - self.eye;
        let depth = d.dot(self.forward);
        if depth < 0.1 {
            return None;
        }
        let x = d.dot(self.right) / (depth * self.tan_half * self.aspect());
        let y = d.dot(self.up) / (depth * self.tan_half);
        Some(Vec2::new(x + 1.0, 1.0 - y) * 0.5 * self.size)
    }

    /// Ray through a screen point: origin and unit direction.
    pub fn ray(&self, screen: Vec2) -> (Vec3, Vec3) {
        let n = screen / self.size * 2.0 - Vec2::ONE;
        let dir = self.forward + self.right * (n.x * self.tan_half * self.aspect()) - self.up * (n.y * self.tan_half);
        (self.eye, dir.normalize())
    }

    /// Where the ray meets a horizontal plane.
    pub fn on_plane(&self, screen: Vec2, height: f32) -> Option<V2> {
        let (from, dir) = self.ray(screen);
        let t = (height - from.y) / dir.y;
        (t > 0.0).then(|| V2::new(from.x + dir.x * t, from.z + dir.z * t))
    }

    /// Where the ray meets the terrain.
    pub fn ground(&self, screen: Vec2, map: &Map) -> Option<V2> {
        let (from, dir) = self.ray(screen);
        if dir.y >= -0.01 {
            return None;
        }
        let at = |t: f32| from + dir * t;
        let below = |p: Vec3| p.y <= map.elevation(V2::new(p.x, p.z));
        // Start above the tallest cliff, march, then bisect.
        let mut near = ((from.y - 4.0) / -dir.y).max(0.0);
        let mut far = near;
        while !below(at(far)) {
            near = far;
            far += 0.5;
            if far > 200.0 {
                return None;
            }
        }
        for _ in 0..12 {
            let mid = (near + far) * 0.5;
            if below(at(mid)) { far = mid } else { near = mid }
        }
        let p = at(far);
        let inside = p.x >= 0.0 && p.z >= 0.0 && p.x < map.width as f32 && p.z < map.height as f32;
        inside.then(|| V2::new(p.x, p.z))
    }

    /// Screen-space direction of a map direction, +x right and +y down.
    pub fn screen_direction(&self, d: V2) -> Vec2 {
        let world = Vec3::new(d.x, 0.0, d.y);
        let flat_up = Vec3::new(self.forward.x, 0.0, self.forward.z).normalize();
        Vec2::new(world.dot(self.right), -world.dot(flat_up)).normalize_or_zero()
    }
}

/// Pan input in screen space turned into a map direction.
pub fn pan_direction(input: Vec2, yaw: f32) -> Vec2 {
    Vec2::from_angle(-yaw).rotate(input)
}

pub fn clamp_focus(focus: Vec2, map: &Map) -> Vec2 {
    focus.clamp(Vec2::splat(2.0), Vec2::new(map.width as f32 - 2.0, map.height as f32 - 2.0))
}

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Rig>()
        .init_resource::<CameraOffset>()
        .insert_resource(View::new(&Rig::default(), Vec2::new(1280.0, 720.0)))
        .add_systems(Startup, spawn)
        .add_systems(Update, (go_home, steer, apply).chain().in_set(HudSet::Camera));
}

fn spawn(mut commands: Commands, sim: Res<Sim>, mut rig: ResMut<Rig>) {
    commands.spawn((
        Camera3d::default(),
        MainCamera,
        IsDefaultUiCamera,
        Projection::Perspective(PerspectiveProjection { fov: FOV, far: 400.0, ..default() }),
        Transform::default(),
    ));
    home(&sim, &mut rig);
}

/// Centres the camera on the local player's base.
pub(crate) fn home(sim: &Sim, rig: &mut Rig) {
    let base = sim
        .world
        .entities
        .iter()
        .filter(|e| e.owner == sim.local)
        .find(|e| e.kind == Kind::Structure(StructureKind::Anchor))
        .or_else(|| sim.world.entities.iter().find(|e| e.owner == sim.local));
    if let Some(base) = base {
        // Slightly below centre so the base clears the bottom panels.
        rig.focus = Vec2::new(base.pos.x, base.pos.y) + pan_direction(Vec2::new(0.0, 2.0), rig.yaw);
        rig.height = sim.world.map.elevation(base.pos);
    }
}

fn go_home(mut started: MessageReader<MatchStarted>, sim: Res<Sim>, mut rig: ResMut<Rig>) {
    if started.read().last().is_some() {
        *rig = Rig::default();
        home(&sim, &mut rig);
    }
}

fn steer(
    time: Res<Time<Real>>,
    keys: Res<Keys>,
    pointer: Res<Pointer>,
    config: Res<HudConfig>,
    screen: Res<State<Screen>>,
    sim: Res<Sim>,
    view: Res<View>,
    mut rig: ResMut<Rig>,
) {
    let dt = time.delta_secs().min(0.05);
    if screen.get().is_outside() {
        // A slow look around behind the menu.
        let wanted = 0.32 * (time.elapsed_secs() * 0.07).sin();
        rig.yaw += (wanted - rig.yaw) * (1.0 - (-0.8 * dt).exp());
        if crate::session::untouched(&sim) {
            // Closer than in play, with the base in the open left of the plates.
            (rig.distance, rig.shown_distance) = (21.0, 21.0);
            home(&sim, &mut rig);
            let aside = pan_direction(Vec2::new(10.5, 0.5), rig.yaw);
            rig.focus += aside;
        }
    }
    if *screen.get() != Screen::Playing {
        return;
    }
    let mut pan = keys.pan + pointer.pad_pan;
    if config.edge_scroll
        && pointer.device == Device::Mouse
        && let Some(p) = pointer.pos
    {
        let edge = |v: f32, size: f32| if v <= EDGE { -1.0 } else if v >= size - EDGE { 1.0 } else { 0.0 };
        pan += Vec2::new(edge(p.x, view.size.x), edge(p.y, view.size.y));
    }
    let speed = rig.shown_distance * 0.9;
    let wanted = pan_direction(pan.clamp_length_max(1.0), rig.yaw) * speed;
    rig.velocity = rig.velocity.lerp(wanted, 1.0 - (-14.0 * dt).exp());
    let step = rig.velocity * dt;
    rig.focus += step;

    if pointer.camera_drag
        && let (Some(now), Some(before)) = (pointer.pos, pointer.previous)
        && let (Some(a), Some(b)) = (view.on_plane(before, rig.height), view.on_plane(now, rig.height))
    {
        // Alt turns the drag into rotation.
        if keys.alt {
            rig.yaw += (now.x - before.x) * 0.006;
        } else {
            rig.focus += Vec2::new(a.x - b.x, a.y - b.y);
        }
    }
    rig.yaw = (rig.yaw + keys.rotate * dt * 1.6 + pointer.pad_rotate * dt).clamp(-YAW_LIMIT, YAW_LIMIT);

    let zoom = pointer.scroll + pointer.pad_zoom * dt * 6.0;
    if zoom != 0.0 {
        rig.distance = (rig.distance * 0.88f32.powf(zoom)).clamp(ZOOM.0, ZOOM.1);
        rig.anchor = pointer.pos;
    }
    let before = rig.anchor.and_then(|a| View::new(&rig, view.size).on_plane(a, rig.height));
    let k = 1.0 - (-12.0 * dt).exp();
    rig.shown_distance += (rig.distance - rig.shown_distance) * k;
    if let (Some(anchor), Some(before)) = (rig.anchor, before)
        && let Some(after) = View::new(&rig, view.size).on_plane(anchor, rig.height)
    {
        rig.focus += Vec2::new(before.x - after.x, before.y - after.y);
    }
    if (rig.distance - rig.shown_distance).abs() < 0.02 {
        rig.anchor = None;
    }
    rig.focus = clamp_focus(rig.focus, &sim.world.map);
    let ground = sim.world.map.elevation(V2::new(rig.focus.x, rig.focus.y));
    rig.height += (ground - rig.height) * (1.0 - (-5.0 * dt).exp());
}

fn apply(
    rig: Res<Rig>,
    offset: Res<CameraOffset>,
    mut view: ResMut<View>,
    camera: Single<(&Camera, &mut Transform), With<MainCamera>>,
) {
    let (camera, mut transform) = camera.into_inner();
    let size = camera.logical_viewport_size().unwrap_or(view.size);
    *view = View::new(&rig, size);
    *transform = Transform::from_translation(view.eye + offset.0).looking_to(view.forward, view.up);
}
