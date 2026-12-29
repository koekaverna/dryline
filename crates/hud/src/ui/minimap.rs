//! The survey plate: terrain, glass, fog, forces, storm and camera frame.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::UiGlobalTransform;
use dryline_sim::{Command, Ground, Kind, Radar, Tile, V2, Visibility, World, stats, sun};
use dryline_view::{MainCamera, Orders, Selection, Sim};

use crate::camera::{Rig, View};
use crate::control::{Hover, Markers, Mode, UiAction, send_order};
use crate::input::Pointer;
use crate::pick;
use crate::session::Screen;
use crate::HudSet;

/// Texture pixels per map tile.
const DETAIL: i32 = 3;

#[derive(Resource)]
pub struct MapImage(pub Handle<Image>);

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(PreStartup, create)
        .add_systems(Update, click.in_set(HudSet::Control))
        .add_systems(Update, paint.in_set(HudSet::Draw));
}

fn create(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let size = Extent3d { width: 96 * DETAIL as u32, height: 96 * DETAIL as u32, depth_or_array_layers: 1 };
    let image = Image::new_fill(
        size,
        TextureDimension::D2,
        &[8, 14, 16, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    commands.insert_resource(MapImage(images.add(image)));
}

fn click(
    pointer: Res<Pointer>,
    hover: Res<Hover>,
    screen: Res<State<Screen>>,
    sim: Res<Sim>,
    selection: Res<Selection>,
    camera: Query<&Camera, With<MainCamera>>,
    plate: Query<(&UiAction, &ComputedNode, &UiGlobalTransform)>,
    mut mode: ResMut<Mode>,
    mut rig: ResMut<Rig>,
    mut orders: ResMut<Orders>,
    mut markers: ResMut<Markers>,
    mut dragging: Local<bool>,
) {
    // Only a press that began on the plate steers the camera.
    *dragging &= pointer.primary.down;
    if *screen.get() != Screen::Playing || hover.action != Some(UiAction::Minimap) {
        return;
    }
    if sim.world.radar(sim.local) != Radar::Online {
        return;
    }
    let factor = camera.iter().next().and_then(Camera::target_scaling_factor).unwrap_or(1.0);
    let Some(cursor) = pointer.pos else { return };
    let Some((_, node, at)) = plate.iter().find(|p| *p.0 == UiAction::Minimap) else { return };
    let Some(inverse) = at.try_inverse() else { return };
    let uv = inverse.transform_point2(cursor * factor) / node.size + 0.5;
    let map = V2::new(uv.x * sim.world.map.width as f32, uv.y * sim.world.map.height as f32);
    if let Mode::Kindle(crucible) = *mode {
        if pointer.primary.pressed {
            orders.0.push(Command::Kindle { crucible, at: map });
        }
        if pointer.primary.pressed || pointer.secondary.pressed {
            *mode = Mode::Normal;
        }
        return;
    }
    let attack = *mode == Mode::AttackMove;
    if pointer.secondary.pressed || attack && pointer.primary.pressed {
        send_order(&sim, &selection.0, None, map, attack, &mut orders, &mut markers);
        *mode = Mode::Normal;
        return;
    }
    *dragging |= pointer.primary.pressed;
    if *dragging {
        rig.focus = Vec2::new(map.x, map.y);
    }
}

struct Canvas<'a> {
    data: &'a mut [u8],
    width: i32,
    height: i32,
}

impl Canvas<'_> {
    fn put(&mut self, x: i32, y: i32, c: [u8; 3]) {
        if x >= 0 && y >= 0 && x < self.width && y < self.height {
            let i = ((y * self.width + x) * 4) as usize;
            self.data[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }

    fn square(&mut self, centre: Vec2, half: Vec2, c: [u8; 3]) {
        for y in (centre.y - half.y).round() as i32..(centre.y + half.y).round() as i32 {
            for x in (centre.x - half.x).round() as i32..(centre.x + half.x).round() as i32 {
                self.put(x, y, c);
            }
        }
    }

    /// A circle in map coordinates, two pixels thick.
    fn ring(&mut self, centre: V2, radius: f32, c: [u8; 3]) {
        let centre = Vec2::new(centre.x, centre.y) * DETAIL as f32;
        for i in 0..160 {
            let a = Vec2::from_angle(i as f32 / 160.0 * std::f32::consts::TAU);
            for r in [radius * DETAIL as f32, radius * DETAIL as f32 - 1.0] {
                let p = centre + a * r;
                self.put(p.x as i32, p.y as i32, c);
            }
        }
    }

    fn line(&mut self, a: Vec2, b: Vec2, c: [u8; 3]) {
        let steps = a.distance(b).ceil().clamp(1.0, 2000.0) as i32;
        for i in 0..=steps {
            let p = a.lerp(b, i as f32 / steps as f32);
            self.put(p.x as i32, p.y as i32, c);
        }
    }
}

fn terrain(ground: Ground, glass: u16) -> [u8; 3] {
    if glass > 0 {
        let k = (glass as f32 / 900.0).min(1.0);
        return [(40.0 + 40.0 * k) as u8, (150.0 + 100.0 * k) as u8, (140.0 + 90.0 * k) as u8];
    }
    match ground {
        Ground::Sand => [150, 112, 66],
        Ground::Dune => [126, 92, 54],
        Ground::Rock => [112, 104, 96],
        Ground::Cliff => [54, 44, 40],
    }
}

/// What a jammed radar shows: smeared grain in the colours of the storm and a bright
/// band that rolls down the plate.
fn snow(x: i32, y: i32, frame: i32) -> [u8; 3] {
    // Runs of three tiles, shifted on every row.
    let shift = noise(0, y, frame) as i32 % 7;
    let grain = f32::from(noise((x + shift) / 3, y, frame)) / 255.0;
    let speck = if noise(x, y, frame) > 236 { 0.45 } else { 0.0 };
    let band = (1.0 - ((y - frame * 5).rem_euclid(BAND_EVERY) as f32 / 10.0)).max(0.0);
    let k = 0.06 + 0.26 * grain * grain + speck + 0.28 * band * (0.4 + 0.6 * grain);
    [200.0, 190.0, 255.0].map(|c| (c * k).min(255.0) as u8)
}

/// Rows between two bright bands of static.
const BAND_EVERY: i32 = 70;

fn noise(x: i32, y: i32, frame: i32) -> u8 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ (frame as u32).wrapping_mul(0xC2B2_AE3D);
    h = (h ^ h >> 15).wrapping_mul(0x2C1B_3C6D);
    (h ^ h >> 13) as u8
}

fn faction_rgb(world: &World, owner: dryline_sim::PlayerId, local: dryline_sim::PlayerId) -> [u8; 3] {
    if owner != local {
        return [255, 70, 55];
    }
    let faction = world.players.iter().find(|p| p.id == owner).map(|p| p.faction);
    let c = faction.map_or(Color::WHITE, crate::theme::accent).to_srgba().to_u8_array();
    [c[0], c[1], c[2]]
}

fn paint(
    time: Res<Time<Real>>,
    sim: Res<Sim>,
    view: Res<View>,
    rig: Res<Rig>,
    map: Res<MapImage>,
    mut images: ResMut<Assets<Image>>,
    mut since: Local<f32>,
    mut frame: Local<i32>,
) {
    *since += time.delta_secs();
    if *since < 0.1 {
        return;
    }
    let world = &sim.world;
    let radar = world.radar(sim.local);
    let online = radar == Radar::Online;
    let Some(mut image) = images.get_mut(&map.0) else { return };
    let (width, height) = (image.width() as i32, image.height() as i32);
    let Some(data) = image.data.as_mut() else { return };
    *since = 0.0;
    *frame = (*frame + 1) % 10_000;
    let mut canvas = Canvas { data, width, height };
    let d = DETAIL as f32;
    for y in 0..world.map.height {
        for x in 0..world.map.width {
            let t = Tile::new(x, y);
            // Offline the plate shows only its graticule.
            let base = if x % 12 == 0 || y % 12 == 0 { [22, 36, 40] } else { [9, 16, 19] };
            let color = match (online, world.visibility(sim.local, t), world.map.get(t)) {
                // Changes at half the pace of the plate, or it is tiring to look at.
                _ if radar == Radar::Jammed => snow(x, y, *frame / 2),
                (true, Visibility::Visible, Some(c)) => terrain(c.ground, c.glass),
                (true, Visibility::Explored, Some(c)) => terrain(c.ground, c.glass).map(|v| v / 5 * 2),
                _ => base,
            };
            for py in 0..DETAIL {
                for px in 0..DETAIL {
                    canvas.put(x * DETAIL + px, y * DETAIL + py, color);
                }
            }
        }
    }
    if !online {
        return;
    }
    for e in world.entities.iter().filter(|e| pick::visible(world, sim.local, e)) {
        let color = faction_rgb(world, e.owner, sim.local);
        let half = match e.kind {
            Kind::Unit(_) => Vec2::splat(d * 0.75),
            Kind::Structure(_) => {
                let (w, h) = stats(e.kind).footprint;
                Vec2::new(w as f32, h as f32) * d * 0.5
            }
        };
        let centre = Vec2::new(e.pos.x, e.pos.y) * d;
        canvas.square(centre, half + Vec2::ONE, [0, 0, 0]);
        canvas.square(centre, half, color);
    }
    if let Some(storm) = world.storm {
        canvas.ring(storm.center, storm.radius, [200, 190, 255]);
    }
    for s in &world.suns {
        // Closes in on the landing point as the sun comes down.
        canvas.ring(s.at, sun::RADIUS, [255, 90, 60]);
        canvas.ring(s.at, sun::RADIUS * (1.0 + 2.0 * (1.0 - s.fall)), [255, 190, 80]);
    }
    let corners = [Vec2::ZERO, Vec2::new(view.size.x, 0.0), view.size, Vec2::new(0.0, view.size.y)]
        .map(|c| view.on_plane(c, rig.height).map(|p| Vec2::new(p.x, p.y) * d));
    for i in 0..4 {
        if let (Some(a), Some(b)) = (corners[i], corners[(i + 1) % 4]) {
            canvas.line(a, b, [255, 244, 214]);
        }
    }
}
