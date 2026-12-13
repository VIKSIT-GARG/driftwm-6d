//! Super+1..6 face-switch defaults (DriftWM-6D): present only while
//! `[faces] enabled = true`, never overriding an explicit user bind or
//! unbind, and absent when key defaults are disabled. Stock behavior
//! (Super+1..4 = go-to-bookmark) is unchanged while faces are off.

use driftwm::config::{Action, Config};
use smithay::input::keyboard::{Keysym, ModifiersState, keysyms};

fn logo() -> ModifiersState {
    ModifiersState {
        logo: true,
        ..ModifiersState::default()
    }
}

fn digit(n: u32) -> Keysym {
    let sym = match n {
        1 => keysyms::KEY_1,
        2 => keysyms::KEY_2,
        3 => keysyms::KEY_3,
        4 => keysyms::KEY_4,
        5 => keysyms::KEY_5,
        _ => keysyms::KEY_6,
    };
    Keysym::from(sym)
}

fn from_toml(toml: &str) -> Config {
    let (config, warnings) = Config::from_toml_collect(toml).unwrap();
    assert!(warnings.is_empty(), "config warns: {warnings:#?}");
    config
}

#[test]
fn super_digits_switch_faces_when_enabled() {
    let config = from_toml("[faces]\nenabled = true\n");
    for n in 1..=6u32 {
        let action = config.lookup(&logo(), digit(n));
        assert!(
            matches!(action, Some(Action::GoToFace(name)) if name == &n.to_string()),
            "Super+{n} should be GoToFace(\"{n}\"), got {action:?}"
        );
    }
}

#[test]
fn stock_bookmark_defaults_unchanged_when_faces_disabled() {
    let config = Config::default();
    for n in 1..=4u32 {
        let action = config.lookup(&logo(), digit(n));
        assert!(
            matches!(action, Some(Action::GoToBookmark(name)) if name == &n.to_string()),
            "Super+{n} should stay GoToBookmark(\"{n}\"), got {action:?}"
        );
    }
    assert!(config.lookup(&logo(), digit(5)).is_none());
    assert!(config.lookup(&logo(), digit(6)).is_none());

    // An explicit enabled=false behaves identically.
    let config = from_toml("[faces]\nenabled = false\n");
    assert!(matches!(
        config.lookup(&logo(), digit(1)),
        Some(Action::GoToBookmark(_))
    ));
    assert!(config.lookup(&logo(), digit(6)).is_none());
}

#[test]
fn user_override_and_unbind_win_over_face_defaults() {
    let config = from_toml(
        "[faces]\nenabled = true\n[keybindings]\n\"super+1\" = \"zoom-in\"\n\"super+2\" = \"none\"\n",
    );
    assert!(matches!(
        config.lookup(&logo(), digit(1)),
        Some(Action::ZoomIn)
    ));
    assert!(
        config.lookup(&logo(), digit(2)).is_none(),
        "explicit \"none\" unbind must not be resurrected"
    );
    // Untouched combos still get the face default.
    assert!(matches!(
        config.lookup(&logo(), digit(3)),
        Some(Action::GoToFace(_))
    ));
}

#[test]
fn disabled_key_defaults_suppress_face_shortcuts() {
    let config = from_toml("[faces]\nenabled = true\n[bindings]\ndisable_defaults = [\"keys\"]\n");
    assert!(config.lookup(&logo(), digit(1)).is_none());
    assert!(config.lookup(&logo(), digit(6)).is_none());
}
