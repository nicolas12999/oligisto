//! Translates egui's keyboard into commands for the engine, which uses the DOM names.

use eframe::egui::{Event, Key, Modifiers as EguiModifiers};
use gosub_engine::events::{Modifiers, TabCommand};

/// What the page gets out of the events of this frame. `editable` tells whether the focus is in a
/// text field.
pub fn commands(events: &[Event], editable: bool) -> Vec<TabCommand> {
    events.iter().flat_map(|event| translate(event, editable)).collect()
}

fn translate(event: &Event, editable: bool) -> Vec<TabCommand> {
    match event {
        Event::Text(text) if editable => vec![TabCommand::TextInput { text: text.clone() }],
        // Outside a field letters are keys: space scrolls the page or presses a button, and a
        // drop-down list searches by initial.
        Event::Text(text) => text
            .chars()
            .map(|c| key_down(&c.to_string(), Modifiers::empty()))
            .collect(),
        // egui turns these combinations into events of their own.
        Event::Copy => vec![key_down("c", Modifiers::CONTROL)],
        Event::Cut => vec![key_down("x", Modifiers::CONTROL)],
        Event::Paste(text) => vec![TabCommand::TextInput { text: text.clone() }],
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => {
            let chord = modifiers.ctrl || modifiers.mac_cmd;
            match named(*key) {
                Some(name) => vec![key_down(name, translate_modifiers(*modifiers))],
                // A plain letter arrives separately, as `Text`, with the keyboard layout and the
                // capitals already applied.
                None if chord && key.name().len() == 1 => {
                    vec![key_down(&key.name().to_lowercase(), translate_modifiers(*modifiers))]
                }
                None => vec![],
            }
        }
        _ => vec![],
    }
}

fn key_down(key: &str, modifiers: Modifiers) -> TabCommand {
    TabCommand::KeyDown {
        key: key.to_string(),
        code: key.to_string(),
        modifiers,
    }
}

fn translate_modifiers(m: EguiModifiers) -> Modifiers {
    let mut out = Modifiers::empty();
    out.set(Modifiers::SHIFT, m.shift);
    out.set(Modifiers::CONTROL, m.ctrl);
    out.set(Modifiers::ALT, m.alt);
    out.set(Modifiers::META, m.mac_cmd);
    out
}

fn named(key: Key) -> Option<&'static str> {
    Some(match key {
        Key::ArrowDown => "ArrowDown",
        Key::ArrowUp => "ArrowUp",
        Key::ArrowLeft => "ArrowLeft",
        Key::ArrowRight => "ArrowRight",
        Key::PageDown => "PageDown",
        Key::PageUp => "PageUp",
        Key::Home => "Home",
        Key::End => "End",
        Key::Enter => "Enter",
        Key::Tab => "Tab",
        Key::Escape => "Escape",
        Key::Backspace => "Backspace",
        Key::Delete => "Delete",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, modifiers: EguiModifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    /// `(key, modifiers)` for each key press, and `text:...` for each text.
    fn seen(events: &[Event], editable: bool) -> Vec<(String, Modifiers)> {
        commands(events, editable)
            .into_iter()
            .map(|c| match c {
                TabCommand::KeyDown { key, modifiers, .. } => (key, modifiers),
                TabCommand::TextInput { text } => (format!("texto:{text}"), Modifiers::empty()),
                other => panic!("orden inesperada: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn typing_arrives_once() {
        // egui sends the key and also the text it produces.
        let events = [press(Key::A, EguiModifiers::SHIFT), Event::Text("Á".into())];
        assert_eq!(seen(&events, true), [("texto:Á".to_string(), Modifiers::empty())]);
    }

    #[test]
    fn space_is_a_key_outside_fields() {
        let events = [press(Key::Space, EguiModifiers::NONE), Event::Text(" ".into())];
        assert_eq!(seen(&events, false), [(" ".to_string(), Modifiers::empty())]);
    }

    #[test]
    fn chords_and_named_keys() {
        assert_eq!(
            seen(&[press(Key::A, EguiModifiers::CTRL)], true),
            [("a".to_string(), Modifiers::CONTROL)]
        );
        assert_eq!(
            seen(&[press(Key::ArrowLeft, EguiModifiers::SHIFT)], true),
            [("ArrowLeft".to_string(), Modifiers::SHIFT)]
        );
        assert_eq!(seen(&[Event::Copy], true), [("c".to_string(), Modifiers::CONTROL)]);
    }

    #[test]
    fn releases_are_ignored() {
        let release = Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: EguiModifiers::NONE,
        };
        assert!(commands(&[release], true).is_empty());
    }
}
