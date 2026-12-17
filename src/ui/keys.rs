//! Keyboard shortcuts that can be changed in Settings > Keybinds.

use super::client::{Action, Client, SettingsPage};
use crate::settings::Keybind;
use eframe::egui::{self, Key, Modifiers};

/// What a shortcut can do: the name it is saved under, and the name shown.
pub const ACTIONS: &[(&str, &str)] = &[
    ("mute", "Toggle Mute"),
    ("deafen", "Toggle Deafen"),
    ("back", "Go Back"),
    ("forward", "Go Forward"),
    ("settings", "Open User Settings"),
];

fn bind(action: &str, ctrl: bool, shift: bool, alt: bool, key: Key) -> Keybind {
    Keybind { action: action.to_owned(), ctrl, shift, alt, key: key.name().to_owned() }
}

/// Discord's own defaults for the same actions.
pub fn defaults() -> Vec<Keybind> {
    vec![
        bind("mute", true, true, false, Key::M),
        bind("deafen", true, true, false, Key::D),
        bind("back", false, false, true, Key::ArrowLeft),
        bind("forward", false, false, true, Key::ArrowRight),
        bind("settings", true, false, false, Key::Comma),
    ]
}

/// The saved shortcut for an action, or its default; `None` if it was cleared.
pub fn of(saved: &[Keybind], action: &str) -> Option<Keybind> {
    let b = saved.iter().find(|b| b.action == action).cloned().or_else(|| defaults().into_iter().find(|b| b.action == action))?;
    (!b.key.is_empty()).then_some(b)
}

/// "Ctrl + Shift + M".
pub fn label(b: &Keybind) -> String {
    let mut parts = Vec::new();
    if b.ctrl {
        parts.push("Ctrl");
    }
    if b.shift {
        parts.push("Shift");
    }
    if b.alt {
        parts.push("Alt");
    }
    let key = match b.key.as_str() {
        "ArrowLeft" | "Left" => "←",
        "ArrowRight" | "Right" => "→",
        "ArrowUp" | "Up" => "↑",
        "ArrowDown" | "Down" => "↓",
        "Comma" => ",",
        other => other,
    };
    parts.push(key);
    parts.join(" + ")
}

/// Two shortcuts are the same combination of keys.
pub fn same_keys(a: &Keybind, b: &Keybind) -> bool {
    (a.ctrl, a.shift, a.alt, a.key.as_str()) == (b.ctrl, b.shift, b.alt, b.key.as_str())
}

/// Save a new combination for an action, taking it away from any action that had it.
pub fn set(saved: &mut Vec<Keybind>, new: Keybind) {
    for (action, _) in ACTIONS {
        if *action == new.action {
            continue;
        }
        if of(saved, action).is_some_and(|b| same_keys(&b, &new)) {
            saved.retain(|b| b.action != *action);
            saved.push(Keybind { action: (*action).to_owned(), ctrl: false, shift: false, alt: false, key: String::new() });
        }
    }
    saved.retain(|b| b.action != new.action);
    saved.push(new);
}

/// The first key pressed this frame, with the modifiers held, for recording a shortcut.
pub fn pressed_combo(ctx: &egui::Context) -> Option<(Modifiers, Key)> {
    ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. } => Some((*modifiers, *key)),
            _ => None,
        })
    })
}

/// Run whichever shortcuts were pressed this frame.
pub fn run(ctx: &egui::Context, c: &Client, acts: &mut Vec<Action>) {
    // Not while a new shortcut is being recorded.
    if ctx.data(|d| d.get_temp::<String>(egui::Id::new("kb-rec"))).is_some() {
        return;
    }
    for (action, _) in ACTIONS {
        let Some(b) = of(&c.settings.extra.keybinds, action) else { continue };
        let Some(key) = Key::from_name(&b.key) else { continue };
        let mods = Modifiers { alt: b.alt, ctrl: b.ctrl, shift: b.shift, mac_cmd: false, command: b.ctrl };
        if !ctx.input_mut(|i| i.consume_key(mods, key)) {
            continue;
        }
        acts.push(match *action {
            "mute" => Action::ToggleMute,
            "deafen" => Action::ToggleDeaf,
            "back" => Action::GoBack,
            "forward" => Action::GoForward,
            _ => Action::OpenSettings(SettingsPage::Account),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_have_names() {
        assert_eq!(label(&bind("mute", true, true, false, Key::M)), "Ctrl + Shift + M");
        assert_eq!(label(&bind("back", false, false, true, Key::ArrowLeft)), "Alt + ←");
    }

    #[test]
    fn every_action_has_a_default_that_reads_back() {
        for (action, _) in ACTIONS {
            let b = of(&[], action).unwrap();
            assert!(Key::from_name(&b.key).is_some(), "{action}");
        }
    }

    #[test]
    fn taking_a_combination_clears_it_from_the_other_action() {
        let mut saved = Vec::new();
        // Give "deafen" the default combination of "mute".
        set(&mut saved, bind("deafen", true, true, false, Key::M));
        assert_eq!(of(&saved, "deafen").unwrap().key, "M");
        assert!(of(&saved, "mute").is_none());
        // And "mute" can be given something new.
        set(&mut saved, bind("mute", true, false, false, Key::K));
        assert_eq!(label(&of(&saved, "mute").unwrap()), "Ctrl + K");
    }
}
