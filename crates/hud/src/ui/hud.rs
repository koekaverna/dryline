//! In-match instruments: readouts, build tray, selection plate, messages.

use bevy::prelude::*;
use bevy::ui::UiTransform;
use dryline_sim::{Activity, Entity as SimObject, GLEANER_CAPACITY, Kind, Radar, StructureKind, UnitKind, V2, stats, sun};
use dryline_view::{Selection, Sim};

use super::minimap::MapImage;
use super::{Blocker, Hoverable, Kit, absolute, button, column, panel, picture, row, shadow, text};
use crate::art::{Art, Gallery, Skin};
use crate::build::{self, Block, STRUCTURES};
use crate::camera::View;
use crate::control::{Hover, Mode, NOTICES, Notices, STRUCTURE_KEYS, SellAsked, UNIT_KEYS, UNITS, UiAction};
use crate::gamepad::{Radial, radial_items};
use crate::input::{Device, Pointer};
use crate::session::{MatchStarted, Screen};
use crate::strings::{self, S, tr};
use crate::theme::{self, AMBER, DANGER, DIM, ETCH, INK, TEAL, UiFont};
use crate::{HudSet, Lang};

/// Which live value a node shows.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
enum Bind {
    Credits,
    PowerText,
    PowerFill,
    PowerWarning,
    CardFrame(Kind),
    CardIcon(Kind),
    CardCost(Kind),
    CardCount(Kind),
    CardBar(Kind),
    CardShade(Kind),
    CardStatus(Kind),
    Tooltip,
    TooltipText(u8),
    DetailFrame,
    DetailPortrait,
    DetailTitle,
    DetailState,
    DetailHpRow,
    DetailHp,
    DetailHpText,
    DetailCargoRow,
    DetailCargo,
    DetailCargoText,
    DetailNote,
    Orders,
    AttackButton,
    SellButton,
    SellCaption,
    SellAsk,
    Advice,
    AdviceText,
    Banner,
    BannerText,
    Storm,
    StormArrow,
    StormText,
    StormWarn,
    Sun,
    SunText,
    SunWarn,
    KindleButton,
    Notice(usize),
    NoticeText(usize),
    Offline,
    OfflineText,
    Jammed,
    Radial,
    RadialSlot(usize),
    RadialText(u8),
}

#[derive(Component)]
struct HudRoot;

/// Credits as displayed, easing toward the real number.
#[derive(Resource, Default)]
pub struct Shown(pub f32);

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Shown>()
        .add_systems(Update, (rebuild, status, cards, details, side).chain().in_set(HudSet::Draw));
}

fn bound(bind: Bind, node: Node, parent: Entity, commands: &mut Commands) -> Entity {
    commands.spawn((bind, node, ChildOf(parent))).id()
}

fn label(commands: &mut Commands, parent: Entity, font: &UiFont, bind: Bind, size: f32, color: Color) -> Entity {
    commands.spawn((bind, Node::default(), text(font, size, color, ""), ChildOf(parent))).id()
}

/// A thin gauge whose fill is found again by its binding.
fn gauge(commands: &mut Commands, parent: Entity, fill: Bind, width: f32, color: Color) {
    let track = commands
        .spawn((
            Node { width: Val::Px(width), height: Val::Px(8.0), border: UiRect::all(Val::Px(1.0)), ..default() },
            BorderColor::all(ETCH),
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
            ChildOf(parent),
        ))
        .id();
    commands.spawn((fill, Node { width: Val::Percent(0.0), height: Val::Percent(100.0), ..default() }, BackgroundColor(color), ChildOf(track)));
}

fn hotkey(kind: Kind) -> &'static str {
    match kind {
        Kind::Structure(s) => STRUCTURES.iter().position(|&k| k == s).map_or("", |i| STRUCTURE_KEYS[i].1),
        Kind::Unit(u) => UNITS.iter().position(|&k| k == u).map_or("", |i| UNIT_KEYS[i].1),
    }
}

/// A build card. The art is drawn for this shape: a picture window over a name plate.
const CARD: Vec2 = Vec2::new(80.0, 84.0);
const PORTRAIT: Vec2 = Vec2::new(70.0, 51.0);
/// Where the picture window begins and ends.
const WINDOW: (f32, f32) = (6.0, 60.0);

/// A small note over the picture of a card.
fn tag(commands: &mut Commands, parent: Entity, kit: &Kit, node: Node, size: f32, color: Color, content: impl Into<String>) -> Entity {
    let node = Node { padding: UiRect::axes(Val::Px(3.0), Val::Px(0.0)), border_radius: BorderRadius::all(Val::Px(2.0)), ..node };
    commands
        .spawn((node, text(kit.font, size, color, content), shadow(), BackgroundColor(Color::srgba(0.01, 0.02, 0.03, 0.62)), ChildOf(parent)))
        .id()
}

/// One build card: portrait, name, cost, key, queue count and progress.
fn card(commands: &mut Commands, parent: Entity, kit: &Kit, kind: Kind, node: Node) -> Entity {
    let id = commands
        .spawn((
            Node {
                width: Val::Px(CARD.x),
                height: Val::Px(CARD.y),
                padding: UiRect::top(Val::Px(WINDOW.1 - PORTRAIT.y)),
                align_items: AlignItems::Center,
                ..Node { flex_direction: FlexDirection::Column, ..node }
            },
            UiAction::Card(kind),
            // For test runs, which look for the card by name.
            Name::new(format!("card {kind:?}")),
            Bind::CardFrame(kind),
            Skin::CARD,
            kit.art.picture(Art::Card),
            ChildOf(parent),
        ))
        .id();
    let portrait = picture(commands, id, kit, Art::Portrait(kind, kit.faction), PORTRAIT);
    commands.entity(portrait).insert(Bind::CardIcon(kind));
    let plate = Node { height: Val::Px(CARD.y - WINDOW.1 - 5.0), align_items: AlignItems::Center, ..default() };
    commands.spawn((plate, ChildOf(id), children![(text(kit.font, 11.0, INK, strings::name(kit.lang, kind)), shadow())]));

    // What is still to be built lies in the dark.
    let shade = Node { left: Val::Px(6.0), right: Val::Px(6.0), top: Val::Px(WINDOW.0), height: Val::Px(0.0), display: Display::None, ..absolute() };
    commands.spawn((Bind::CardShade(kind), shade, BackgroundColor(Color::srgba(0.01, 0.02, 0.035, 0.66)), ChildOf(id)));
    let track = Node { left: Val::Px(6.0), right: Val::Px(6.0), top: Val::Px(WINDOW.1 - 2.0), height: Val::Px(3.0), ..absolute() };
    let track = commands.spawn((track, ChildOf(id))).id();
    let bar = Node { width: Val::Percent(0.0), height: Val::Percent(100.0), ..default() };
    commands.spawn((Bind::CardBar(kind), bar, BackgroundColor(TEAL), ChildOf(track)));

    let at = Node { right: Val::Px(7.0), top: Val::Px(WINDOW.1 - 17.0), ..absolute() };
    let cost = tag(commands, id, kit, at, 11.0, AMBER, stats(kind).cost.to_string());
    commands.entity(cost).insert(Bind::CardCost(kind));
    if !kit.pad {
        let at = Node { left: Val::Px(7.0), top: Val::Px(7.0), ..absolute() };
        tag(commands, id, kit, at, 10.0, DIM, hotkey(kind));
    }
    let at = Node { right: Val::Px(7.0), top: Val::Px(7.0), display: Display::None, ..absolute() };
    let count = tag(commands, id, kit, at, 13.0, TEAL, "");
    commands.entity(count).insert(Bind::CardCount(kind));
    let at = Node { left: Val::Px(6.0), right: Val::Px(6.0), top: Val::Px(25.0), justify_content: JustifyContent::Center, display: Display::None, ..absolute() };
    commands.spawn((
        Bind::CardStatus(kind),
        at,
        text(kit.font, 12.0, INK, ""),
        TextLayout::justify(Justify::Center),
        BackgroundColor(Color::srgba(0.02, 0.04, 0.04, 0.88)),
        ChildOf(id),
    ));
    id
}

fn rebuild(
    mut commands: Commands,
    lang: Res<Lang>,
    pointer: Res<Pointer>,
    sim: Res<Sim>,
    screen: Res<State<Screen>>,
    font: Res<UiFont>,
    art: Res<Gallery>,
    map: Res<MapImage>,
    mut started: MessageReader<MatchStarted>,
    mut roots: Query<(Entity, &mut Node), With<HudRoot>>,
    mut shown: ResMut<Shown>,
    mut built: Local<Option<(Lang, bool, dryline_sim::Faction)>>,
) {
    let pad = pointer.device == Device::Pad;
    let faction = sim.world.players.iter().find(|p| p.id == sim.local).map_or(dryline_sim::Faction::Meridian, |p| p.faction);
    let visible = if screen.get().is_outside() { Display::None } else { Display::Flex };
    let fresh = started.read().last().is_some();
    if fresh {
        shown.0 = sim.world.players.iter().find(|p| p.id == sim.local).map_or(0.0, |p| p.credits as f32);
    }
    if *built == Some((*lang, pad, faction)) && !fresh {
        for (_, mut node) in &mut roots {
            if node.display != visible {
                node.display = visible;
            }
        }
        return;
    }
    *built = Some((*lang, pad, faction));
    for (root, _) in &roots {
        commands.entity(root).despawn();
    }
    let kit = Kit { font: &font, art: &art, lang: *lang, pad, faction };
    let full = Node { width: Val::Percent(100.0), height: Val::Percent(100.0), display: visible, ..absolute() };
    let root = commands.spawn((HudRoot, full)).id();
    top_bar(&mut commands, root, &kit);
    storm_plate(&mut commands, root, &kit);
    sun_plate(&mut commands, root, &kit);
    banner_and_notices(&mut commands, root, &kit);
    map_plate(&mut commands, root, &kit, &map);
    detail_plate(&mut commands, root, &kit);
    tray(&mut commands, root, &kit, sim.world.rules.small_sun);
    radial_menu(&mut commands, root, &kit);
}

fn top_bar(commands: &mut Commands, root: Entity, kit: &Kit) {
    let at = Node { left: Val::Px(10.0), top: Val::Px(10.0), padding: UiRect::axes(Val::Px(14.0), Val::Px(9.0)), ..absolute() };
    let bar = panel(commands, root, kit, Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(11.0), align_items: AlignItems::Center, ..at });
    picture(commands, bar, kit, Art::Emblem(kit.faction), Vec2::splat(40.0));
    picture(commands, bar, kit, Art::Glass, Vec2::splat(34.0));
    let glass = commands.spawn((Node { min_width: Val::Px(92.0), ..column(0.0) }, ChildOf(bar))).id();
    commands.spawn((text(kit.font, 10.0, DIM, tr(kit.lang, S::Credits)), ChildOf(glass)));
    label(commands, glass, kit.font, Bind::Credits, 25.0, AMBER);
    picture(commands, bar, kit, Art::Power, Vec2::splat(34.0));
    let power = commands.spawn((column(3.0), ChildOf(bar))).id();
    let head = commands.spawn((row(8.0), ChildOf(power))).id();
    commands.spawn((text(kit.font, 10.0, DIM, tr(kit.lang, S::Power)), ChildOf(head)));
    label(commands, head, kit.font, Bind::PowerText, 14.0, INK);
    gauge(commands, power, Bind::PowerFill, 150.0, TEAL);
    let at = Node { left: Val::Px(14.0), top: Val::Px(76.0), padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)), border: UiRect::left(Val::Px(3.0)), ..absolute() };
    commands.spawn((
        Bind::PowerWarning,
        at,
        text(kit.font, 13.0, DANGER, tr(kit.lang, S::LowPower)),
        BackgroundColor(theme::GLASS),
        BorderColor::all(DANGER),
        ChildOf(root),
    ));
    let corner = commands.spawn((Node { right: Val::Px(10.0), top: Val::Px(10.0), ..Node { position_type: PositionType::Absolute, ..row(6.0) } }, ChildOf(root))).id();
    button(commands, corner, kit, UiAction::Language, Node::default(), None, 13.0, tr(kit.lang, S::Language));
    button(commands, corner, kit, UiAction::Pause, Node::default(), None, 13.0, "II");
}

fn storm_plate(commands: &mut Commands, root: Entity, kit: &Kit) {
    let at = Node { right: Val::Px(10.0), top: Val::Px(50.0), width: Val::Px(318.0), padding: UiRect::axes(Val::Px(13.0), Val::Px(10.0)), ..absolute() };
    let plate = panel(commands, root, kit, Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(10.0), align_items: AlignItems::Center, ..at });
    commands.entity(plate).insert(Bind::Storm);
    picture(commands, plate, kit, Art::Storm, Vec2::splat(44.0));
    let lines = commands.spawn((Node { flex_shrink: 1.0, flex_grow: 1.0, ..column(1.0) }, ChildOf(plate))).id();
    commands.spawn((text(kit.font, 13.0, theme::STORM, tr(kit.lang, S::StormName)), ChildOf(lines)));
    label(commands, lines, kit.font, Bind::StormText, 12.5, INK);
    label(commands, lines, kit.font, Bind::StormWarn, 12.0, DANGER);
    commands.spawn((text(kit.font, 11.5, DIM, tr(kit.lang, S::StormBlind)), ChildOf(lines)));
    let arrow = picture(commands, plate, kit, Art::Arrow, Vec2::splat(32.0));
    commands.entity(arrow).insert((Bind::StormArrow, UiTransform::default()));
}

fn sun_plate(commands: &mut Commands, root: Entity, kit: &Kit) {
    let strip = Node { left: Val::Px(0.0), right: Val::Px(0.0), top: Val::Px(10.0), justify_content: JustifyContent::Center, ..absolute() };
    let strip = bound(Bind::Sun, strip, root, commands);
    let plate = panel(commands, strip, kit, Node { padding: UiRect::axes(Val::Px(18.0), Val::Px(9.0)), ..row(12.0) });
    picture(commands, plate, kit, Art::Sun, Vec2::splat(46.0));
    let lines = commands.spawn((column(1.0), ChildOf(plate))).id();
    commands.spawn((text(kit.font, 13.0, AMBER, tr(kit.lang, S::SunName)), ChildOf(lines)));
    label(commands, lines, kit.font, Bind::SunText, 19.0, INK);
    label(commands, lines, kit.font, Bind::SunWarn, 12.5, DANGER);
}

fn banner_and_notices(commands: &mut Commands, root: Entity, kit: &Kit) {
    let strip = Node { left: Val::Px(0.0), right: Val::Px(0.0), top: Val::Px(100.0), justify_content: JustifyContent::Center, ..absolute() };
    let strip = bound(Bind::Banner, strip, root, commands);
    let plate = panel(commands, strip, kit, Node { padding: UiRect::axes(Val::Px(18.0), Val::Px(9.0)), ..default() });
    label(commands, plate, kit.font, Bind::BannerText, 15.0, INK);

    let list = Node { left: Val::Px(10.0), bottom: Val::Px(236.0), position_type: PositionType::Absolute, ..column(4.0) };
    let list = commands.spawn((list, ChildOf(root))).id();
    for i in (0..NOTICES).rev() {
        let item = commands
            .spawn((
                Bind::Notice(i),
                UiAction::Notice(i),
                Node { padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)), border: UiRect::left(Val::Px(3.0)), max_width: Val::Px(300.0), ..default() },
                Hoverable(theme::GLASS),
                BackgroundColor(theme::GLASS),
                BorderColor::all(TEAL),
                ChildOf(list),
            ))
            .id();
        label(commands, item, kit.font, Bind::NoticeText(i), 13.0, INK);
    }
}

fn map_plate(commands: &mut Commands, root: Entity, kit: &Kit, map: &MapImage) {
    let at = Node { left: Val::Px(10.0), bottom: Val::Px(10.0), padding: UiRect::all(Val::Px(10.0)), ..absolute() };
    let plate = panel(commands, root, kit, at);
    let face = commands
        .spawn((
            UiAction::Minimap,
            Node { width: Val::Px(196.0), height: Val::Px(196.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() },
            ImageNode::new(map.0.clone()),
            ChildOf(plate),
        ))
        .id();
    let off = Node { padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)), align_items: AlignItems::Center, ..column(3.0) };
    let off = commands.spawn((Bind::Offline, off, BackgroundColor(theme::GLASS), ChildOf(face))).id();
    picture(commands, off, kit, Art::Map, Vec2::splat(44.0));
    commands.spawn((text(kit.font, 13.0, AMBER, tr(kit.lang, S::MapOffline)), ChildOf(off)));
    label(commands, off, kit.font, Bind::OfflineText, 12.0, DIM);

    // The set works, the weather does not: a strip that leaves the static in view.
    let strip = Node { left: Val::Px(0.0), right: Val::Px(0.0), bottom: Val::Px(0.0), padding: UiRect::axes(Val::Px(5.0), Val::Px(5.0)), justify_content: JustifyContent::Center, align_items: AlignItems::Center, column_gap: Val::Px(6.0), ..absolute() };
    let strip = commands.spawn((Bind::Jammed, strip, BackgroundColor(theme::GLASS), ChildOf(face))).id();
    picture(commands, strip, kit, Art::Storm, Vec2::splat(22.0));
    commands.spawn((text(kit.font, 12.0, theme::STORM, tr(kit.lang, S::MapJammed)), ChildOf(strip)));
}

fn detail_plate(commands: &mut Commands, root: Entity, kit: &Kit) {
    let at = Node { left: Val::Px(238.0), bottom: Val::Px(10.0), width: Val::Px(410.0), min_height: Val::Px(118.0), padding: UiRect::axes(Val::Px(15.0), Val::Px(13.0)), ..absolute() };
    let plate = panel(commands, root, kit, Node { flex_direction: FlexDirection::Row, column_gap: Val::Px(12.0), ..at });

    let frame = Node { width: Val::Px(112.0), height: Val::Px(88.0), flex_shrink: 0.0, justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() };
    let frame = commands.spawn((Bind::DetailFrame, frame, kit.art.picture(Art::Button), ChildOf(plate))).id();
    let portrait = picture(commands, frame, kit, Art::Emblem(kit.faction), Vec2::new(100.0, 73.0));
    commands.entity(portrait).insert(Bind::DetailPortrait);
    let plate = commands.spawn((Node { flex_grow: 1.0, flex_shrink: 1.0, ..column(6.0) }, ChildOf(plate))).id();

    let advice = bound(Bind::Advice, column(5.0), plate, commands);
    commands.spawn((text(kit.font, 11.0, DIM, tr(kit.lang, S::NextStep)), ChildOf(advice)));
    label(commands, advice, kit.font, Bind::AdviceText, 15.0, INK);
    commands.spawn((text(kit.font, 12.0, TEAL, tr(kit.lang, S::Goal)), ChildOf(advice)));

    label(commands, plate, kit.font, Bind::DetailTitle, 18.0, INK);
    label(commands, plate, kit.font, Bind::DetailState, 12.5, DIM);
    for (holder, fill, value, caption, color) in [
        (Bind::DetailHpRow, Bind::DetailHp, Bind::DetailHpText, S::Health, TEAL),
        (Bind::DetailCargoRow, Bind::DetailCargo, Bind::DetailCargoText, S::Cargo, AMBER),
    ] {
        let line = bound(holder, row(8.0), plate, commands);
        let name = Node { width: Val::Px(66.0), ..default() };
        commands.spawn((name, text(kit.font, 12.0, DIM, tr(kit.lang, caption)), ChildOf(line)));
        gauge(commands, line, fill, 100.0, color);
        label(commands, line, kit.font, value, 12.5, INK);
    }
    label(commands, plate, kit.font, Bind::DetailNote, 12.0, TEAL);

    let orders = bound(Bind::Orders, row(8.0), plate, commands);
    let (attack, stop) = if kit.pad { (S::AttackMovePad, S::StopPad) } else { (S::AttackMove, S::Stop) };
    let attack = button(commands, orders, kit, UiAction::AttackMove, Node::default(), Some(Art::Attack), 13.0, tr(kit.lang, attack));
    commands.entity(attack).insert(Bind::AttackButton);
    button(commands, orders, kit, UiAction::Stop, Node::default(), Some(Art::Stop), 13.0, tr(kit.lang, stop));

    let own_width = || Node { align_self: AlignSelf::FlexStart, ..default() };
    let caption = if kit.pad { tr(kit.lang, S::Kindle).into() } else { format!("{} [{}]", tr(kit.lang, S::Kindle), hotkey(Kind::Structure(StructureKind::Crucible))) };
    let kindle = button(commands, plate, kit, UiAction::Kindle, own_width(), Some(Art::Sun), 14.0, caption);
    commands.entity(kindle).insert((Bind::KindleButton, Skin::BUTTON.chosen(true)));

    let sell = button(commands, plate, kit, UiAction::Sell, own_width(), Some(Art::Sell), 13.0, "");
    commands.entity(sell).insert(Bind::SellButton);
    commands.spawn((Bind::SellCaption, Node::default(), text(kit.font, 13.0, AMBER, ""), shadow(), ChildOf(sell)));
    let ask = bound(Bind::SellAsk, row(8.0), plate, commands);
    commands.spawn((text(kit.font, 14.0, DANGER, tr(kit.lang, S::SellAsk)), ChildOf(ask)));
    let wide = || Node { min_width: Val::Px(56.0), ..default() };
    button(commands, ask, kit, UiAction::SellConfirm, wide(), None, 14.0, tr(kit.lang, S::Yes));
    button(commands, ask, kit, UiAction::SellCancel, wide(), None, 14.0, tr(kit.lang, S::No));
}

fn tray(commands: &mut Commands, root: Entity, kit: &Kit, small_sun: bool) {
    let at = Node { right: Val::Px(10.0), bottom: Val::Px(10.0), padding: UiRect::axes(Val::Px(13.0), Val::Px(10.0)), ..absolute() };
    let plate = panel(commands, root, kit, Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), ..at });
    let allowed = |k: &StructureKind| small_sun || *k != StructureKind::Crucible;
    let structures: Vec<_> = STRUCTURES.into_iter().filter(allowed).map(Kind::Structure).collect();
    let units: Vec<_> = UNITS.map(Kind::Unit).into();
    for (title, kinds) in [(S::Structures, structures), (S::Machines, units)] {
        commands.spawn((text(kit.font, 11.0, DIM, tr(kit.lang, title)), ChildOf(plate)));
        let line = commands.spawn((row(3.0), ChildOf(plate))).id();
        for kind in kinds {
            card(commands, line, kit, kind, Node::default());
        }
        if title == S::Machines {
            // Whose workshop this is.
            let (name, trait_) = strings::faction(kit.lang, kit.faction);
            let sign = Node { flex_grow: 1.0, justify_content: JustifyContent::Center, ..row(8.0) };
            let sign = commands.spawn((sign, ChildOf(line))).id();
            picture(commands, sign, kit, Art::Emblem(kit.faction), Vec2::splat(54.0));
            let words = commands.spawn((column(1.0), ChildOf(sign))).id();
            commands.spawn((text(kit.font, 14.0, theme::accent(kit.faction), name), ChildOf(words)));
            commands.spawn((text(kit.font, 11.0, DIM, trait_), ChildOf(words)));
        }
    }
    let at = Node { right: Val::Px(10.0), bottom: Val::Px(250.0), width: Val::Px(330.0), padding: UiRect::axes(Val::Px(16.0), Val::Px(14.0)), ..absolute() };
    let tip = panel(commands, root, kit, Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), ..at });
    commands.entity(tip).insert(Bind::Tooltip);
    for (i, (size, color)) in [(17.0, INK), (13.0, AMBER), (13.0, DANGER), (12.5, DIM), (11.5, TEAL)].into_iter().enumerate() {
        label(commands, tip, kit.font, Bind::TooltipText(i as u8), size, color);
    }
}

fn radial_menu(commands: &mut Commands, root: Entity, kit: &Kit) {
    const RADIUS: f32 = 182.0;
    // Centred above the build tray.
    let area = Node { left: Val::Px(0.0), right: Val::Px(0.0), top: Val::Px(0.0), bottom: Val::Px(180.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..absolute() };
    let holder = commands.spawn((Bind::Radial, area, GlobalZIndex(20), ChildOf(root))).id();
    let hub = commands.spawn((Node { width: Val::Px(0.0), height: Val::Px(0.0), ..default() }, ChildOf(holder))).id();
    const SHADE: f32 = 2.0 * RADIUS + 110.0;
    let shade = Node { left: Val::Px(-SHADE * 0.5), top: Val::Px(-SHADE * 0.5), width: Val::Px(SHADE), height: Val::Px(SHADE), border_radius: BorderRadius::MAX, ..absolute() };
    commands.spawn((shade, BackgroundColor(Color::srgba(0.01, 0.02, 0.025, 0.55)), ChildOf(hub)));
    let count = radial_items().count();
    for (i, kind) in radial_items().enumerate() {
        let a = i as f32 / count as f32 * std::f32::consts::TAU;
        let at = Node { left: Val::Px(a.sin() * RADIUS - CARD.x * 0.5), top: Val::Px(-a.cos() * RADIUS - CARD.y * 0.5), ..absolute() };
        let slot = card(commands, hub, kit, kind, at);
        commands.entity(slot).insert((Bind::RadialSlot(i), Blocker));
    }
    let centre = Node { left: Val::Px(-125.0), top: Val::Px(-70.0), width: Val::Px(250.0), padding: UiRect::all(Val::Px(14.0)), align_items: AlignItems::Center, ..Node { position_type: PositionType::Absolute, ..column(4.0) } };
    let centre = panel(commands, hub, kit, centre);
    for (i, (size, color)) in [(19.0, INK), (13.0, AMBER), (12.5, DANGER), (11.5, DIM)].into_iter().enumerate() {
        let id = label(commands, centre, kit.font, Bind::RadialText(i as u8), size, color);
        commands.entity(id).insert(TextLayout::justify(Justify::Center));
    }
    let hint = text(kit.font, 11.0, TEAL, tr(kit.lang, S::PadBuild));
    commands.spawn((hint, TextLayout::justify(Justify::Center), ChildOf(centre)));
}

type Parts<'a> = (
    &'a Bind,
    &'a mut Node,
    Option<&'a mut Text>,
    Option<&'a mut TextColor>,
    Option<&'a mut BackgroundColor>,
    Option<&'a mut ImageNode>,
    Option<&'a mut BorderColor>,
    Option<&'a mut UiTransform>,
    Option<&'a mut Skin>,
);

fn show(node: &mut Mut<Node>, on: bool) {
    let wanted = if on { Display::Flex } else { Display::None };
    if node.display != wanted {
        node.display = wanted;
    }
}

fn write(text: Option<Mut<Text>>, content: &str) {
    if let Some(mut text) = text
        && text.0 != content
    {
        text.0 = content.into();
    }
}

fn width(node: &mut Mut<Node>, fraction: f32) {
    let wanted = Val::Percent(fraction.clamp(0.0, 1.0) * 100.0);
    if node.width != wanted {
        node.width = wanted;
    }
}

fn tint<C: Component<Mutability = bevy::ecs::component::Mutable> + PartialEq>(current: Option<Mut<C>>, wanted: C) {
    if let Some(mut c) = current {
        c.set_if_neq(wanted);
    }
}

fn status(
    time: Res<Time<Real>>,
    sim: Res<Sim>,
    mut shown: ResMut<Shown>,
    mut parts: Query<Parts>,
) {
    let Some(p) = sim.world.players.iter().find(|p| p.id == sim.local) else { return };
    let target = p.credits as f32;
    shown.0 += (target - shown.0) * (1.0 - (-9.0 * time.delta_secs()).exp());
    if (target - shown.0).abs() < 1.0 {
        shown.0 = target;
    }
    let low = p.power_used > p.power_made;
    let blink = (time.elapsed_secs() * 2.5).fract() < 0.65;
    for (bind, mut node, text, color, background, ..) in &mut parts {
        match bind {
            Bind::Credits => write(text, &grouped(shown.0.round() as u32)),
            Bind::PowerText => {
                write(text, &format!("{} / {}", p.power_used, p.power_made));
                tint(color, TextColor(if low { DANGER } else { INK }));
            }
            Bind::PowerFill => {
                width(&mut node, p.power_used as f32 / p.power_made.max(1) as f32);
                let c = if !low { TEAL } else if blink { DANGER } else { AMBER };
                tint(background, BackgroundColor(c));
            }
            Bind::PowerWarning => show(&mut node, low),
            _ => {}
        }
    }
}

/// Digits in groups of three.
pub fn grouped(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

fn reason(lang: Lang, block: &Block) -> String {
    match block {
        Block::Missing(list) => {
            let names: Vec<_> = list.iter().map(|&s| strings::name(lang, Kind::Structure(s))).collect();
            format!("{}: {}", tr(lang, S::Requires), names.join(", "))
        }
        Block::Busy(kind) => format!("{}: {}", tr(lang, S::LineBusy), strings::name(lang, *kind)),
        Block::QueueFull => tr(lang, S::QueueFull).into(),
        Block::Credits(short) => format!("{}: {short}", tr(lang, S::NotEnough)),
        Block::Disabled => tr(lang, S::Disabled).into(),
        Block::Owned => tr(lang, S::OnlyOne).into(),
    }
}

/// The cost, time and power line of a card.
fn price(lang: Lang, kind: Kind) -> String {
    let s = stats(kind);
    let mut line = format!("{} · {} {}", s.cost, s.build_ticks / dryline_sim::TICK_HZ, tr(lang, S::Seconds));
    if s.power != 0 {
        line += &format!(" · {} {:+}", tr(lang, S::PowerShort), s.power);
    }
    line
}

fn cards(
    time: Res<Time<Real>>,
    sim: Res<Sim>,
    lang: Res<Lang>,
    hover: Res<Hover>,
    pointer: Res<Pointer>,
    radial: Res<Radial>,
    mut parts: Query<Parts>,
) {
    let lang = *lang;
    let pad = pointer.device == Device::Pad;
    let pulse = (time.elapsed_secs() * 1.6).fract() < 0.6;
    let card = |k: Kind| build::card(&sim.world, sim.local, k);
    let locked = |b: &Option<Block>| matches!(b, Some(Block::Missing(_) | Block::Busy(_) | Block::QueueFull | Block::Disabled));
    let tooltip = match hover.action {
        Some(UiAction::Card(kind)) if !radial.open => Some((kind, card(kind))),
        _ => None,
    };
    let chosen = radial_items().nth(radial.sector).map(|kind| (kind, card(kind)));
    for (&bind, mut node, text, color, background, image, _, _, skin) in &mut parts {
        match bind {
            Bind::CardIcon(kind) => {
                let c = card(kind);
                let tone = if c.count > 0 || c.block.is_none() {
                    Color::WHITE
                } else if locked(&c.block) {
                    Color::srgba(0.30, 0.34, 0.40, 0.75)
                } else {
                    Color::srgb(0.62, 0.62, 0.64)
                };
                if let Some(mut image) = image
                    && image.color != tone
                {
                    image.color = tone;
                }
            }
            Bind::CardCost(kind) => {
                let c = card(kind);
                let tone = match c.block {
                    Some(Block::Credits(_)) => DANGER,
                    Some(_) if c.count == 0 => DIM,
                    _ => AMBER,
                };
                tint(color, TextColor(tone));
            }
            Bind::CardCount(kind) => {
                let c = card(kind);
                let n = if matches!(kind, Kind::Unit(_)) && c.count > 0 { format!("×{}", c.count) } else { String::new() };
                show(&mut node, !n.is_empty());
                write(text, &n);
            }
            Bind::CardShade(kind) => {
                let c = card(kind);
                let left = c.progress.filter(|_| !c.ready && !c.armed).map_or(0.0, |p| 1.0 - p.clamp(0.0, 1.0));
                show(&mut node, left > 0.0);
                let wanted = Val::Px((WINDOW.1 - WINDOW.0) * left);
                if node.height != wanted {
                    node.height = wanted;
                }
            }
            Bind::CardBar(kind) => {
                let c = card(kind);
                width(&mut node, c.progress.unwrap_or(0.0));
                tint(background, BackgroundColor(if c.stalled { DANGER } else if c.crucible.is_some() { AMBER } else { TEAL }));
            }
            Bind::CardStatus(kind) => {
                let c = card(kind);
                let done = c.ready || c.armed;
                show(&mut node, done || c.stalled);
                write(text, tr(lang, if done { S::Ready } else { S::OnHold }));
                tint(color, TextColor(if c.armed { AMBER } else if c.ready { TEAL } else { DANGER }));
            }
            Bind::CardFrame(kind) => {
                let c = card(kind);
                tint(skin, Skin::CARD.chosen((c.ready || c.armed) && pulse));
            }
            Bind::RadialSlot(i) => tint(skin, Skin::CARD.chosen(i == radial.sector)),
            Bind::Radial => show(&mut node, radial.open),
            Bind::RadialText(line) => {
                if let Some((kind, c)) = &chosen {
                    let content = match line {
                        0 => strings::name(lang, *kind).into(),
                        1 => match c.crucible {
                            Some(id) => charge_line(&sim, lang, id),
                            None => price(lang, *kind),
                        },
                        2 => c.block.as_ref().map_or(String::new(), |b| reason(lang, b)),
                        _ => strings::about(lang, *kind).into(),
                    };
                    write(text, &content);
                    show(&mut node, !content.is_empty());
                }
            }
            Bind::Tooltip => show(&mut node, tooltip.is_some()),
            Bind::TooltipText(line) => {
                let Some((kind, c)) = &tooltip else { continue };
                let structure = matches!(kind, Kind::Structure(_));
                let content = match line {
                    0 => strings::name(lang, *kind).into(),
                    1 => match c.crucible {
                        Some(id) => charge_line(&sim, lang, id),
                        None => price(lang, *kind),
                    },
                    2 => c.block.as_ref().map_or(String::new(), |b| reason(lang, b)),
                    3 => strings::about(lang, *kind).into(),
                    _ if pad => tr(lang, S::PadBuild).into(),
                    _ if c.ready => tr(lang, S::ClickPlace).into(),
                    _ if c.armed => tr(lang, S::ClickKindle).into(),
                    _ if c.crucible.is_some() => String::new(),
                    _ => tr(lang, if structure { S::ClickBuild } else { S::ClickUnit }).into(),
                };
                write(text, &content);
                show(&mut node, !content.is_empty());
            }
            _ => {}
        }
    }
}

/// How a finished Crucible of the player's is doing.
fn charge_line(sim: &Sim, lang: Lang, id: dryline_sim::EntityId) -> String {
    let charge = sim.world.charge(id).unwrap_or(0.0);
    let starved = sim.world.players.iter().any(|p| p.id == sim.local && p.power_used > p.power_made);
    if starved {
        tr(lang, S::ChargeHeld).into()
    } else if charge >= 1.0 {
        tr(lang, S::Charged).into()
    } else {
        format!("{} · {} {}", tr(lang, S::Charging), tr(lang, S::ChargeLeft).to_lowercase(), clock((1.0 - charge) * sun::CHARGE))
    }
}

/// Minutes and seconds, rounded up so that zero means now.
pub fn clock(seconds: f32) -> String {
    let s = seconds.ceil().max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

/// This many waiting Gleaners mean that another Kiln pays off.
const CROWDED: usize = 2;

fn activity(lang: Lang, e: &SimObject, unpowered: bool) -> &'static str {
    let needs_power = matches!(e.kind, Kind::Structure(StructureKind::Spire | StructureKind::Lance));
    tr(
        lang,
        match (e.activity, e.kind) {
            (Activity::Constructing(_), _) => S::Constructing,
            _ if unpowered && needs_power => S::Unpowered,
            (Activity::Moving, _) => S::Moving,
            (Activity::Attacking(_), _) => S::Attacking,
            (Activity::Harvesting, _) => S::Harvesting,
            (Activity::Unloading, _) => S::Unloading,
            (Activity::Idle, Kind::Unit(_)) => S::Idle,
            (Activity::Idle, Kind::Structure(_)) => S::Working,
        },
    )
}

/// Gleaners waiting behind the one at the dock.
pub fn waiting(world: &dryline_sim::World, station: dryline_sim::EntityId) -> usize {
    world.dock_queue(station).len().saturating_sub(1)
}

fn waits_to_unload(world: &dryline_sim::World, gleaner: dryline_sim::EntityId) -> bool {
    world
        .entities
        .iter()
        .filter(|e| matches!(e.kind, Kind::Structure(StructureKind::Kiln | StructureKind::Anchor)))
        .any(|e| world.dock_queue(e.id).iter().skip(1).any(|&id| id == gleaner))
}

/// The most useful thing a newcomer could do now.
pub fn advice(sim: &Sim, lang: Lang, pad: bool) -> String {
    use StructureKind::*;
    let world = &sim.world;
    let Some(p) = world.players.iter().find(|p| p.id == sim.local) else { return String::new() };
    let key = |kind: Kind| if pad { "Y".to_string() } else { hotkey(kind).to_string() };
    let name = |s| strings::name(lang, Kind::Structure(s));
    if p.structure_job.is_some_and(|j| j.ready) {
        return lang.pick("Постройка готова: нажмите на её карточку и поставьте на скале у базы.", "A structure is ready: press its card and place it on bedrock near your base.").into();
    }
    let build = |s: StructureKind, why: &str| {
        let kind = Kind::Structure(s);
        if p.structure_job.is_some_and(|j| j.kind == kind) {
            format!("{} {}…", lang.pick("Строится:", "Building:"), name(s))
        } else {
            // The only name whose accusative differs.
            let what = if (lang, s) == (Lang::Ru, Foundry) { "Литейню" } else { name(s) };
            format!("{} {what} [{}]: {why}", lang.pick("Постройте", "Build"), key(kind))
        }
    };
    let has = |s| build::has_built(world, sim.local, s);
    if !has(Vane) || p.power_used > p.power_made {
        return build(Vane, lang.pick("базе нужна энергия.", "your base needs power."));
    }
    if !has(Kiln) {
        return build(Kiln, lang.pick("она принимает стекло и даёт Сборщика.", "it takes in glass and brings a Gleaner."));
    }
    if !has(Foundry) {
        return build(Foundry, lang.pick("в ней строят боевые машины.", "it builds your fighting machines."));
    }
    let crucible = build::card(world, sim.local, Kind::Structure(Crucible));
    if crucible.armed {
        let what = lang.pick("Ракета готова: выберите цель", "The missile is ready: choose its target");
        return format!("{what} [{}].", key(Kind::Structure(Crucible)));
    }
    let crowded = |e: &&SimObject| e.owner == sim.local && e.kind == Kind::Structure(Kiln) && waiting(world, e.id) >= CROWDED;
    if world.entities.iter().any(|e| crowded(&e)) {
        return build(Kiln, lang.pick("Сборщики теряют время в очереди.", "your Gleaners lose time queueing."));
    }
    let army = crate::pick::army(sim).len();
    if army < 6 {
        let tank = Kind::Unit(UnitKind::Mastiff);
        return format!(
            "{} {} [{}] {} ({army}/6).",
            lang.pick("Соберите отряд: стройте машину", "Raise a squad: build the"),
            strings::name(lang, tank),
            key(tank),
            lang.pick("и другие", "and others"),
        );
    }
    if !has(Spire) {
        return build(Spire, lang.pick("он включит карту.", "it turns on the map."));
    }
    let saved = p.credits >= stats(Kind::Structure(Crucible)).cost || p.structure_job.is_some_and(|j| j.kind == Kind::Structure(Crucible));
    if world.rules.small_sun && crucible.crucible.is_none() && crucible.block != Some(Block::Owned) && saved {
        return build(Crucible, lang.pick("он запустит по врагу ракету «Малое солнце».", "it launches a Small Sun missile at the enemy."));
    }
    if pad {
        lang.pick("Атакуйте: крестовина вверх выбирает армию, RB шлёт её с боем. База врага на юго-востоке.", "Attack: D-pad up takes the army, RB sends it in. The enemy base lies south-east.").into()
    } else {
        lang.pick("Атакуйте: Tab выбирает армию, A и щелчок шлют её с боем. База врага на юго-востоке.", "Attack: Tab takes the army, A and a click send it in. The enemy base lies south-east.").into()
    }
}

fn details(
    sim: Res<Sim>,
    lang: Res<Lang>,
    pointer: Res<Pointer>,
    selection: Res<Selection>,
    asked: Res<SellAsked>,
    art: Res<Gallery>,
    mut parts: Query<Parts>,
) {
    let lang = *lang;
    let pad = pointer.device == Device::Pad;
    let chosen: Vec<&SimObject> = selection.0.iter().filter_map(|&id| sim.world.entity(id)).collect();
    let single = (chosen.len() == 1).then(|| chosen[0]);
    let own = chosen.iter().all(|e| e.owner == sim.local) && !chosen.is_empty();
    let unpowered = sim.world.players.iter().any(|p| p.id == sim.local && p.power_used > p.power_made);
    let hp: f32 = chosen.iter().map(|e| e.hp.max(0.0)).sum();
    let max: f32 = chosen.iter().map(|e| stats(e.kind).hp).sum();
    let structure = single.filter(|e| own && matches!(e.kind, Kind::Structure(_)));
    let gleaner = single.filter(|e| own && e.kind == Kind::Unit(UnitKind::Gleaner));
    // The kind there is most of.
    let pictured = chosen.iter().copied().max_by_key(|e| chosen.iter().filter(|o| o.kind == e.kind).count());
    let units = own && chosen.iter().any(|e| matches!(e.kind, Kind::Unit(_)));

    for (bind, mut node, text, _, background, image, ..) in &mut parts {
        match bind {
            Bind::Advice => show(&mut node, chosen.is_empty()),
            Bind::AdviceText => write(text, &advice(&sim, lang, pad)),
            Bind::DetailFrame => show(&mut node, !chosen.is_empty()),
            Bind::DetailPortrait => {
                let Some((e, mut image)) = pictured.zip(image) else { continue };
                let faction = sim.world.players.iter().find(|p| p.id == e.owner).map_or(dryline_sim::Faction::Meridian, |p| p.faction);
                let wanted = art.get(Art::Portrait(e.kind, faction));
                if image.image != wanted {
                    image.image = wanted;
                }
            }
            Bind::DetailTitle => {
                show(&mut node, !chosen.is_empty());
                let title = match single {
                    Some(e) if e.owner != sim.local => format!("{} ({})", strings::name(lang, e.kind), tr(lang, S::Enemy)),
                    Some(e) => strings::name(lang, e.kind).into(),
                    None => format!("{}: {}", tr(lang, S::Selected), chosen.len()),
                };
                write(text, &title);
            }
            Bind::DetailState => {
                show(&mut node, !chosen.is_empty());
                let line = match single {
                    Some(e) if gleaner.is_some() && e.activity == Activity::Idle && waits_to_unload(&sim.world, e.id) => {
                        tr(lang, S::Waiting).to_string()
                    }
                    Some(e) if structure.is_some() && sim.world.charge(e.id).is_some() => charge_line(&sim, lang, e.id),
                    Some(e) => activity(lang, e, unpowered && e.owner == sim.local).to_string(),
                    None => composition(lang, &chosen),
                };
                write(text, &line);
            }
            Bind::DetailHpRow => show(&mut node, !chosen.is_empty()),
            Bind::DetailHp => {
                width(&mut node, hp / max.max(1.0));
                let k = hp / max.max(1.0);
                tint(background, BackgroundColor(if k > 0.6 { TEAL } else if k > 0.3 { AMBER } else { DANGER }));
            }
            Bind::DetailHpText => write(text, &format!("{} / {}", hp.ceil() as u32, max as u32)),
            Bind::DetailCargoRow => show(&mut node, gleaner.is_some()),
            Bind::DetailCargo => width(&mut node, gleaner.map_or(0.0, |e| e.cargo as f32 / GLEANER_CAPACITY as f32)),
            Bind::DetailCargoText => {
                write(text, &gleaner.map_or(String::new(), |e| format!("{} / {GLEANER_CAPACITY}", e.cargo)))
            }
            Bind::DetailNote => {
                let note = structure.map_or(String::new(), |e| match e.kind {
                    Kind::Structure(StructureKind::Foundry) => tr(lang, S::RallyHint).into(),
                    Kind::Structure(StructureKind::Kiln | StructureKind::Anchor) => match waiting(&sim.world, e.id) {
                        0 => tr(lang, S::DockFree).into(),
                        n if n < CROWDED => format!("{}: {n}", tr(lang, S::DockQueue)),
                        n => format!("{}: {n} · {}", tr(lang, S::DockQueue), tr(lang, S::DockBusy)),
                    },
                    _ => String::new(),
                });
                show(&mut node, !note.is_empty());
                write(text, &note);
            }
            Bind::Orders => show(&mut node, units),
            Bind::KindleButton => show(&mut node, structure.is_some_and(|e| sim.world.can_kindle(sim.local, e.id))),
            Bind::AttackButton => show(&mut node, chosen.iter().any(|e| stats(e.kind).weapon.is_some())),
            Bind::SellButton => show(&mut node, structure.is_some() && asked.0.is_none()),
            Bind::SellCaption => {
                let caption = structure.map_or(String::new(), |e| {
                    let s = stats(e.kind);
                    let back = (s.cost as f32 * dryline_sim::stats::SELL_REFUND * (e.hp / s.hp)) as u32;
                    format!("{}  +{back}", tr(lang, S::Sell))
                });
                write(text, &caption);
            }
            Bind::SellAsk => show(&mut node, structure.is_some() && asked.0.is_some()),
            _ => {}
        }
    }
}

fn composition(lang: Lang, chosen: &[&SimObject]) -> String {
    let kinds = radial_items().filter_map(|kind| {
        let n = chosen.iter().filter(|e| e.kind == kind).count();
        (n > 0).then(|| format!("{} ×{n}", strings::name(lang, kind)))
    });
    kinds.collect::<Vec<_>>().join(" · ")
}

/// Whether a storm moving in a straight line will pass over a point.
pub fn storm_threatens(centre: V2, velocity: V2, radius: f32, point: V2) -> bool {
    let to = point - centre;
    let speed2 = velocity.x * velocity.x + velocity.y * velocity.y;
    let t = if speed2 > 0.0 { ((to.x * velocity.x + to.y * velocity.y) / speed2).max(0.0) } else { 0.0 };
    (centre + velocity * t).distance(point) < radius
}

fn side(
    sim: Res<Sim>,
    view: Res<View>,
    lang: Res<Lang>,
    pointer: Res<Pointer>,
    mode: Res<Mode>,
    notices: Res<Notices>,
    mut parts: Query<Parts>,
) {
    let lang = *lang;
    let pad = pointer.device == Device::Pad;
    let base = sim
        .world
        .entities
        .iter()
        .find(|e| e.owner == sim.local && e.kind == Kind::Structure(StructureKind::Anchor))
        .map(|e| e.pos);
    // Direction and distance are from what the player is looking at.
    let focus = view.on_plane(view.size * 0.5, 0.9).unwrap_or_default();
    let storm = sim.world.storm;
    let toward = storm.map(|s| view.screen_direction(s.center - focus)).unwrap_or_default();
    let threat = storm.zip(base).is_some_and(|(s, b)| storm_threatens(s.center, s.velocity, s.radius + 3.0, b));
    let radar = sim.world.radar(sim.local);
    let banner = match *mode {
        Mode::Normal => None,
        Mode::AttackMove => Some(tr(lang, S::AttackHint)),
        Mode::Place(StructureKind::Anchor) => Some(tr(lang, if pad { S::PlaceAnchorPad } else { S::PlaceAnchor })),
        Mode::Place(_) => Some(tr(lang, if pad { S::PlaceHintPad } else { S::PlaceHint })),
        Mode::Kindle(_) => Some(tr(lang, if pad { S::KindleHintPad } else { S::KindleHint })),
    };
    // The enemy's comes first, then whichever lands sooner.
    let falling = sim.world.suns.iter().max_by(|a, b| (a.owner != sim.local, a.fall).partial_cmp(&(b.owner != sim.local, b.fall)).unwrap_or(std::cmp::Ordering::Equal));
    for (&bind, mut node, text, _, _, _, border, transform, _) in &mut parts {
        match bind {
            Bind::Banner => show(&mut node, banner.is_some()),
            Bind::BannerText => write(text, banner.unwrap_or_default()),
            Bind::Storm => show(&mut node, storm.is_some()),
            Bind::StormArrow => {
                if let Some(mut transform) = transform {
                    transform.rotation = Rot2::radians(toward.y.atan2(toward.x));
                }
            }
            Bind::StormText => {
                if let Some(s) = storm {
                    let far = (s.center.distance(focus) - s.radius).max(0.0).round() as u32;
                    let place = if far == 0 { lang.pick("прямо здесь", "right here").to_string() } else {
                        format!("{} · {far} {}", strings::bearing(lang, toward), lang.pick("кл.", "tiles"))
                    };
                    write(text, &place);
                }
            }
            Bind::StormWarn => write(text, tr(lang, if threat { S::StormThreat } else { S::StormAdvice })),
            Bind::Sun => show(&mut node, falling.is_some()),
            Bind::SunText => {
                if let Some(s) = falling {
                    let left = ((1.0 - s.fall) * sun::FALL).ceil().max(0.0) as u32;
                    let far = s.at.distance(focus).round() as u32;
                    let place = if (far as f32) < sun::RADIUS { lang.pick("прямо здесь", "right here") } else { strings::bearing(lang, view.screen_direction(s.at - focus)) };
                    write(text, &format!("{} {left} {} · {place}", tr(lang, S::SunLands), tr(lang, S::Seconds)));
                }
            }
            Bind::SunWarn => {
                if let Some(s) = falling {
                    write(text, tr(lang, if s.owner == sim.local { S::SunOurs } else { S::SunTheirs }));
                }
            }
            Bind::Notice(i) => {
                show(&mut node, notices.0.get(i).is_some());
                if let Some(n) = notices.0.get(i) {
                    tint(border, BorderColor::all(if n.alarm { DANGER } else { TEAL }));
                }
            }
            Bind::NoticeText(i) => write(text, &notices.0.get(i).map_or(String::new(), |n| n.text.text(lang))),
            Bind::Offline => show(&mut node, matches!(radar, Radar::NoSpire | Radar::NoPower)),
            Bind::Jammed => show(&mut node, radar == Radar::Jammed),
            Bind::OfflineText => {
                write(text, tr(lang, if radar == Radar::NoPower { S::NeedPower } else { S::NeedSpire }))
            }
            _ => {}
        }
    }
}
