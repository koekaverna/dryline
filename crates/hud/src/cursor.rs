//! Keeps the cursor inside the window during a match, so that edge scrolling
//! works, and switches fullscreen with F11.
//!
//! On the desktop the system confines its own cursor. Browsers can only take the
//! mouse away altogether, so there the game moves and draws a cursor itself.

use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, MonitorSelection, PrimaryWindow, WindowMode};

use crate::input::{Pointer, PointerRead};
use crate::{HudConfig, Screen};

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Update, toggle_fullscreen);
    if cfg!(target_arch = "wasm32") {
        app.add_systems(PreUpdate, capture.before(PointerRead));
    } else {
        app.add_systems(Update, confine.after(toggle_fullscreen));
    }
}

fn toggle_fullscreen(keys: Res<ButtonInput<KeyCode>>, windows: Query<&mut Window, With<PrimaryWindow>>) {
    if !keys.just_pressed(KeyCode::F11) {
        return;
    }
    for mut window in windows {
        window.mode = match window.mode {
            WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            _ => WindowMode::Windowed,
        };
    }
}

fn confine(
    screen: Res<State<Screen>>,
    config: Res<HudConfig>,
    windows: Query<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
) {
    for (window, mut cursor) in windows {
        let wanted = grab_mode(*screen.get(), window.focused, config.edge_scroll);
        // Windows keeps the area it was given when the window moves or changes size, and
        // any program can replace it, which leaves an invisible wall across the screen.
        // Asking again every frame puts it right, and does nothing while it is right.
        let renew = cfg!(windows) && wanted == CursorGrabMode::Confined;
        if renew || cursor.grab_mode != wanted {
            cursor.grab_mode = wanted;
        }
    }
}

fn grab_mode(screen: Screen, focused: bool, edge_scroll: bool) -> CursorGrabMode {
    if focused && edge_scroll && screen == Screen::Playing { CursorGrabMode::Confined } else { CursorGrabMode::None }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Keep,
    Request,
    Release,
    /// The player pressed Esc or switched to something else.
    Pause,
}

/// `had` and `has` tell whether the browser gave us the mouse, a frame ago and now.
fn next_step(wanted: bool, had: bool, has: bool, asked: bool) -> Step {
    match (wanted, has) {
        (true, false) if had => Step::Pause,
        (true, false) if asked => Step::Request,
        (false, true) => Step::Release,
        _ => Step::Keep,
    }
}

fn capture(
    screen: Res<State<Screen>>,
    config: Res<HudConfig>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut pointer: ResMut<Pointer>,
    mut next: ResMut<NextState<Screen>>,
) {
    let has = browser::has_mouse();
    let had = std::mem::replace(&mut pointer.captured, has);
    let wanted = config.edge_scroll && *screen.get() == Screen::Playing;
    // Browsers only listen right after a click or key, such as the one that started
    // the match. If they refuse, the next click tries again.
    let asked = screen.is_changed() || buttons.get_just_pressed().next().is_some();
    match next_step(wanted, had, has, asked) {
        Step::Keep => {}
        Step::Request => browser::take_mouse(),
        Step::Release => browser::free_mouse(),
        Step::Pause => next.set(Screen::Paused),
    }
}

#[cfg(target_arch = "wasm32")]
mod browser {
    fn document() -> Option<web_sys::Document> {
        web_sys::window()?.document()
    }

    pub fn has_mouse() -> bool {
        document().is_some_and(|d| d.pointer_lock_element().is_some())
    }

    pub fn take_mouse() {
        if let Some(canvas) = document().and_then(|d| d.query_selector("canvas").ok().flatten()) {
            canvas.request_pointer_lock();
        }
    }

    pub fn free_mouse() {
        if let Some(document) = document() {
            document.exit_pointer_lock();
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod browser {
    pub fn has_mouse() -> bool {
        false
    }

    pub fn take_mouse() {}

    pub fn free_mouse() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cursor_is_held_only_while_playing_in_a_focused_window() {
        assert_eq!(grab_mode(Screen::Playing, true, true), CursorGrabMode::Confined);
        assert_eq!(grab_mode(Screen::Playing, false, true), CursorGrabMode::None);
        assert_eq!(grab_mode(Screen::Playing, true, false), CursorGrabMode::None);
        for screen in [Screen::Menu, Screen::Paused, Screen::Victory, Screen::Defeat] {
            assert_eq!(grab_mode(screen, true, true), CursorGrabMode::None);
        }
    }

    #[test]
    #[cfg(windows)]
    fn the_limits_are_renewed_every_frame_of_a_match_and_only_then() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .insert_state(Screen::Playing)
            .insert_resource(HudConfig { edge_scroll: true })
            .add_systems(Update, confine);
        let window = app.world_mut().spawn((Window::default(), CursorOptions::default(), PrimaryWindow)).id();
        let ticks = |app: &App| app.world().entity(window).get_change_ticks::<CursorOptions>().unwrap().changed;
        let mut before = ticks(&app);
        for _ in 0..3 {
            app.update();
            assert_ne!(ticks(&app), before, "asked again");
            before = ticks(&app);
        }
        assert_eq!(app.world().get::<CursorOptions>(window).unwrap().grab_mode, CursorGrabMode::Confined);
        // Another program is in front: let go once, then leave the mouse alone.
        app.world_mut().get_mut::<Window>(window).unwrap().focused = false;
        app.update();
        assert_eq!(app.world().get::<CursorOptions>(window).unwrap().grab_mode, CursorGrabMode::None);
        before = ticks(&app);
        app.update();
        assert_eq!(ticks(&app), before);
    }

    #[test]
    fn the_browser_is_asked_once_per_click_and_escape_pauses() {
        // Starting a match asks; waiting for the answer does not ask again.
        assert_eq!(next_step(true, false, false, true), Step::Request);
        assert_eq!(next_step(true, false, false, false), Step::Keep);
        assert_eq!(next_step(true, false, true, false), Step::Keep);
        // Clicking around with the mouse in hand changes nothing.
        assert_eq!(next_step(true, true, true, true), Step::Keep);
        // Losing it pauses, even in the frame of a click.
        assert_eq!(next_step(true, true, false, false), Step::Pause);
        assert_eq!(next_step(true, true, false, true), Step::Pause);
        // Menus give it back, once.
        assert_eq!(next_step(false, true, true, true), Step::Release);
        assert_eq!(next_step(false, true, false, true), Step::Keep);
    }
}
