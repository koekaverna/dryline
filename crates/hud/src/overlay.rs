//! Marks drawn over the battlefield: rings, bars, markers, ghost and cursor hint.

use bevy::prelude::*;
use dryline_sim::{Kind, StructureKind, Tile, V2, stats, sun};
use dryline_view::{Selection, Sim};

use crate::build;
use crate::camera::View;
use crate::control::{Hover, Markers, Mode, Selecting};
use crate::gamepad::Radial;
use crate::art::{Art, Gallery};
use crate::icons::Reticle;
use crate::input::{Device, Pointer};
use crate::orders::OrderKind;
use crate::pick;
use crate::session::Screen;
use crate::strings::{self, S};
use crate::theme::{self, AMBER, DANGER, INK, TEAL, UiFont};
use crate::ui::{UiSize, text};
use crate::{HudSet, Lang};

/// Dark underlay that keeps lines readable on bright sand.
#[derive(Default, Reflect, GizmoConfigGroup)]
struct Halo;

#[derive(Default, Reflect, GizmoConfigGroup)]
struct Etched;

#[derive(Component)]
struct Bar(usize);
#[derive(Component)]
struct BarFill(usize);
#[derive(Component)]
struct CargoFill(usize);
#[derive(Component)]
struct BoxNode;
#[derive(Component)]
struct Hint;
#[derive(Component)]
struct PadCursor;
/// Stands in for the system cursor while the browser has given us the mouse.
#[derive(Component)]
struct OwnCursor;
#[derive(Component)]
struct GhostTile(usize);

#[derive(Resource)]
struct GhostMaterials {
    good: Handle<StandardMaterial>,
    bad: Handle<StandardMaterial>,
    far: Handle<StandardMaterial>,
}

const BARS: usize = 96;
const GHOSTS: usize = 9;
/// Size of our cursor, and where in it the tip is, as in `Art::Cursor`.
const HAND: f32 = 34.0;
const HAND_TIP: Vec2 = Vec2::new(6.0 / 96.0 * HAND, 6.0 / 96.0 * HAND);

pub(crate) fn plugin(app: &mut App) {
    app.init_gizmo_group::<Halo>()
        .init_gizmo_group::<Etched>()
        .add_systems(Startup, (spawn_nodes, spawn_ghost, configure))
        .add_systems(Update, (rings, markers, ghost, aim, bars, selection_box, hint, pad_cursor, own_cursor).in_set(HudSet::Draw));
}

fn configure(mut store: ResMut<GizmoConfigStore>) {
    let (halo, _) = store.config_mut::<Halo>();
    halo.depth_bias = -0.9;
    halo.line.width = 5.0;
    let (line, _) = store.config_mut::<Etched>();
    line.depth_bias = -1.0;
    line.line.width = 2.2;
}

fn spawn_nodes(mut commands: Commands, font: Res<UiFont>, reticle: Res<Reticle>, art: Res<Gallery>) {
    let hidden = || Node { position_type: PositionType::Absolute, display: Display::None, ..default() };
    for i in 0..BARS {
        commands.spawn((
            Bar(i),
            Node { border: UiRect::all(Val::Px(1.0)), flex_direction: FlexDirection::Column, ..hidden() },
            BackgroundColor(Color::srgba(0.02, 0.03, 0.03, 0.9)),
            BorderColor::all(Color::BLACK),
            GlobalZIndex(-2),
            children![
                (BarFill(i), Node { height: Val::Px(4.0), ..default() }, BackgroundColor(TEAL)),
                (CargoFill(i), Node { height: Val::Px(3.0), ..default() }, BackgroundColor(AMBER)),
            ],
        ));
    }
    commands.spawn((
        BoxNode,
        Node { border: UiRect::all(Val::Px(1.5)), ..hidden() },
        BackgroundColor(TEAL.with_alpha(0.12)),
        BorderColor::all(TEAL),
        GlobalZIndex(-1),
    ));
    commands.spawn((
        Hint,
        Node { padding: UiRect::axes(Val::Px(7.0), Val::Px(3.0)), border: UiRect::left(Val::Px(2.0)), ..hidden() },
        BackgroundColor(theme::GLASS),
        BorderColor::all(AMBER),
        GlobalZIndex(60),
        children![text(&font, 13.0, INK, "")],
    ));
    commands.spawn((
        PadCursor,
        Node { width: Val::Px(34.0), height: Val::Px(34.0), ..hidden() },
        ImageNode::new(reticle.0.clone()).with_color(AMBER),
        GlobalZIndex(70),
    ));
    commands.spawn((
        OwnCursor,
        Node { width: Val::Px(HAND), height: Val::Px(HAND), ..hidden() },
        art.picture(Art::Cursor),
        GlobalZIndex(80),
    ));
}

fn spawn_ghost(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let mut tint = |color: Color| {
        materials.add(StandardMaterial {
            base_color: color.with_alpha(0.45),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            depth_bias: 100.0,
            ..default()
        })
    };
    let set = GhostMaterials { good: tint(TEAL), bad: tint(DANGER), far: tint(AMBER) };
    let mesh = meshes.add(Plane3d::default().mesh().size(0.92, 0.92));
    for i in 0..GHOSTS {
        commands.spawn((GhostTile(i), Mesh3d(mesh.clone()), MeshMaterial3d(set.good.clone()), Visibility::Hidden));
    }
    commands.insert_resource(set);
}

/// Both passes of one line strip.
fn stroke(halo: &mut Gizmos<Halo>, line: &mut Gizmos<Etched>, points: Vec<Vec3>, color: Color) {
    halo.linestrip(points.iter().copied(), Color::srgba(0.0, 0.0, 0.0, 0.55));
    line.linestrip(points, color);
}

fn circle(sim: &Sim, centre: Vec3, radius: f32) -> Vec<Vec3> {
    // Enough points for a big one to follow the ground.
    let n = ((radius * 12.0) as u32).clamp(32, 96);
    (0..=n)
        .map(|i| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            let p = V2::new(centre.x + a.cos() * radius, centre.z + a.sin() * radius);
            sim.ground(p) + Vec3::Y * 0.07
        })
        .collect()
}

/// Corner brackets around a footprint.
fn brackets(halo: &mut Gizmos<Halo>, line: &mut Gizmos<Etched>, centre: Vec3, size: (i32, i32), color: Color) {
    let half = Vec2::new(size.0 as f32, size.1 as f32) * 0.5 + Vec2::splat(0.08);
    for sign in [Vec2::new(1.0, 1.0), Vec2::new(1.0, -1.0), Vec2::new(-1.0, 1.0), Vec2::new(-1.0, -1.0)] {
        let corner = centre + Vec3::new(half.x * sign.x, 0.08, half.y * sign.y);
        let along_x = corner - Vec3::X * sign.x * 0.55;
        let along_z = corner - Vec3::Z * sign.y * 0.55;
        stroke(halo, line, vec![along_x, corner, along_z], color);
    }
}

fn rings(
    sim: Res<Sim>,
    selection: Res<Selection>,
    hover: Res<Hover>,
    screen: Res<State<Screen>>,
    mut halo: Gizmos<Halo>,
    mut line: Gizmos<Etched>,
) {
    if screen.get().is_outside() {
        return;
    }
    let hovered = hover.entity.filter(|id| !selection.0.contains(id));
    let marked = selection.0.iter().map(|&id| (id, true)).chain(hovered.map(|id| (id, false)));
    for (id, selected) in marked {
        let Some(e) = sim.world.entity(id) else { continue };
        let own = e.owner == sim.local;
        let color = match (own, selected) {
            (true, true) => Color::srgb(0.55, 1.0, 0.9),
            (false, _) => DANGER,
            (true, false) => INK.with_alpha(0.75),
        };
        let pos = sim.smooth_pos(e);
        match e.kind {
            Kind::Unit(_) => stroke(&mut halo, &mut line, circle(&sim, pos, stats(e.kind).radius + 0.18), color),
            Kind::Structure(_) => brackets(&mut halo, &mut line, pos, stats(e.kind).footprint, color),
        }
        // Rally point of a selected Foundry.
        if selected
            && own
            && e.kind == Kind::Structure(StructureKind::Foundry)
            && let Some(rally) = e.rally
        {
            let to = sim.ground(rally) + Vec3::Y * 0.08;
            stroke(&mut halo, &mut line, vec![pos + Vec3::Y * 0.08, to], AMBER.with_alpha(0.7));
            stroke(&mut halo, &mut line, vec![to, to + Vec3::Y * 1.3, to + Vec3::new(0.6, 1.05, 0.0), to + Vec3::Y * 0.8], AMBER);
        }
    }
}

fn markers(sim: Res<Sim>, markers: Res<Markers>, mut halo: Gizmos<Halo>, mut line: Gizmos<Etched>) {
    for m in &markers.0 {
        let color = match m.kind {
            OrderKind::Attack | OrderKind::AttackMove => DANGER,
            OrderKind::Harvest => TEAL,
            OrderKind::Move | OrderKind::Rally => AMBER,
        };
        let at = sim.ground(m.at) + Vec3::Y * 0.1;
        let r = 0.9 - m.age * 0.75;
        stroke(&mut halo, &mut line, circle(&sim, at, r), color);
        for d in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
            stroke(&mut halo, &mut line, vec![at + d * (r + 0.4), at + d * (r + 0.05)], color);
        }
    }
}

/// Half a second goes by while a browser compiles the material of the ghost, and the
/// picture stands still. Behind the menu nobody notices, so a speck of it is drawn there.
const SPECK: f32 = 1e-3;

fn ghost(
    sim: Res<Sim>,
    hover: Res<Hover>,
    screen: Res<State<Screen>>,
    view: Res<View>,
    materials: Res<GhostMaterials>,
    mut tiles: Query<(&GhostTile, &mut Transform, &mut Visibility, &mut MeshMaterial3d<StandardMaterial>)>,
    mut halo: Gizmos<Halo>,
    mut line: Gizmos<Etched>,
) {
    let mut cells = Vec::new();
    if let Some((kind, at, check)) = hover.ghost {
        let (w, h) = stats(Kind::Structure(kind)).footprint;
        let list: Vec<Tile> = (0..h).flat_map(|y| (0..w).map(move |x| Tile::new(at.x + x, at.y + y))).collect();
        let top = list.iter().map(|t| sim.world.map.elevation(t.center())).fold(0.0, f32::max) + 0.06;
        for t in list {
            let material = if build::tile_blocked(&sim.world, sim.local, t) {
                &materials.bad
            } else if check.is_err() {
                &materials.far
            } else {
                &materials.good
            };
            let centre = Vec3::new(t.center().x, top, t.center().y);
            // Crossed out on top of everything, since the obstacle hides the tile itself.
            if build::tile_blocked(&sim.world, sim.local, t) {
                for (x, z) in [(0.35, 0.35), (0.35, -0.35)] {
                    let d = Vec3::new(x, 0.0, z);
                    stroke(&mut halo, &mut line, vec![centre - d, centre + d], DANGER);
                }
            }
            cells.push((centre, material.clone()));
        }
        let centre = Vec3::new(at.x as f32 + w as f32 * 0.5, top, at.y as f32 + h as f32 * 0.5);
        brackets(&mut halo, &mut line, centre, (w, h), if check.is_ok() { TEAL } else { DANGER });
    }
    let mut size = 1.0;
    if screen.get().is_outside() {
        size = SPECK;
        let ahead = view.eye + view.forward * 10.0;
        cells = vec![(ahead, materials.good.clone())];
        halo.linestrip([ahead, ahead + Vec3::X * SPECK], Color::NONE);
        line.linestrip([ahead, ahead + Vec3::X * SPECK], Color::NONE);
    }
    for (tile, mut transform, mut visibility, mut material) in &mut tiles {
        match cells.get(tile.0) {
            Some((pos, wanted)) => {
                transform.translation = *pos;
                transform.scale = Vec3::splat(size);
                material.0 = wanted.clone();
                *visibility = Visibility::Visible;
            }
            None => *visibility = Visibility::Hidden,
        }
    }
}

/// Entities the player would lose to a Small Sun falling at `at`.
fn own_in_reach(sim: &Sim, at: V2) -> bool {
    sim.world.entities.iter().any(|e| {
        let (w, h) = stats(e.kind).footprint;
        let out = Vec2::new((at.x - e.pos.x).abs() - w as f32 * 0.5, (at.y - e.pos.y).abs() - h as f32 * 0.5);
        e.owner == sim.local && out.max(Vec2::ZERO).length() < sun::RADIUS
    })
}

/// Where a Small Sun would land: certain death inside, harm out to the edge.
fn aim(sim: Res<Sim>, mode: Res<Mode>, hover: Res<Hover>, mut halo: Gizmos<Halo>, mut line: Gizmos<Etched>) {
    let (Mode::Kindle(_), Some(at)) = (*mode, hover.ground) else { return };
    let centre = sim.ground(at);
    stroke(&mut halo, &mut line, circle(&sim, centre, sun::RADIUS), AMBER);
    stroke(&mut halo, &mut line, circle(&sim, centre, sun::CORE), DANGER);
    for d in [V2::new(1.0, 0.0), V2::new(-1.0, 0.0), V2::new(0.0, 1.0), V2::new(0.0, -1.0)] {
        let spoke = [sun::CORE, sun::RADIUS].map(|r| sim.ground(at + d * r) + Vec3::Y * 0.07);
        stroke(&mut halo, &mut line, spoke.to_vec(), AMBER);
    }
}

struct BarData {
    at: Vec2,
    width: f32,
    health: f32,
    cargo: Option<f32>,
    enemy: bool,
}

fn bars(
    sim: Res<Sim>,
    view: Res<View>,
    ui: Res<UiSize>,
    selection: Res<Selection>,
    hover: Res<Hover>,
    screen: Res<State<Screen>>,
    mut bars: Query<(&Bar, &mut Node), (Without<BarFill>, Without<CargoFill>)>,
    mut fills: Query<(&BarFill, &mut Node, &mut BackgroundColor), (Without<Bar>, Without<CargoFill>)>,
    mut cargos: Query<(&CargoFill, &mut Node), (Without<Bar>, Without<BarFill>)>,
) {
    let mut data = Vec::new();
    if !screen.get().is_outside() {
        for e in &sim.world.entities {
            let selected = selection.0.contains(&e.id);
            let max = stats(e.kind).hp;
            if !(selected || e.hp < max - 0.5 || hover.entity == Some(e.id)) || !pick::visible(&sim.world, sim.local, e) {
                continue;
            }
            let pos = sim.smooth_pos(e) + Vec3::Y * (pick::height(e.kind) + 0.25);
            let size = match e.kind {
                Kind::Unit(_) => stats(e.kind).radius * 2.0 + 0.2,
                Kind::Structure(_) => stats(e.kind).footprint.0 as f32 * 0.8,
            };
            let (Some(at), Some(edge)) = (view.project(pos), view.project(pos + view.right * size)) else { continue };
            let cargo = (selected && e.kind == Kind::Unit(dryline_sim::UnitKind::Gleaner))
                .then(|| e.cargo as f32 / dryline_sim::GLEANER_CAPACITY as f32);
            data.push(BarData {
                at: at / ui.scale,
                width: (edge.distance(at) / ui.scale).clamp(22.0, 110.0),
                health: (e.hp / max).clamp(0.0, 1.0),
                cargo,
                enemy: e.owner != sim.local,
            });
        }
    }
    for (bar, mut node) in &mut bars {
        match data.get(bar.0) {
            Some(d) => {
                node.display = Display::Flex;
                node.width = Val::Px(d.width);
                node.left = Val::Px(d.at.x - d.width * 0.5);
                node.top = Val::Px(d.at.y - 6.0);
            }
            None => node.display = Display::None,
        }
    }
    for (fill, mut node, mut color) in &mut fills {
        let Some(d) = data.get(fill.0) else { continue };
        node.width = Val::Percent(d.health * 100.0);
        color.0 = if d.enemy {
            DANGER
        } else if d.health > 0.6 {
            TEAL
        } else if d.health > 0.3 {
            AMBER
        } else {
            DANGER
        };
    }
    for (fill, mut node) in &mut cargos {
        let Some(d) = data.get(fill.0) else { continue };
        node.display = if d.cargo.is_some() { Display::Flex } else { Display::None };
        node.width = Val::Percent(d.cargo.unwrap_or(0.0) * 100.0);
    }
}

fn selection_box(selecting: Res<Selecting>, ui: Res<UiSize>, mut node: Single<&mut Node, With<BoxNode>>) {
    match selecting.rect {
        Some(r) => {
            node.display = Display::Flex;
            node.left = Val::Px(r.min.x / ui.scale);
            node.top = Val::Px(r.min.y / ui.scale);
            node.width = Val::Px(r.width() / ui.scale);
            node.height = Val::Px(r.height() / ui.scale);
        }
        None => node.display = Display::None,
    }
}

/// Says what a click would do, next to the cursor.
fn hint(
    pointer: Res<Pointer>,
    hover: Res<Hover>,
    mode: Res<Mode>,
    selection: Res<Selection>,
    sim: Res<Sim>,
    lang: Res<Lang>,
    ui: Res<UiSize>,
    node: Single<(&mut Node, &mut BorderColor, &Children), With<Hint>>,
    mut texts: Query<&mut Text>,
) {
    let (mut node, mut border, children) = node.into_inner();
    let own = selection.0.iter().any(|&id| sim.world.entity(id).is_some_and(|e| e.owner == sim.local));
    let armed = selection.0.iter().any(|&id| sim.world.entity(id).is_some_and(|e| stats(e.kind).weapon.is_some()));
    let over_own = hover.entity.and_then(|id| sim.world.entity(id)).is_some_and(|e| e.owner == sim.local);
    let message = match (*mode, hover.ghost, hover.order) {
        (Mode::Place(_), Some((_, _, check)), _) => check.err().map(|e| (strings::place_error(*lang, e), DANGER)),
        (Mode::AttackMove, _, Some(kind)) => Some((strings::order(*lang, kind), DANGER)),
        (Mode::Kindle(_), ..) => hover.ground.filter(|&at| own_in_reach(&sim, at)).map(|_| (strings::tr(*lang, S::KindleOwn), DANGER)),
        // A plain move is only worth a hint over something, or it would follow the cursor forever.
        (_, _, Some(kind)) if own && !(over_own && kind == OrderKind::Move) => {
            let color = match kind {
                OrderKind::Attack => DANGER,
                OrderKind::Harvest => TEAL,
                _ => AMBER,
            };
            let text = if kind == OrderKind::Move && !armed {
                lang.pick("Идти", "Move")
            } else if kind == OrderKind::Move && pointer.device == Device::Pad {
                lang.pick("X: идти · RB: с боем", "X: move · RB: attack-move")
            } else {
                strings::order(*lang, kind)
            };
            Some((text, color))
        }
        _ => None,
    };
    match (message, pointer.pos) {
        (Some((message, color)), Some(pos)) if !hover.over_ui => {
            node.display = Display::Flex;
            node.left = Val::Px(pos.x / ui.scale + 18.0);
            node.top = Val::Px(pos.y / ui.scale + 16.0);
            *border = BorderColor::all(color);
            if let Some(&child) = children.first()
                && let Ok(mut text) = texts.get_mut(child)
                && text.0 != message
            {
                text.0 = message.into();
            }
        }
        _ => node.display = Display::None,
    }
}

fn pad_cursor(pointer: Res<Pointer>, radial: Res<Radial>, ui: Res<UiSize>, mut node: Single<&mut Node, With<PadCursor>>) {
    match pointer.pos.filter(|_| pointer.device == Device::Pad && !radial.open) {
        Some(p) => {
            node.display = Display::Flex;
            node.left = Val::Px(p.x / ui.scale - 17.0);
            node.top = Val::Px(p.y / ui.scale - 17.0);
        }
        None => node.display = Display::None,
    }
}

fn own_cursor(pointer: Res<Pointer>, ui: Res<UiSize>, mut node: Single<&mut Node, With<OwnCursor>>) {
    match pointer.pos.filter(|_| pointer.captured && pointer.device == Device::Mouse) {
        Some(p) => {
            node.display = Display::Flex;
            node.left = Val::Px(p.x / ui.scale - HAND_TIP.x);
            node.top = Val::Px(p.y / ui.scale - HAND_TIP.y);
        }
        None => node.display = Display::None,
    }
}
