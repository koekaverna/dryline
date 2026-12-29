//! Start, pause and result screens, rebuilt whenever what they show changes.

use bevy::prelude::*;
use bevy::ui::widget::NodeImageMode;
use dryline_sim::{Difficulty, Faction, Kind, TICK_HZ, UnitKind};
use dryline_view::Sim;
use dryline_view::online::Parting;

use super::{Kit, absolute, button, column, panel, picture, row, shadow, text};
use crate::art::{Art, Gallery, Skin};
use crate::control::UiAction;
use crate::input::{Device, Pointer};
use crate::lobby::{Face, Lobby, Mistake};
use crate::session::{Screen, Setup};
use crate::strings::{self, S, tr};
use crate::theme::{self, AMBER, DIM, ETCH, INK, TEAL, UiFont};
use crate::{HudSet, Lang};

#[derive(Component)]
struct ScreenRoot;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Update, rebuild.in_set(HudSet::Draw));
}

type Shown = (Screen, Lang, u64, Faction, Faction, Difficulty, bool, bool, Lobby);

fn rebuild(
    mut commands: Commands,
    screen: Res<State<Screen>>,
    lang: Res<Lang>,
    setup: Res<Setup>,
    pointer: Res<Pointer>,
    sim: Res<Sim>,
    ending: Res<crate::session::Ending>,
    lobby: Res<Lobby>,
    font: Res<UiFont>,
    art: Res<Gallery>,
    roots: Query<Entity, With<ScreenRoot>>,
    mut shown: Local<Option<Shown>>,
) {
    let pad = pointer.device == Device::Pad;
    let now = (*screen.get(), *lang, setup.seed, setup.human, setup.ai, setup.difficulty, setup.small_sun, pad, lobby.clone());
    if shown.as_ref() == Some(&now) {
        return;
    }
    *shown = Some(now);
    for root in &roots {
        commands.entity(root).despawn();
    }
    if *screen.get() == Screen::Playing {
        return;
    }
    let root = Node {
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..Node { position_type: PositionType::Absolute, ..column(12.0) }
    };
    let root = commands.spawn((ScreenRoot, root, veil(*screen.get()), super::Blocker, GlobalZIndex(40))).id();
    let kit = Kit { font: &font, art: &art, lang: *lang, pad, faction: setup.human };
    let mut build = Builder { commands: &mut commands, kit };
    let tick = ending.0.map_or(sim.world.tick, |over| over.tick);
    match screen.get() {
        Screen::Menu => build.menu(root, &setup),
        Screen::Lobby => build.lobby(root, &lobby, &setup),
        Screen::Paused => build.pause(root, setup.seat.is_some()),
        Screen::Victory => build.result(root, true, tick, &setup, &lobby),
        Screen::Defeat => build.result(root, false, tick, &setup, &lobby),
        Screen::Playing => {}
    }
}

/// Dusk over the live scene: dark behind the letters, open where the desert is.
fn veil(screen: Screen) -> BackgroundGradient {
    let stops: &[(f32, f32)] = match screen {
        Screen::Menu | Screen::Lobby => &[(0.0, 0.80), (30.0, 0.34), (62.0, 0.38), (84.0, 0.74), (100.0, 0.90)],
        _ => &[(0.0, 0.74), (50.0, 0.56), (100.0, 0.78)],
    };
    let stops = stops.iter().map(|&(at, dark)| ColorStop::new(Color::srgba(0.012, 0.018, 0.028, dark), Val::Percent(at))).collect();
    LinearGradient { color_space: default(), angle: LinearGradient::TO_BOTTOM, stops }.into()
}

/// The machine that suits a faction best.
fn signature(faction: Faction) -> Kind {
    Kind::Unit(match faction {
        Faction::Meridian => UnitKind::Heron,
        Faction::Cinder => UnitKind::Mastiff,
        Faction::Windward => UnitKind::Jackal,
    })
}

struct Builder<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    kit: Kit<'a>,
}

/// Width of the menu, and the gap between its three faction plates.
const MENU: f32 = 780.0;
const GAP: f32 = 12.0;
/// Width of the lines and codes of the lobby.
const LOBBY: f32 = 560.0;

impl Builder<'_, '_, '_> {
    fn line(&mut self, parent: Entity, size: f32, color: Color, content: impl Into<String>) {
        self.commands.spawn((text(self.kit.font, size, color, content), shadow(), ChildOf(parent)));
    }

    fn node(&mut self, parent: Entity, node: Node) -> Entity {
        self.commands.spawn((node, ChildOf(parent))).id()
    }

    fn picture(&mut self, parent: Entity, art: Art, size: Vec2) -> Entity {
        picture(self.commands, parent, &self.kit, art, size)
    }

    fn panel(&mut self, parent: Entity, node: Node) -> Entity {
        panel(self.commands, parent, &self.kit, node)
    }

    fn button(&mut self, parent: Entity, action: UiAction, width: f32, sign: Option<Art>, size: f32, caption: impl Into<String>) -> Entity {
        let node = Node { min_width: Val::Px(width), ..default() };
        button(self.commands, parent, &self.kit, action, node, sign, size, caption)
    }

    /// A plate that can be chosen out of several.
    fn choice(&mut self, parent: Entity, action: UiAction, chosen: bool, node: Node) -> Entity {
        let skin = Skin::BUTTON.chosen(chosen);
        self.commands.spawn((node, action, skin, self.kit.art.picture(skin.art(false)), ChildOf(parent))).id()
    }

    fn rule(&mut self, parent: Entity) {
        self.commands.spawn((Node { width: Val::Px(420.0), height: Val::Px(1.0), ..default() }, BackgroundColor(ETCH), ChildOf(parent)));
    }

    fn controls(&mut self, parent: Entity, rows: &[(&str, &str)]) {
        let table = self.node(
            parent,
            Node {
                display: Display::Grid,
                grid_template_columns: vec![GridTrack::auto(), GridTrack::auto()],
                column_gap: Val::Px(22.0),
                row_gap: Val::Px(1.0),
                ..default()
            },
        );
        for &(keys, what) in rows {
            self.line(table, 13.0, AMBER, keys);
            self.line(table, 13.0, INK, what);
        }
    }

    fn menu(&mut self, root: Entity, setup: &Setup) {
        let lang = self.kit.lang;
        let title = Art::Title(lang);
        // As wide as the plates below, unless a short word would grow too tall.
        let ratio = self.kit.art.ratio(title);
        let width = MENU.min(158.0 * ratio);
        self.picture(root, title, Vec2::new(width, width / ratio));
        self.line(root, 16.0, INK, tr(lang, S::Tagline));

        let factions = self.node(root, row(GAP));
        for faction in [Faction::Meridian, Faction::Cinder, Faction::Windward] {
            self.faction(factions, faction, faction == setup.human);
        }

        let lower = self.node(root, Node { width: Val::Px(MENU), align_items: AlignItems::Stretch, ..row(GAP) });
        let plate = Node { padding: UiRect::axes(Val::Px(18.0), Val::Px(15.0)), ..column(9.0) };
        let plate = self.panel(lower, plate);
        let rivals = self.node(plate, row(8.0));
        let ai = strings::faction(lang, setup.ai).0;
        self.button(rivals, UiAction::Opponent, 268.0, Some(Art::Emblem(setup.ai)), 14.0, format!("{}: {ai}", tr(lang, S::Opponent)));
        let allowed = tr(lang, if setup.small_sun { S::Yes } else { S::No }).to_lowercase();
        self.button(rivals, UiAction::SuperWeapon, 196.0, Some(Art::Sun), 14.0, format!("{}: {allowed}", tr(lang, S::SuperWeapon)));
        let levels = self.node(plate, row(8.0));
        for level in [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard] {
            let (name, about) = strings::difficulty(lang, level);
            let chosen = level == setup.difficulty;
            let node = Node { width: Val::Px(152.0), padding: UiRect::axes(Val::Px(4.0), Val::Px(7.0)), align_items: AlignItems::Center, ..column(1.0) };
            let card = self.choice(levels, UiAction::Difficulty(level), chosen, node);
            self.line(card, 15.0, if chosen { AMBER } else { INK }, name);
            self.line(card, 11.5, DIM, about);
        }
        let seed = self.node(plate, row(8.0));
        self.picture(seed, Art::Map, Vec2::splat(24.0));
        self.line(seed, 14.0, DIM, tr(lang, S::MapSeed));
        self.button(seed, UiAction::Seed(-1), 34.0, None, 15.0, "−");
        self.line(seed, 18.0, AMBER, format!("{:06}", setup.seed));
        self.button(seed, UiAction::Seed(1), 34.0, None, 15.0, "+");
        self.button(seed, UiAction::RandomSeed, 100.0, None, 13.0, tr(lang, S::Random));

        let side = self.node(lower, Node { flex_grow: 1.0, ..column(8.0) });
        let node = Node { flex_grow: 1.0, justify_content: JustifyContent::Center, ..row(12.0) };
        let start = self.choice(side, UiAction::Start, true, node);
        self.picture(start, Art::Emblem(setup.human), Vec2::splat(60.0));
        self.line(start, 30.0, AMBER, tr(lang, S::Start));
        self.button(side, UiAction::Lobby, 0.0, None, 14.0, tr(lang, S::Online));
        self.button(side, UiAction::Language, 0.0, None, 13.0, tr(lang, S::Language));

        self.line(root, 13.0, TEAL, tr(lang, S::Goal));
        let hints = Node { max_width: Val::Px(960.0), flex_wrap: FlexWrap::Wrap, justify_content: JustifyContent::Center, row_gap: Val::Px(2.0), ..row(20.0) };
        let hints = self.node(root, hints);
        for &(keys, what) in &strings::controls(lang, self.kit.pad)[..5] {
            let hint = self.node(hints, row(6.0));
            self.line(hint, 12.5, AMBER, keys);
            self.line(hint, 12.5, INK, what);
        }
    }

    /// Emblem, name and trait of a faction beside the machine that shows it best.
    fn faction(&mut self, parent: Entity, faction: Faction, chosen: bool) {
        let (name, about) = strings::faction(self.kit.lang, faction);
        let size = Vec2::new((MENU - 2.0 * GAP) / 3.0, 168.0);
        let node = Node { width: Val::Px(size.x), height: Val::Px(size.y), ..default() };
        let card = self.choice(parent, UiAction::Faction(faction), chosen, node);
        let tone = if chosen { Color::WHITE } else { Color::srgb(0.62, 0.64, 0.68) };
        for (art, node) in [
            (Art::Portrait(signature(faction), faction), Node { right: Val::Px(8.0), top: Val::Px(8.0), width: Val::Px(154.0), height: Val::Px(113.0), ..absolute() }),
            (Art::Emblem(faction), Node { left: Val::Px(14.0), top: Val::Px(13.0), width: Val::Px(68.0), height: Val::Px(68.0), ..absolute() }),
        ] {
            let image = self.kit.art.picture(art).with_mode(NodeImageMode::Stretch).with_color(tone);
            self.commands.spawn((node, image, ChildOf(card)));
        }
        let words = self.node(card, Node { left: Val::Px(16.0), bottom: Val::Px(12.0), position_type: PositionType::Absolute, ..column(1.0) });
        self.line(words, 19.0, theme::accent(faction), name);
        self.line(words, 12.5, if chosen { INK } else { DIM }, about);
    }

    fn plate(&mut self, root: Entity) -> Entity {
        self.panel(root, Node { align_items: AlignItems::Center, padding: UiRect::axes(Val::Px(40.0), Val::Px(26.0)), ..column(10.0) })
    }

    /// A line that may take several rows.
    fn words(&mut self, parent: Entity, size: f32, color: Color, content: impl Into<String>) {
        let node = Node { max_width: Val::Px(LOBBY), ..default() };
        let layout = TextLayout { justify: Justify::Center, ..default() };
        self.commands.spawn((text(self.kit.font, size, color, content), layout, node, shadow(), ChildOf(parent)));
    }

    /// A code in a well, with the button that copies it.
    fn code(&mut self, parent: Entity, code: &str, copied: bool) {
        let well = Node { width: Val::Px(LOBBY), padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)), ..default() };
        let well = self.commands.spawn((well, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.45)), ChildOf(parent))).id();
        let layout = TextLayout { linebreak: LineBreak::AnyCharacter, ..default() };
        self.commands.spawn((text(self.kit.font, 13.0, TEAL, code), layout, ChildOf(well)));
        let caption = tr(self.kit.lang, if copied { S::Copied } else { S::CopyCode });
        self.button(parent, UiAction::Copy, 190.0, None, 16.0, caption);
    }

    fn lobby(&mut self, root: Entity, lobby: &Lobby, setup: &Setup) {
        let lang = self.kit.lang;
        let plate = self.plate(root);
        let over = matches!(lobby.face, Face::Over(_));
        self.line(plate, 32.0, if over { theme::DANGER } else { AMBER }, tr(lang, if over { S::PartingTitle } else { S::Online }));
        match &lobby.face {
            Face::Choose => {
                self.words(plate, 14.0, INK, tr(lang, S::OnlineText));
                let side = self.node(plate, row(10.0));
                self.picture(side, Art::Emblem(setup.human), Vec2::splat(40.0));
                self.line(side, 17.0, theme::accent(setup.human), strings::faction(lang, setup.human).0);
                self.rule(plate);
                self.button(plate, UiAction::HostTable, 300.0, None, 19.0, tr(lang, S::HostTable));
                self.words(plate, 13.0, DIM, tr(lang, S::HostText));
                self.button(plate, UiAction::Paste, 300.0, None, 19.0, tr(lang, S::PasteInvitation));
                self.words(plate, 13.0, DIM, tr(lang, S::JoinText));
            }
            Face::Preparing => self.line(plate, 18.0, INK, tr(lang, S::NetPreparing)),
            Face::Invitation(code) => {
                self.words(plate, 17.0, INK, tr(lang, S::InvitationStep));
                self.code(plate, code, lobby.copied);
                self.words(plate, 12.5, DIM, tr(lang, S::CodePrivacy));
                self.rule(plate);
                self.words(plate, 17.0, INK, tr(lang, S::ReplyStep));
                self.button(plate, UiAction::Paste, 190.0, None, 16.0, tr(lang, S::PasteReply));
            }
            Face::Reply(code) => {
                self.words(plate, 17.0, INK, tr(lang, S::ReplyText));
                self.code(plate, code, lobby.copied);
                self.words(plate, 12.5, DIM, tr(lang, S::CodePrivacy));
            }
            Face::Connecting => self.line(plate, 18.0, INK, tr(lang, S::NetConnecting)),
            Face::Asleep => self.line(plate, 18.0, TEAL, tr(lang, S::NetAsleep)),
            Face::Over(parting) => {
                let why = match parting {
                    Parting::Gone => S::PartingGone,
                    Parting::NoWay => S::PartingNoWay,
                    Parting::Expired => S::PartingExpired,
                    Parting::Unable => S::PartingUnable,
                    Parting::OtherVersion => S::PartingVersion,
                    Parting::Diverged => S::PartingDiverged,
                };
                self.words(plate, 16.0, INK, tr(lang, why));
                self.button(plate, UiAction::Lobby, 230.0, None, 17.0, tr(lang, S::Online));
            }
        }
        if let Some(mistake) = lobby.mistake {
            let why = match mistake {
                Mistake::Code(error) => strings::code_error(lang, error),
                Mistake::Clipboard => tr(lang, S::BadClipboard),
            };
            self.words(plate, 14.0, theme::DANGER, why);
        }
        self.rule(plate);
        self.button(plate, UiAction::Menu, 190.0, None, 15.0, tr(lang, S::MainMenu));
    }

    fn pause(&mut self, root: Entity, online: bool) {
        let lang = self.kit.lang;
        let plate = self.plate(root);
        self.line(plate, 34.0, AMBER, tr(lang, if online { S::NetMenu } else { S::Paused }));
        if online {
            self.line(plate, 14.0, INK, tr(lang, S::NetNoPause));
        }
        let buttons = self.node(plate, row(10.0));
        self.button(buttons, UiAction::Resume, 150.0, None, 17.0, tr(lang, S::Resume));
        if !online {
            self.button(buttons, UiAction::Restart, 150.0, None, 17.0, tr(lang, S::Restart));
        }
        self.button(buttons, UiAction::Menu, 150.0, None, 17.0, tr(lang, if online { S::Leave } else { S::MainMenu }));
        self.button(buttons, UiAction::Language, 100.0, None, 17.0, tr(lang, S::Language));
        self.rule(plate);
        self.line(plate, 14.0, TEAL, tr(lang, S::Goal));
        self.line(plate, 12.0, DIM, tr(lang, S::Controls));
        self.controls(plate, strings::controls(lang, self.kit.pad));
    }

    fn result(&mut self, root: Entity, won: bool, tick: u64, setup: &Setup, lobby: &Lobby) {
        let lang = self.kit.lang;
        let plate = self.plate(root);
        let (title, color, body) = if won { (S::Victory, TEAL, S::VictoryText) } else { (S::Defeat, theme::DANGER, S::DefeatText) };
        // The sign of whoever holds the field.
        self.picture(plate, Art::Emblem(if won { setup.human } else { setup.ai }), Vec2::splat(128.0));
        self.line(plate, 60.0, color, tr(lang, title));
        self.line(plate, 16.0, INK, tr(lang, body));
        let seconds = tick / u64::from(TICK_HZ);
        self.line(plate, 15.0, DIM, format!("{}: {}:{:02}", tr(lang, S::MatchTime), seconds / 60, seconds % 60));
        let online = setup.seat.is_some();
        if !online {
            self.line(plate, 15.0, DIM, format!("{}: {}", tr(lang, S::Level), strings::difficulty(lang, setup.difficulty).0));
        }
        self.rule(plate);
        let buttons = self.node(plate, row(10.0));
        let gone = matches!(lobby.face, Face::Over(_));
        match lobby.again {
            _ if !online => drop(self.button(buttons, UiAction::Restart, 170.0, None, 18.0, tr(lang, S::Rematch))),
            _ if gone => self.line(buttons, 15.0, DIM, tr(lang, S::PartingGone)),
            (true, _) => self.line(buttons, 16.0, TEAL, tr(lang, S::AgainAsked)),
            (false, theirs) => {
                let caption = tr(lang, if theirs { S::AgainInvited } else { S::Rematch });
                self.button(buttons, UiAction::Again, 170.0, None, 18.0, caption);
            }
        }
        self.button(buttons, UiAction::Menu, 170.0, None, 18.0, tr(lang, S::MainMenu));
    }
}
