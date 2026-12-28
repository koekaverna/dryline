//! A real match with simple shapes, for trying and photographing the HUD.
//!
//! `cargo run --example preview` plays it. `-- --scene NAME --screenshot PATH
//! [--size 2560x1440] [--lang en]
//! [--dpi 1.5]` renders one prepared scene off screen.
//! `-- --check` drives a match with injected input and reports the result.

#[path = "preview/check.rs"]
mod check;
#[path = "preview/scenes.rs"]
mod scenes;
#[path = "preview/stage.rs"]
mod stage;

use bevy::app::ScheduleRunnerPlugin;
use bevy::prelude::*;
use bevy::winit::WinitPlugin;
use dryline_hud::{HudConfig, HudPlugin, Lang};
use dryline_sim::Faction;
use dryline_view::ViewPlugin;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let check = args.iter().any(|a| a == "--check");
    let shot = value("--screenshot");
    let size = value("--size")
        .and_then(|s| s.split_once('x').and_then(|(w, h)| Some(UVec2::new(w.parse().ok()?, h.parse().ok()?))))
        .unwrap_or(UVec2::new(1280, 720));
    let seed = value("--seed").and_then(|s| s.parse().ok()).unwrap_or(1);

    let mut app = App::new();
    let offscreen = shot.is_some() || check;
    if offscreen {
        app.add_plugins((
            DefaultPlugins
                .set(WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..default() })
                .disable::<WinitPlugin>(),
            ScheduleRunnerPlugin::run_loop(std::time::Duration::from_millis(8)),
        ));
    } else {
        let window = Window { title: "Dryline HUD preview".into(), resolution: (size.x, size.y).into(), ..default() };
        app.add_plugins(DefaultPlugins.set(WindowPlugin { primary_window: Some(window), ..default() }));
    }
    app.add_plugins((ViewPlugin { seed, human: Faction::Meridian, ai: Faction::Cinder }, HudPlugin, stage::plugin));
    if value("--lang").as_deref() == Some("en") {
        app.insert_resource(Lang::En);
    }
    if offscreen {
        let dpi = value("--dpi").and_then(|s| s.parse().ok()).unwrap_or(1.0);
        app.insert_resource(HudConfig { edge_scroll: false }).add_plugins(scenes::offscreen(size, dpi));
    }
    if let Some(path) = shot {
        app.add_plugins(scenes::plugin(value("--scene").unwrap_or_else(|| "start".into()), path));
    } else if check {
        app.add_plugins(check::plugin);
    }
    let exit = app.run();
    if exit.is_error() {
        std::process::exit(1);
    }
}
