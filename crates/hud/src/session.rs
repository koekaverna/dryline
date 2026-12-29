//! Screen states and match lifecycle.

use bevy::prelude::*;
use dryline_sim::sun::COOLING;
use dryline_sim::{TICK_SECONDS, World};
use dryline_view::online::Table;
use dryline_view::{Hold, Orders, Selection, Sim, SimEvent};
pub use dryline_view::{MatchStarted, Setup};

#[derive(States, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Screen {
    #[default]
    Menu,
    /// Meeting another player, or parting with one.
    Lobby,
    Playing,
    Paused,
    Victory,
    Defeat,
}

impl Screen {
    /// Before or after a match, with no interface of one on screen.
    pub(crate) fn is_outside(self) -> bool {
        matches!(self, Screen::Menu | Screen::Lobby)
    }
}

/// Request a fresh match.
#[derive(Message, Debug, Clone, Copy)]
pub struct StartMatch(pub Setup);

/// Seconds the last explosion of a match is watched before the result covers it:
/// an ordinary one, and the cloud of a Small Sun.
const LAST_BLAST: f32 = 2.5;
const LAST_CLOUD: f32 = 9.0;
/// A missile this far down is waited for.
const NEARLY_DOWN: f32 = 0.6;

/// How the match ended, set the moment it is decided.
#[derive(Resource, Default)]
pub(crate) struct Ending(pub Option<Over>);

#[derive(Clone, Copy, Debug)]
pub(crate) struct Over {
    won: bool,
    pub tick: u64,
}

pub(crate) fn plugin(app: &mut App) {
    app.init_state::<Screen>()
        .init_resource::<Ending>()
        .init_resource::<Hold>()
        .add_message::<StartMatch>()
        .add_systems(OnEnter(Screen::Playing), resume)
        .add_systems(OnExit(Screen::Playing), pause)
        .add_systems(OnEnter(Screen::Menu), backdrop)
        .add_systems(OnEnter(Screen::Lobby), backdrop)
        .add_systems(OnEnter(Screen::Paused), play_on)
        .add_systems(Update, (start_match.in_set(crate::HudSet::Control), watch_end.run_if(on_field)));
}

fn pause(mut time: ResMut<Time<Virtual>>) {
    time.pause();
}

/// Another player does not wait for our menu.
fn play_on(setup: Res<Setup>, mut time: ResMut<Time<Virtual>>) {
    if setup.seat.is_some() {
        time.unpause();
    }
}

fn on_field(screen: Res<State<Screen>>) -> bool {
    matches!(screen.get(), Screen::Playing | Screen::Paused)
}

fn resume(mut time: ResMut<Time<Virtual>>, mut hold: ResMut<Hold>) {
    hold.0 = false;
    time.unpause();
}

/// Behind the menu the wind blows over a base that nobody has touched yet.
/// A match that was left stays frozen instead, with its shells in the air.
fn backdrop(mut sim: ResMut<Sim>, mut time: ResMut<Time<Virtual>>, mut hold: ResMut<Hold>) {
    hold.0 = true;
    if untouched(&sim) {
        let local = sim.local;
        sim.world.lift_fog(local);
        time.unpause();
    } else {
        time.pause();
    }
}

/// The world made at startup, which nobody plays in: every match brings its own.
pub(crate) fn untouched(sim: &Sim) -> bool {
    sim.world.tick == 0
}

fn start_match(
    mut requests: MessageReader<StartMatch>,
    mut sim: ResMut<Sim>,
    mut orders: ResMut<Orders>,
    mut selection: ResMut<Selection>,
    mut events: ResMut<Messages<SimEvent>>,
    mut started: MessageWriter<MatchStarted>,
    mut next: ResMut<NextState<Screen>>,
    mut setup: ResMut<Setup>,
    mut ending: ResMut<Ending>,
) {
    let Some(&StartMatch(wanted)) = requests.read().last() else { return };
    *setup = wanted;
    sim.world = wanted.world();
    sim.local = wanted.local();
    orders.0.clear();
    selection.0.clear();
    events.clear();
    ending.0 = None;
    started.write(MatchStarted(wanted));
    next.set(Screen::Playing);
}

fn watch_end(
    sim: Res<Sim>,
    table: Option<NonSend<Table>>,
    mut ending: ResMut<Ending>,
    mut next: ResMut<NextState<Screen>>,
) {
    let world = &sim.world;
    let lost = world.players.iter().any(|p| p.id == sim.local && p.defeated);
    let won = world.players.iter().filter(|p| p.id != sim.local).all(|p| p.defeated);
    if !lost && !won {
        return;
    }
    // The first verdict stands, whatever still burns down afterwards.
    let over = *ending.0.get_or_insert(Over { won: !lost, tick: world.tick });
    // Without the other player the world stands still, and there is nothing left to see.
    let parted = table.is_some_and(|t| t.0.as_ref().is_some_and(|o| o.parting().is_some()));
    if parted || !still_playing_out(world, over.tick) {
        next.set(if over.won { Screen::Victory } else { Screen::Defeat });
    }
}

/// The result stops time, so what decided the match has to be seen first.
pub(crate) fn still_playing_out(world: &World, decided: u64) -> bool {
    let waited = world.tick.saturating_sub(decided) as f32 * TICK_SECONDS;
    waited < LAST_BLAST
        || world.suns.iter().any(|s| s.fall > NEARLY_DOWN)
        || world.craters.iter().any(|c| (1.0 - c.heat) * COOLING < LAST_CLOUD)
}
