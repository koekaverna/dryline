//! Start, pause and result screens, rebuilt whenever what they show changes.

use bevy::prelude::*;
use dryline_sim::{Difficulty, Faction, TICK_HZ};
use dryline_view::Sim;

use super::{absolute, button, column, panel, row, text};
use crate::control::UiAction;
use crate::input::{Device, Pointer};
use crate::session::{Screen, Setup};
use crate::strings::{self, S, tr};
use crate::theme::{self, AMBER, DIM, ETCH, INK, TEAL, UiFont};
use crate::{HudSet, Lang};

#[derive(Component)]
struct ScreenRoot;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Update, rebuild.in_set(HudSet::Draw));
}

type Shown = (Screen, Lang, u64, Faction, Faction, Difficulty, bool, bool);

fn rebuild(
    mut commands: Commands,
    screen: Res<State<Screen>>,
    lang: Res<Lang>,
    setup: Res<Setup>,
    pointer: Res<Pointer>,
    sim: Res<Sim>,
    ending: Res<crate::session::Ending>,
    font: Res<UiFont>,
    roots: Query<Entity, With<ScreenRoot>>,
    mut shown: Local<Option<Shown>>,
) {
    let pad = pointer.device == Device::Pad;
    let now = (*screen.get(), *lang, setup.seed, setup.human, setup.ai, setup.difficulty, setup.small_sun, pad);
    if *shown == Some(now) {
        return;
    }
    *shown = Some(now);
    for root in &roots {
        commands.entity(root).despawn();
    }
    if *screen.get() == Screen::Playing {
        return;
    }
    let dim = if *screen.get() == Screen::Menu { 0.86 } else { 0.72 };
    let root = commands
        .spawn((
            ScreenRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..absolute()
            },
            BackgroundColor(Color::srgba(0.015, 0.028, 0.032, dim)),
            super::Blocker,
            GlobalZIndex(40),
        ))
        .id();
    let centred = Node { align_items: AlignItems::Center, padding: UiRect::axes(Val::Px(36.0), Val::Px(20.0)), ..column(10.0) };
    let plate = panel(&mut commands, root, centred, theme::accent(setup.human));
    let mut build = Builder { commands: &mut commands, font: &font, lang: *lang, pad };
    let tick = ending.0.map_or(sim.world.tick, |over| over.tick);
    match screen.get() {
        Screen::Menu => build.menu(plate, &setup),
        Screen::Paused => build.pause(plate),
        Screen::Victory => build.result(plate, true, tick, setup.difficulty),
        Screen::Defeat => build.result(plate, false, tick, setup.difficulty),
        Screen::Playing => {}
    }
}

struct Builder<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    font: &'a UiFont,
    lang: Lang,
    pad: bool,
}

impl Builder<'_, '_, '_> {
    fn line(&mut self, parent: Entity, size: f32, color: Color, content: impl Into<String>) {
        self.commands.spawn((text(self.font, size, color, content), ChildOf(parent)));
    }

    fn node(&mut self, parent: Entity, node: Node) -> Entity {
        self.commands.spawn((node, ChildOf(parent))).id()
    }

    fn button(&mut self, parent: Entity, action: UiAction, width: f32, size: f32, caption: impl Into<String>) -> Entity {
        let node = Node { min_width: Val::Px(width), ..default() };
        button(self.commands, parent, self.font, action, node, size, caption)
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

    fn menu(&mut self, plate: Entity, setup: &Setup) {
        let lang = self.lang;
        self.line(plate, 52.0, AMBER, tr(lang, S::Title));
        self.line(plate, 15.0, INK, tr(lang, S::Tagline));
        self.line(plate, 14.0, TEAL, tr(lang, S::Goal));
        self.rule(plate);
        self.line(plate, 12.0, DIM, tr(lang, S::ChooseFaction));
        let factions = self.node(plate, Node { align_items: AlignItems::Stretch, ..row(10.0) });
        for faction in [Faction::Meridian, Faction::Cinder, Faction::Windward] {
            let (name, about) = strings::faction(lang, faction);
            let chosen = faction == setup.human;
            let color = theme::accent(faction);
            let card = self
                .commands
                .spawn((
                    Node {
                        width: Val::Px(230.0),
                        padding: UiRect::all(Val::Px(10.0)),
                        border: UiRect::new(Val::Px(1.0), Val::Px(1.0), Val::Px(4.0), Val::Px(1.0)),
                        align_items: AlignItems::Center,
                        ..column(4.0)
                    },
                    UiAction::Faction(faction),
                    super::Hoverable(if chosen { theme::GLASS_LIGHT } else { theme::GLASS }),
                    BackgroundColor(theme::GLASS),
                    BorderColor::all(if chosen { color } else { ETCH }),
                    ChildOf(factions),
                ))
                .id();
            self.line(card, 19.0, color, name);
            self.line(card, 12.5, if chosen { INK } else { DIM }, about);
        }
        let ai = strings::faction(lang, setup.ai).0;
        let choices = self.node(plate, row(8.0));
        self.button(choices, UiAction::Opponent, 300.0, 14.0, format!("{}: {ai}", tr(lang, S::Opponent)));
        let allowed = tr(lang, if setup.small_sun { S::Yes } else { S::No }).to_lowercase();
        self.button(choices, UiAction::SuperWeapon, 180.0, 14.0, format!("{}: {allowed}", tr(lang, S::SuperWeapon)));
        self.line(plate, 12.0, DIM, tr(lang, S::Level).to_uppercase());
        let levels = self.node(plate, Node { align_items: AlignItems::Stretch, ..row(8.0) });
        for level in [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard] {
            let (name, about) = strings::difficulty(lang, level);
            let chosen = level == setup.difficulty;
            let card = self
                .commands
                .spawn((
                    Node {
                        width: Val::Px(180.0),
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        align_items: AlignItems::Center,
                        ..column(1.0)
                    },
                    UiAction::Difficulty(level),
                    super::Hoverable(if chosen { theme::GLASS_LIGHT } else { theme::GLASS }),
                    BackgroundColor(theme::GLASS),
                    BorderColor::all(if chosen { AMBER } else { ETCH }),
                    ChildOf(levels),
                ))
                .id();
            self.line(card, 15.0, if chosen { AMBER } else { INK }, name);
            self.line(card, 11.5, DIM, about);
        }
        let seed = self.node(plate, row(8.0));
        self.line(seed, 14.0, DIM, tr(lang, S::MapSeed));
        self.button(seed, UiAction::Seed(-1), 30.0, 16.0, "−");
        self.line(seed, 18.0, AMBER, format!("{:06}", setup.seed));
        self.button(seed, UiAction::Seed(1), 30.0, 16.0, "+");
        self.button(seed, UiAction::RandomSeed, 90.0, 14.0, tr(lang, S::Random));
        let start = self.button(plate, UiAction::Start, 320.0, 24.0, tr(lang, S::Start));
        self.commands.entity(start).insert(BorderColor::all(AMBER));
        let rows = strings::controls(lang, self.pad);
        self.controls(plate, &rows[..5]);
        self.button(plate, UiAction::Language, 120.0, 13.0, tr(lang, S::Language));
    }

    fn pause(&mut self, plate: Entity) {
        let lang = self.lang;
        self.line(plate, 34.0, AMBER, tr(lang, S::Paused));
        let buttons = self.node(plate, row(10.0));
        self.button(buttons, UiAction::Resume, 150.0, 17.0, tr(lang, S::Resume));
        self.button(buttons, UiAction::Restart, 150.0, 17.0, tr(lang, S::Restart));
        self.button(buttons, UiAction::Menu, 150.0, 17.0, tr(lang, S::MainMenu));
        self.button(buttons, UiAction::Language, 100.0, 17.0, tr(lang, S::Language));
        self.rule(plate);
        self.line(plate, 14.0, TEAL, tr(lang, S::Goal));
        self.line(plate, 12.0, DIM, tr(lang, S::Controls));
        self.controls(plate, strings::controls(lang, self.pad));
    }

    fn result(&mut self, plate: Entity, won: bool, tick: u64, level: Difficulty) {
        let lang = self.lang;
        let (title, color, body) = if won { (S::Victory, TEAL, S::VictoryText) } else { (S::Defeat, theme::DANGER, S::DefeatText) };
        self.line(plate, 60.0, color, tr(lang, title));
        self.line(plate, 16.0, INK, tr(lang, body));
        let seconds = tick / u64::from(TICK_HZ);
        self.line(plate, 15.0, DIM, format!("{}: {}:{:02}", tr(lang, S::MatchTime), seconds / 60, seconds % 60));
        self.line(plate, 15.0, DIM, format!("{}: {}", tr(lang, S::Level), strings::difficulty(lang, level).0));
        self.rule(plate);
        let buttons = self.node(plate, row(10.0));
        self.button(buttons, UiAction::Restart, 170.0, 18.0, tr(lang, S::Rematch));
        self.button(buttons, UiAction::Menu, 170.0, 18.0, tr(lang, S::MainMenu));
    }
}
