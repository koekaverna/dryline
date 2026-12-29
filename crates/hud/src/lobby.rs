//! Meeting another player: a code goes out, a code comes back, and the match begins.

use bevy::clipboard::{Clipboard, ClipboardRead};
use bevy::prelude::*;
use dryline_net::{CodeError, State as Tie};
use dryline_view::online::{Online, Parting, Table};
use dryline_view::{Hold, Sim};

use crate::HudSet;
use crate::control::{Clicked, UiAction};
use crate::session::{Ending, Screen, Setup, StartMatch};
use crate::strings::{Lang, S, tr};
use crate::theme::{self, UiFont};
use crate::ui::{Blocker, shadow, text};

/// Seconds without word from the other player before the screen says so.
const PATIENCE: f64 = 0.8;

/// What the lobby shows.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Lobby {
    pub face: Face,
    /// Why the last code was refused.
    pub mistake: Option<Mistake>,
    pub copied: bool,
    /// Another round over the same connection: asked for by us, by them.
    pub again: (bool, bool),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Face {
    #[default]
    Choose,
    Preparing,
    /// The host's code, waiting for the reply.
    Invitation(String),
    /// The guest's code, waiting for the host to use it.
    Reply(String),
    Connecting,
    /// Connected, but the other player's game is asleep: a browser tab out of sight.
    Asleep,
    Over(Parting),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mistake {
    Code(CodeError),
    /// The clipboard holds no text, or the browser keeps it to itself.
    Clipboard,
}

/// Text on its way out of the clipboard; browsers take their time.
#[derive(Resource, Default)]
struct Pasting(Option<ClipboardRead>);

#[derive(Component)]
struct WaitPlate;

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Lobby>()
        .init_resource::<Pasting>()
        .add_systems(OnEnter(Screen::Menu), leave)
        .add_systems(Update, (act, paste, follow).chain().in_set(HudSet::Control))
        .add_systems(Update, wait_plate.in_set(HudSet::Draw));
}

/// Back in the menu there is no other player any more.
fn leave(mut table: NonSendMut<Table>, mut lobby: ResMut<Lobby>, mut setup: ResMut<Setup>) {
    table.0 = None;
    *lobby = Lobby::default();
    setup.seat = None;
}

fn act(
    mut clicks: MessageReader<Clicked>,
    keys: Res<ButtonInput<KeyCode>>,
    screen: Res<State<Screen>>,
    mut clipboard: ResMut<Clipboard>,
    mut pasting: ResMut<Pasting>,
    mut lobby: ResMut<Lobby>,
    mut table: NonSendMut<Table>,
    mut setup: ResMut<Setup>,
    time: Res<Time<Real>>,
    mut next: ResMut<NextState<Screen>>,
) {
    let mut wants_paste = *screen.get() == Screen::Lobby
        && keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::SuperLeft, KeyCode::SuperRight])
        && keys.just_pressed(KeyCode::KeyV);
    for click in clicks.read().filter(|c| !c.secondary) {
        match click.action {
            UiAction::Lobby => {
                table.0 = None;
                setup.seat = None;
                *lobby = Lobby::default();
                next.set(Screen::Lobby);
            }
            UiAction::HostTable => {
                *lobby = Lobby::default();
                table.0 = Some(Online::host(*setup));
            }
            UiAction::Paste => wants_paste = true,
            UiAction::Copy => {
                if let Face::Invitation(code) | Face::Reply(code) = &lobby.face {
                    let copied = has_clipboard() && clipboard.set_text(code.clone()).is_ok();
                    lobby.copied = copied;
                    lobby.mistake = (!copied).then_some(Mistake::Clipboard);
                }
            }
            UiAction::Again => {
                if let Some(online) = &mut table.0 {
                    let seed = crate::control::random_seed(&time);
                    online.ready(Setup { seed, ..*setup });
                }
            }
            _ => {}
        }
    }
    if wants_paste {
        if has_clipboard() {
            pasting.0 = Some(clipboard.fetch_text());
        } else {
            lobby.mistake = Some(Mistake::Clipboard);
        }
    }
}

/// Browsers have no clipboard at all for pages from an unprotected address.
#[cfg(target_arch = "wasm32")]
fn has_clipboard() -> bool {
    web_sys::window().is_some_and(|w| w.is_secure_context())
}

#[cfg(not(target_arch = "wasm32"))]
fn has_clipboard() -> bool {
    true
}

/// An invitation makes us a guest, a reply completes our own invitation.
fn paste(mut pasting: ResMut<Pasting>, mut lobby: ResMut<Lobby>, mut table: NonSendMut<Table>, setup: Res<Setup>) {
    let Some(read) = pasting.0.as_mut().and_then(ClipboardRead::poll_result) else { return };
    pasting.0 = None;
    let Ok(code) = read else {
        lobby.mistake = Some(Mistake::Clipboard);
        return;
    };
    let result = match (&lobby.face, &mut table.0) {
        (Face::Choose | Face::Over(_), _) => Online::join(&code, *setup).map(|online| table.0 = Some(online)),
        (Face::Invitation(_), Some(online)) => online.accept(&code),
        _ => return,
    };
    lobby.mistake = result.err().map(Mistake::Code);
}

/// Keeps the screen in step with the connection, and starts the match when both are there.
fn follow(
    mut table: NonSendMut<Table>,
    mut lobby: ResMut<Lobby>,
    screen: Res<State<Screen>>,
    ending: Res<Ending>,
    mut start: MessageWriter<StartMatch>,
    mut next: ResMut<NextState<Screen>>,
) {
    let Some(online) = &mut table.0 else { return };
    if let Some(setup) = online.take_start() {
        start.write(StartMatch(setup));
    }
    let face = match (online.parting(), online.state(), online.code()) {
        (Some(parting), ..) => Face::Over(parting),
        (None, Tie::Preparing, _) | (None, Tie::WaitingForReply, None) => Face::Preparing,
        (None, Tie::WaitingForReply, Some(code)) => Face::Invitation(code),
        (None, Tie::Connecting, Some(code)) if !online.is_host() => Face::Reply(code),
        (None, Tie::Open, _) => Face::Asleep,
        _ => Face::Connecting,
    };
    let again = (online.asked(), online.invited());
    let playing = matches!(screen.get(), Screen::Playing | Screen::Paused);
    // A match that is decided plays out to its result, whoever leaves meanwhile.
    if playing && matches!(face, Face::Over(_)) && ending.0.is_none() {
        next.set(Screen::Lobby);
    }
    if lobby.face != face || lobby.again != again {
        lobby.copied &= lobby.face == face;
        lobby.face = face;
        lobby.again = again;
    }
}

/// While the other side is silent the match stands still, and the player should know why.
fn wait_plate(
    mut commands: Commands,
    table: NonSend<Table>,
    screen: Res<State<Screen>>,
    sim: Res<Sim>,
    hold: Res<Hold>,
    lang: Res<Lang>,
    font: Res<UiFont>,
    mut plates: Query<(Entity, &mut Text), With<WaitPlate>>,
) {
    let waited = table.0.as_ref().map_or(0.0, Online::waiting);
    let shown = *screen.get() == Screen::Playing && !hold.0 && sim.world.tick > 0 && waited > PATIENCE;
    let words = format!("{} {waited:.0} {}", tr(*lang, S::NetWaiting), tr(*lang, S::Seconds));
    match (shown, plates.single_mut()) {
        (true, Ok((_, mut text))) => {
            if text.0 != words {
                text.0 = words;
            }
        }
        (true, Err(_)) => {
            let node = Node {
                position_type: PositionType::Absolute,
                top: Val::Percent(24.0),
                justify_self: JustifySelf::Center,
                padding: UiRect::axes(Val::Px(18.0), Val::Px(9.0)),
                ..default()
            };
            let back = BackgroundColor(Color::srgba(0.02, 0.03, 0.04, 0.82));
            commands.spawn((WaitPlate, node, back, text(&font, 19.0, theme::AMBER, words), shadow(), Blocker, GlobalZIndex(30)));
        }
        (false, Ok((plate, _))) => commands.entity(plate).despawn(),
        (false, Err(_)) => {}
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::time::TimeUpdateStrategy;
    use dryline_sim::{Command, Faction, Kind, PlayerId, StructureKind};
    use dryline_view::{Orders, ViewPlugin};

    use super::*;

    /// Two whole games, without pictures, that have found each other.
    fn players() -> [App; 2] {
        let wish = |human, ai, seed| Setup { seed, human, ai, difficulty: default(), small_sun: true, seat: None };
        let tables = Online::pair(wish(Faction::Cinder, Faction::Meridian, 11), wish(Faction::Windward, Faction::Cinder, 12));
        tables.map(|online| {
            let mut app = App::new();
            app.add_plugins((
                MinimalPlugins,
                bevy::state::app::StatesPlugin,
                ViewPlugin { seed: 1, human: Faction::Meridian, ai: Faction::Cinder },
                crate::session::plugin,
                plugin,
            ))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .insert_resource(UiFont(default()))
            .init_resource::<Lang>()
            .init_resource::<Clipboard>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_message::<Clicked>();
            // The first frame enters the menu, where nobody is connected.
            app.update();
            show(&mut app, Screen::Lobby);
            app.world_mut().non_send_mut::<Table>().0 = Some(online);
            app
        })
    }

    fn show(app: &mut App, screen: Screen) {
        app.world_mut().resource_mut::<NextState<Screen>>().set(screen);
        app.update();
    }

    fn run(apps: &mut [App; 2], seconds: f32) {
        for _ in 0..(seconds * 60.0) as u32 {
            apps.iter_mut().for_each(App::update);
        }
    }

    fn screen(app: &App) -> Screen {
        *app.world().resource::<State<Screen>>().get()
    }

    fn sim(app: &App) -> &Sim {
        app.world().resource::<Sim>()
    }

    fn click(app: &mut App, action: UiAction) {
        app.world_mut().write_message(Clicked { action, secondary: false });
    }

    #[test]
    fn two_players_share_one_match_and_neither_can_stop_it() {
        let mut apps = players();
        run(&mut apps, 3.0);
        assert_eq!(apps.each_ref().map(screen), [Screen::Playing; 2]);
        assert_eq!(apps.each_ref().map(|a| sim(a).local), [PlayerId(0), PlayerId(1)]);
        assert_eq!(apps.each_ref().map(|a| a.world().resource::<Setup>().human), [Faction::Cinder, Faction::Windward]);

        // Both give an order at the same moment, and both worlds see both.
        for app in &mut apps {
            app.world_mut().resource_mut::<Orders>().0.push(Command::Build(Kind::Structure(StructureKind::Vane)));
        }
        show(&mut apps[1], Screen::Paused);
        let before = apps.each_ref().map(|a| sim(a).world.tick);
        run(&mut apps, 4.0);
        for (app, before) in apps.iter().zip(before) {
            let world = &sim(app).world;
            assert!(world.tick > before + 60, "the menu of one player stopped the match at {}", world.tick);
            assert!(world.players.iter().all(|p| p.structure_job.is_some()));
        }
        assert_eq!(screen(&apps[1]), Screen::Paused);
    }

    #[test]
    fn whoever_stays_behind_is_told_and_can_go_back_to_the_menu() {
        let mut apps = players();
        run(&mut apps, 2.0);
        show(&mut apps[0], Screen::Menu);
        run(&mut apps, 0.5);
        assert_eq!(screen(&apps[1]), Screen::Lobby);
        assert_eq!(apps[1].world().resource::<Lobby>().face, Face::Over(Parting::Gone));
        show(&mut apps[1], Screen::Menu);
        assert!(apps[1].world().non_send::<Table>().0.is_none());
        assert_eq!(apps[1].world().resource::<Setup>().seat, None, "the next match is against the computer");
    }

    #[test]
    fn the_result_offers_another_round_to_both() {
        let mut apps = players();
        run(&mut apps, 2.0);
        // The host loses everything, at the same tick in both worlds.
        let end = apps.iter().map(|a| sim(a).world.tick).max().unwrap() + 5;
        let mut struck = [false; 2];
        while struck != [true; 2] {
            for (app, struck) in apps.iter_mut().zip(&mut struck) {
                app.update();
                let world = &mut app.world_mut().resource_mut::<Sim>().world;
                assert!(*struck || world.tick <= end, "went past the tick");
                if world.tick == end && !*struck {
                    world.entities.retain(|e| e.owner == PlayerId(1));
                    *struck = true;
                }
            }
        }
        run(&mut apps, 6.0);
        assert_eq!(apps.each_ref().map(screen), [Screen::Defeat, Screen::Victory]);
        click(&mut apps[0], UiAction::Again);
        run(&mut apps, 0.2);
        assert_eq!(apps.each_ref().map(|a| a.world().resource::<Lobby>().again), [(true, false), (false, true)]);
        click(&mut apps[1], UiAction::Again);
        run(&mut apps, 1.0);
        assert_eq!(apps.each_ref().map(screen), [Screen::Playing; 2]);
        let seeds = apps.each_ref().map(|a| a.world().resource::<Setup>().seed);
        assert_eq!(seeds[0], seeds[1]);
        assert_ne!(seeds[0], 11, "a rematch is played on a new map");
        assert!(apps.iter().all(|a| sim(a).world.entities.iter().any(|e| e.owner == PlayerId(0))));
    }

    #[test]
    fn a_sleeping_browser_tab_is_waited_for() {
        let mut apps = players();
        for _ in 0..30 {
            apps[0].update();
        }
        assert_eq!(apps[0].world().resource::<Lobby>().face, Face::Asleep);
        assert_eq!(screen(&apps[0]), Screen::Lobby);
        run(&mut apps, 1.0);
        assert_eq!(apps.each_ref().map(screen), [Screen::Playing; 2]);
    }

    #[test]
    fn a_wrong_code_is_explained_and_nothing_else_happens() {
        let [mut app, _other] = players();
        app.world_mut().non_send_mut::<Table>().0 = None;
        *app.world_mut().resource_mut::<Lobby>() = Lobby::default();
        app.world_mut().resource_mut::<Pasting>().0 = Some(ClipboardRead::Ready(Ok("hello there".into())));
        app.update();
        let lobby = app.world().resource::<Lobby>();
        assert!(matches!(lobby.mistake, Some(Mistake::Code(_))), "{lobby:?}");
        assert_eq!(lobby.face, Face::Choose);
        assert!(app.world().non_send::<Table>().0.is_none());
    }
}
