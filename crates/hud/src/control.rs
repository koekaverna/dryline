//! Selection, orders, hotkeys and placement: input in, [`Command`]s out.

use bevy::prelude::*;
use dryline_sim::{Command, EntityId, Event, Kind, PlaceError, StructureKind, Tile, UnitKind, V2};
use dryline_view::{Orders, Selection, Sim, SimEvent};

use crate::build::{self, STRUCTURES};
use crate::camera::{Rig, View};
use crate::input::{Keys, OrderKeysActive, Pointer};
use crate::orders::{self, OrderKind};
use crate::pick;
use crate::session::{MatchStarted, Screen, Setup, StartMatch};
use crate::strings::{self, S};
use crate::{HudSet, Lang};

pub const UNITS: [UnitKind; 4] = [UnitKind::Gleaner, UnitKind::Jackal, UnitKind::Mastiff, UnitKind::Heron];
pub const STRUCTURE_KEYS: [(KeyCode, &str); 7] = [
    (KeyCode::KeyZ, "Z"),
    (KeyCode::KeyX, "X"),
    (KeyCode::KeyC, "C"),
    (KeyCode::KeyV, "V"),
    (KeyCode::KeyB, "B"),
    (KeyCode::KeyN, "N"),
    (KeyCode::KeyM, "M"),
];
pub const UNIT_KEYS: [(KeyCode, &str); 4] =
    [(KeyCode::KeyR, "R"), (KeyCode::KeyT, "T"), (KeyCode::KeyF, "F"), (KeyCode::KeyG, "G")];
const DIGITS: [KeyCode; 9] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];
/// Pointer travel in logical pixels that turns a click into a box.
const DRAG: f32 = 6.0;
const DOUBLE_CLICK: f32 = 0.35;
const NOTICE_LIFE: f32 = 9.0;
pub const NOTICES: usize = 4;

#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Normal,
    AttackMove,
    Place(StructureKind),
    /// Choosing where this Crucible's Small Sun falls.
    Kindle(EntityId),
}

/// Something clickable in the interface.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub enum UiAction {
    Card(Kind),
    AttackMove,
    Stop,
    Sell,
    SellConfirm,
    SellCancel,
    Notice(usize),
    Minimap,
    Start,
    Faction(dryline_sim::Faction),
    Opponent,
    Difficulty(dryline_sim::Difficulty),
    SuperWeapon,
    Kindle,
    Seed(i64),
    RandomSeed,
    Language,
    Pause,
    Resume,
    Restart,
    Menu,
    /// The way to another player.
    Lobby,
    HostTable,
    Copy,
    Paste,
    /// Another round with the same player.
    Again,
}

#[derive(Message, Debug, Clone, Copy)]
pub struct Clicked {
    pub action: UiAction,
    /// Secondary button.
    pub secondary: bool,
}

/// What the pointer is over this frame.
#[derive(Resource, Debug, Default)]
pub struct Hover {
    pub over_ui: bool,
    pub action: Option<UiAction>,
    pub entity: Option<EntityId>,
    pub ground: Option<V2>,
    /// What the context button would do.
    pub order: Option<OrderKind>,
    /// Placement ghost: top-left tile and whether it is legal.
    pub ghost: Option<(StructureKind, Tile, Result<(), PlaceError>)>,
}

/// Selection box being dragged, in logical pixels.
#[derive(Resource, Debug, Default)]
pub struct Selecting {
    from: Option<Vec2>,
    pub rect: Option<Rect>,
    last_click: Option<(f32, Vec2)>,
}

#[derive(Resource, Debug, Default)]
pub struct Groups {
    slots: [Vec<EntityId>; 9],
    last: Option<(usize, f32)>,
}

pub struct Marker {
    pub at: V2,
    pub kind: OrderKind,
    pub age: f32,
}

#[derive(Resource, Default)]
pub struct Markers(pub Vec<Marker>);

#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub text: NoticeText,
    pub at: Option<V2>,
    pub age: f32,
    pub alarm: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NoticeText {
    Fixed(S),
    Named(S, Kind),
    Refused(PlaceError),
}

impl NoticeText {
    pub fn text(self, lang: Lang) -> String {
        match self {
            Self::Fixed(s) => strings::tr(lang, s).into(),
            Self::Named(s, kind) => format!("{}: {}", strings::tr(lang, s), strings::name(lang, kind)),
            Self::Refused(e) => strings::place_error(lang, e).into(),
        }
    }
}

#[derive(Resource, Default)]
pub struct Notices(pub Vec<Notice>);

impl Notices {
    pub fn push(&mut self, text: NoticeText, at: Option<V2>, alarm: bool) {
        self.0.retain(|n| n.text != text);
        self.0.insert(0, Notice { text, at, age: 0.0, alarm });
        self.0.truncate(NOTICES);
    }
}

/// Structure awaiting a yes or no before it is sold.
#[derive(Resource, Default)]
pub struct SellAsked(pub Option<EntityId>);

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Mode>()
        .init_resource::<Hover>()
        .init_resource::<Selecting>()
        .init_resource::<Groups>()
        .init_resource::<Markers>()
        .init_resource::<Notices>()
        .init_resource::<SellAsked>()
        .add_message::<Clicked>()
        .add_systems(
            Update,
            (reset, prune, events, menu_actions, language_key, pause_keys, hover, actions, hotkeys, pointer_input, age)
                .chain()
                .in_set(HudSet::Control),
        );
}

fn reset(
    mut started: MessageReader<MatchStarted>,
    mut mode: ResMut<Mode>,
    mut selecting: ResMut<Selecting>,
    mut groups: ResMut<Groups>,
    mut markers: ResMut<Markers>,
    mut notices: ResMut<Notices>,
    mut asked: ResMut<SellAsked>,
) {
    if started.read().last().is_some() {
        (*mode, *selecting, *groups) = (Mode::Normal, Selecting::default(), Groups::default());
        markers.0.clear();
        notices.0.clear();
        asked.0 = None;
    }
}

/// Drops the dead from the selection and keeps A and S routing current.
fn prune(
    sim: Res<Sim>,
    mut selection: ResMut<Selection>,
    mut asked: ResMut<SellAsked>,
    mut keys: ResMut<OrderKeysActive>,
) {
    if selection.0.iter().any(|&id| sim.world.entity(id).is_none()) {
        selection.0.retain(|&id| sim.world.entity(id).is_some());
    }
    if asked.0.is_some_and(|id| selection.0.first() != Some(&id)) {
        asked.0 = None;
    }
    keys.0 = own_units(&sim, &selection.0).next().is_some();
}

fn own_units<'a>(sim: &'a Sim, ids: &'a [EntityId]) -> impl Iterator<Item = EntityId> + 'a {
    ids.iter()
        .filter_map(|&id| sim.world.entity(id))
        .filter(|e| e.owner == sim.local && matches!(e.kind, Kind::Unit(_)))
        .map(|e| e.id)
}

fn events(sim: Res<Sim>, mut incoming: MessageReader<SimEvent>, mut notices: ResMut<Notices>) {
    use NoticeText::{Fixed, Named};
    let me = sim.local;
    for &SimEvent(event) in incoming.read() {
        match event {
            Event::UnitReady { id, owner, kind } if owner == me => {
                let at = sim.world.entity(id).map(|e| e.pos);
                notices.push(Named(S::EventUnit, Kind::Unit(kind)), at, false);
            }
            Event::StructureReady { owner, .. } if owner == me => notices.push(Fixed(S::EventStructure), None, false),
            Event::UnderAttack { owner, at } if owner == me => notices.push(Fixed(S::EventAttack), Some(at), true),
            Event::LowPower { owner } if owner == me => notices.push(Fixed(S::EventLowPower), None, true),
            Event::StormRising => {
                notices.push(Fixed(S::EventStormRising), sim.world.storm.map(|s| s.center), true)
            }
            Event::StormFading => notices.push(Fixed(S::EventStormFading), None, false),
            Event::Destroyed { owner, kind, at, .. } if owner == me => {
                notices.push(Named(S::EventLost, kind), Some(at), true)
            }
            Event::SunCharged { owner, id } => {
                let ours = owner == me;
                let at = sim.world.entity(id).filter(|_| ours).map(|e| e.pos);
                notices.push(Fixed(if ours { S::EventSunCharged } else { S::EventEnemyCharged }), at, !ours);
            }
            Event::SunKindled { owner, at, .. } => {
                let ours = owner == me;
                notices.push(Fixed(if ours { S::EventSunOurs } else { S::EventSunTheirs }), Some(at), !ours);
            }
            Event::StructurePlaced { owner, kind: StructureKind::Crucible, .. } if owner != me => {
                notices.push(Fixed(S::EventEnemyCrucible), None, true)
            }
            Event::Defeated { player } if player != me => notices.push(Fixed(S::EventEnemyDown), None, false),
            _ => {}
        }
    }
}

pub(crate) fn random_seed(time: &Time<Real>) -> u64 {
    (time.elapsed().as_nanos() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) % 1_000_000
}

/// Buttons of the start, pause and result screens.
fn menu_actions(
    mut clicks: MessageReader<Clicked>,
    keys: Res<ButtonInput<KeyCode>>,
    screen: Res<State<Screen>>,
    mut next: ResMut<NextState<Screen>>,
    mut setup: ResMut<Setup>,
    mut start: MessageWriter<StartMatch>,
    mut lang: ResMut<Lang>,
    time: Res<Time<Real>>,
) {
    use dryline_sim::Faction::*;
    for click in clicks.read().filter(|c| !c.secondary) {
        match click.action {
            UiAction::Start | UiAction::Restart => {
                start.write(StartMatch(*setup));
            }
            UiAction::Faction(f) => {
                if f == setup.ai {
                    setup.ai = setup.human;
                }
                setup.human = f;
            }
            UiAction::Opponent => {
                let others: Vec<_> = [Meridian, Cinder, Windward].into_iter().filter(|&f| f != setup.human).collect();
                setup.ai = if setup.ai == others[0] { others[1] } else { others[0] };
            }
            UiAction::Difficulty(level) => setup.difficulty = level,
            UiAction::SuperWeapon => setup.small_sun = !setup.small_sun,
            UiAction::Seed(by) => setup.seed = (setup.seed as i64 + by).rem_euclid(1_000_000) as u64,
            UiAction::RandomSeed => setup.seed = random_seed(&time),
            UiAction::Language => *lang = lang.other(),
            UiAction::Pause => next.set(Screen::Paused),
            UiAction::Resume => next.set(Screen::Playing),
            UiAction::Menu => next.set(Screen::Menu),
            _ => {}
        }
    }
    if *screen.get() == Screen::Menu && keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) {
        start.write(StartMatch(*setup));
    }
}

fn language_key(keys: Res<ButtonInput<KeyCode>>, mut lang: ResMut<Lang>) {
    if keys.just_pressed(KeyCode::KeyL) {
        *lang = lang.other();
    }
}

/// Esc backs out one step at a time, ending in the pause menu.
fn pause_keys(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    screen: Res<State<Screen>>,
    mut next: ResMut<NextState<Screen>>,
    mut mode: ResMut<Mode>,
    mut selection: ResMut<Selection>,
    mut asked: ResMut<SellAsked>,
) {
    let start = pads.iter().any(|p| p.just_pressed(GamepadButton::Start));
    let escape = keys.just_pressed(KeyCode::Escape);
    let pause = keys.just_pressed(KeyCode::KeyP) || start;
    // In a browser Esc frees the mouse, and only a click or another key takes it back.
    let back = escape && !cfg!(target_arch = "wasm32");
    match screen.get() {
        Screen::Paused if back || pause => next.set(Screen::Playing),
        Screen::Lobby if escape => next.set(Screen::Menu),
        Screen::Playing if pause => next.set(Screen::Paused),
        Screen::Playing if escape => {
            if *mode != Mode::Normal {
                *mode = Mode::Normal;
            } else if asked.0.is_some() {
                asked.0 = None;
            } else if !selection.0.is_empty() {
                selection.0.clear();
            } else {
                next.set(Screen::Paused);
            }
        }
        _ => {}
    }
}

fn hover(
    sim: Res<Sim>,
    view: Res<View>,
    pointer: Res<Pointer>,
    selection: Res<Selection>,
    mode: Res<Mode>,
    screen: Res<State<Screen>>,
    mut hover: ResMut<Hover>,
) {
    let cursor = pointer.pos.filter(|_| *screen.get() == Screen::Playing && !hover.over_ui);
    let placing = matches!(*mode, Mode::Place(_) | Mode::Kindle(_));
    hover.entity = cursor.filter(|_| !placing).and_then(|c| pick::pick(&sim, &view, c));
    hover.ground = cursor.and_then(|c| view.ground(c, &sim.world.map));
    hover.ghost = None;
    hover.order = None;
    match (*mode, hover.ground) {
        (Mode::Place(kind), Some(at)) => {
            let tile = build::footprint_at(kind, at);
            hover.ghost = Some((kind, tile, sim.world.can_place(sim.local, kind, tile)));
        }
        (Mode::Place(_), None) | (Mode::Kindle(_), _) => {}
        (mode, Some(at)) => {
            hover.order = orders::context(&sim.world, sim.local, &selection.0, hover.entity, at, mode == Mode::AttackMove)
                .map(|(kind, _)| kind);
        }
        _ => {}
    }
}

/// Pressing a build card, its hotkey or its radial sector.
pub fn use_card(sim: &Sim, kind: Kind, secondary: bool, count: usize, mode: &mut Mode, orders: &mut Orders) {
    let card = build::card(&sim.world, sim.local, kind);
    let structure = match kind {
        Kind::Structure(s) => Some(s),
        Kind::Unit(_) => None,
    };
    if let Some(id) = card.crucible {
        *mode = if card.armed && !secondary { Mode::Kindle(id) } else { Mode::Normal };
    } else if secondary {
        if card.count > 0 {
            orders.0.push(Command::CancelBuild(kind));
            if *mode != Mode::AttackMove {
                *mode = Mode::Normal;
            }
        }
    } else if let Some(structure) = structure.filter(|_| card.ready) {
        *mode = Mode::Place(structure);
    } else if card.block.is_none() && !(structure.is_some() && card.count > 0) {
        let times = if structure.is_some() { 1 } else { count };
        orders.0.extend((0..times).map(|_| Command::Build(kind)));
    }
}

fn actions(
    mut clicks: MessageReader<Clicked>,
    sim: Res<Sim>,
    keys: Res<Keys>,
    screen: Res<State<Screen>>,
    mut mode: ResMut<Mode>,
    mut orders: ResMut<Orders>,
    selection: Res<Selection>,
    mut asked: ResMut<SellAsked>,
    notices: Res<Notices>,
    mut rig: ResMut<Rig>,
) {
    for click in clicks.read() {
        if *screen.get() != Screen::Playing {
            continue;
        }
        match click.action {
            UiAction::Card(kind) => {
                let count = if keys.shift { 5 } else { 1 };
                use_card(&sim, kind, click.secondary, count, &mut mode, &mut orders);
            }
            UiAction::AttackMove => *mode = Mode::AttackMove,
            UiAction::Stop => orders.0.push(Command::Stop { units: own_units(&sim, &selection.0).collect() }),
            UiAction::Kindle => {
                let crucible = Kind::Structure(StructureKind::Crucible);
                use_card(&sim, crucible, false, 1, &mut mode, &mut orders);
            }
            UiAction::Sell => asked.0 = selection.0.first().copied(),
            UiAction::SellCancel => asked.0 = None,
            UiAction::SellConfirm => {
                if let Some(id) = asked.0.take() {
                    orders.0.push(Command::Sell(id));
                }
            }
            UiAction::Notice(i) => {
                if let Some(at) = notices.0.get(i).and_then(|n| n.at) {
                    rig.focus = Vec2::new(at.x, at.y);
                }
            }
            _ => {}
        }
    }
}

fn hotkeys(
    input: Res<ButtonInput<KeyCode>>,
    keys: Res<Keys>,
    time: Res<Time<Real>>,
    screen: Res<State<Screen>>,
    sim: Res<Sim>,
    mut mode: ResMut<Mode>,
    mut orders: ResMut<Orders>,
    mut selection: ResMut<Selection>,
    mut groups: ResMut<Groups>,
    mut rig: ResMut<Rig>,
    mut asked: ResMut<SellAsked>,
    notices: Res<Notices>,
) {
    if *screen.get() != Screen::Playing {
        return;
    }
    let pressed = |k| input.just_pressed(k);
    let cards = STRUCTURE_KEYS
        .iter()
        .zip(STRUCTURES)
        .map(|((k, _), s)| (*k, Kind::Structure(s)))
        .chain(UNIT_KEYS.iter().zip(UNITS).map(|((k, _), u)| (*k, Kind::Unit(u))));
    for (key, kind) in cards {
        if pressed(key) && !keys.ctrl {
            use_card(&sim, kind, keys.shift, 1, &mut mode, &mut orders);
        }
    }
    let units: Vec<_> = own_units(&sim, &selection.0).collect();
    if !units.is_empty() {
        if pressed(KeyCode::KeyA) {
            *mode = Mode::AttackMove;
        }
        if pressed(KeyCode::KeyS) {
            orders.0.push(Command::Stop { units });
        }
    }
    if pressed(KeyCode::Tab) {
        selection.0 = pick::army(&sim);
    }
    if pressed(KeyCode::KeyH) {
        crate::camera::home(&sim, &mut rig);
    }
    if pressed(KeyCode::Space)
        && let Some(at) = notices.0.iter().find_map(|n| n.at)
    {
        rig.focus = Vec2::new(at.x, at.y);
    }
    if pressed(KeyCode::Delete) {
        asked.0 = selection
            .0
            .first()
            .copied()
            .filter(|&id| sim.world.entity(id).is_some_and(|e| e.owner == sim.local && matches!(e.kind, Kind::Structure(_))));
    }
    let Some(slot) = DIGITS.iter().position(|&d| pressed(d)) else { return };
    // Browsers keep Ctrl+digit for their tabs, so Alt assigns too.
    if keys.ctrl || keys.alt {
        groups.slots[slot] = selection.0.clone();
        return;
    }
    let members: Vec<_> = groups.slots[slot].iter().copied().filter(|&id| sim.world.entity(id).is_some()).collect();
    if members.is_empty() {
        return;
    }
    let now = time.elapsed_secs();
    if groups.last.is_some_and(|(s, t)| s == slot && now - t < DOUBLE_CLICK)
        && let Some(e) = sim.world.entity(members[0])
    {
        rig.focus = Vec2::new(e.pos.x, e.pos.y);
    }
    groups.last = Some((slot, now));
    selection.0 = pick::merge(&selection.0, members, keys.shift);
}

/// Sends the orders a click at `at` means, and leaves a marker there.
pub fn send_order(
    sim: &Sim,
    selection: &[EntityId],
    target: Option<EntityId>,
    at: V2,
    attack_move: bool,
    orders: &mut Orders,
    markers: &mut Markers,
) {
    if let Some((kind, commands)) = orders::context(&sim.world, sim.local, selection, target, at, attack_move) {
        orders.0.extend(commands);
        markers.0.push(Marker { at, kind, age: 0.0 });
    }
}

fn pointer_input(
    pointer: Res<Pointer>,
    keys: Res<Keys>,
    time: Res<Time<Real>>,
    screen: Res<State<Screen>>,
    sim: Res<Sim>,
    view: Res<View>,
    hover: Res<Hover>,
    mut mode: ResMut<Mode>,
    mut selecting: ResMut<Selecting>,
    mut selection: ResMut<Selection>,
    mut orders: ResMut<Orders>,
    mut markers: ResMut<Markers>,
    mut notices: ResMut<Notices>,
) {
    if *screen.get() != Screen::Playing {
        *selecting = Selecting::default();
        return;
    }
    let Some(cursor) = pointer.pos else { return };

    if pointer.secondary.pressed && !hover.over_ui {
        if *mode != Mode::Normal {
            *mode = Mode::Normal;
        } else if let Some(at) = hover.ground {
            send_order(&sim, &selection.0, hover.entity, at, false, &mut orders, &mut markers);
        }
    }

    if pointer.primary.pressed && !hover.over_ui {
        match *mode {
            Mode::Place(kind) => {
                if let Some((_, tile, check)) = hover.ghost {
                    match check {
                        Ok(()) => {
                            orders.0.push(Command::Place { kind, at: tile });
                            *mode = Mode::Normal;
                        }
                        Err(e) => notices.push(NoticeText::Refused(e), None, true),
                    }
                }
            }
            Mode::AttackMove => {
                if let Some(at) = hover.ground {
                    send_order(&sim, &selection.0, hover.entity, at, true, &mut orders, &mut markers);
                    // Shift keeps the mode for several targets in a row.
                    if !keys.shift {
                        *mode = Mode::Normal;
                    }
                }
            }
            Mode::Kindle(crucible) => {
                if let Some(at) = hover.ground {
                    orders.0.push(Command::Kindle { crucible, at });
                    *mode = Mode::Normal;
                }
            }
            Mode::Normal => selecting.from = Some(cursor),
        }
    }

    let Some(from) = selecting.from else { return };
    let dragged = from.distance(cursor) > DRAG;
    selecting.rect = dragged.then(|| Rect::from_corners(from, cursor));
    if pointer.primary.down {
        return;
    }
    if let Some(rect) = selecting.rect.take() {
        let found = pick::in_rect(&sim, &view, rect);
        if !found.is_empty() || !keys.shift {
            selection.0 = pick::merge(&selection.0, found, keys.shift);
        }
    } else {
        let now = time.elapsed_secs();
        let double = selecting.last_click.is_some_and(|(t, p)| now - t < DOUBLE_CLICK && p.distance(cursor) < DRAG);
        let target = pick::pick(&sim, &view, cursor);
        let own_kind = target.and_then(|id| sim.world.entity(id)).filter(|e| e.owner == sim.local).map(|e| e.kind);
        match (target, own_kind) {
            (_, Some(kind)) if double => {
                let all = pick::same_kind_on_screen(&sim, &view, kind);
                selection.0 = pick::merge(&selection.0, all, keys.shift);
            }
            (Some(id), _) => selection.0 = pick::merge(&selection.0, vec![id], keys.shift),
            (None, _) if !keys.shift => selection.0.clear(),
            _ => {}
        }
        selecting.last_click = (!double).then_some((now, cursor));
    }
    selecting.from = None;
}

/// Markers and messages fade in real time.
fn age(time: Res<Time<Real>>, mut markers: ResMut<Markers>, mut notices: ResMut<Notices>, mut mode: ResMut<Mode>, sim: Res<Sim>) {
    let dt = time.delta_secs();
    markers.0.iter_mut().for_each(|m| m.age += dt);
    markers.0.retain(|m| m.age < 0.8);
    if !notices.0.is_empty() {
        notices.0.iter_mut().for_each(|n| n.age += dt);
        notices.0.retain(|n| n.age < NOTICE_LIFE);
    }
    // Power may fail or the Crucible fall while its owner takes aim.
    if let Mode::Kindle(id) = *mode
        && !sim.world.can_kindle(sim.local, id)
    {
        *mode = Mode::Normal;
    }
    // The job may vanish under us: cancelled or placed.
    if let Mode::Place(kind) = *mode
        && !build::card(&sim.world, sim.local, Kind::Structure(kind)).ready
    {
        *mode = Mode::Normal;
    }
}
