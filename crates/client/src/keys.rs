//! Who a key belongs to this frame. While the chat is open every key is the chat's:
//! the Enter that sends a message (or the Esc that closes it) is not seen again by the
//! screens under it, so it does not also take the player to the lobby or the pause menu.
//! The results screens' own keys are letters bound to nothing by default (not Enter).

use macroquad::prelude::KeyCode;

/// What came from the keyboard this frame, for the chat.
#[derive(Default)]
pub struct ChatKeys {
    pub chars: Vec<char>,
    pub backspace: bool,
    pub enter: bool,
    pub escape: bool,
}

#[derive(Debug, PartialEq)]
pub enum Chat {
    /// The chat was closed: the keys are free for the rest of the frame.
    Closed,
    /// Still typing.
    Typing,
    /// Sent (the text, to the team only), and closed.
    Sent(String, bool),
    /// Put away with Esc.
    Cancelled,
}

impl Chat {
    /// The chat had the keyboard this frame (nothing else may act on a key).
    pub fn took_keys(&self) -> bool {
        *self != Chat::Closed
    }
}

/// Feeds the frame's keys to the chat, if it is open.
pub fn chat(input: &mut Option<(String, bool)>, k: &ChatKeys) -> Chat {
    let Some((text, team)) = input.as_mut() else {
        return Chat::Closed;
    };
    for c in &k.chars {
        if !c.is_control() && text.chars().count() < 120 {
            text.push(*c);
        }
    }
    if k.backspace {
        text.pop();
    }
    if k.enter {
        let out = Chat::Sent(text.clone(), *team);
        *input = None;
        out
    } else if k.escape {
        *input = None;
        Chat::Cancelled
    } else {
        Chat::Typing
    }
}

/// The results screens' keys (the report on being knocked out, the match's end).
pub const HIDE: KeyCode = KeyCode::K;
pub const LOBBY: KeyCode = KeyCode::L;
pub const AGAIN: KeyCode = KeyCode::P;

#[derive(Debug, PartialEq)]
pub enum EndKey {
    /// Put the report away and watch on.
    Hide,
    Lobby,
    PlayAgain,
}

/// A results screen's key, if the keys are free this frame (`hide`: a report is up that
/// can be put away; `again`: playing again is offered).
pub fn end_key(
    keys_free: bool,
    pressed: impl Fn(KeyCode) -> bool,
    hide: bool,
    again: bool,
) -> Option<EndKey> {
    if !keys_free {
        return None;
    }
    if hide && pressed(HIDE) {
        Some(EndKey::Hide)
    } else if pressed(LOBBY) {
        Some(EndKey::Lobby)
    } else if again && pressed(AGAIN) {
        Some(EndKey::PlayAgain)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_in_the_chat_only_sends() {
        let mut input = Some(("gg".to_string(), false));
        let keys = ChatKeys {
            enter: true,
            ..Default::default()
        };
        let c = chat(&mut input, &keys);
        assert_eq!(c, Chat::Sent("gg".into(), false));
        assert!(input.is_none());
        // the same frame: every key held down, nothing on the screens under the chat acts
        let all = |_: KeyCode| true;
        assert_eq!(end_key(!c.took_keys(), all, true, true), None);
        // and Enter alone never leaves, even with the chat closed
        let enter = |k: KeyCode| k == KeyCode::Enter;
        assert_eq!(end_key(true, enter, true, true), None);
    }

    #[test]
    fn esc_in_the_chat_only_closes_it() {
        let mut input = Some((String::new(), true));
        let keys = ChatKeys {
            escape: true,
            ..Default::default()
        };
        let c = chat(&mut input, &keys);
        assert_eq!(c, Chat::Cancelled);
        assert!(c.took_keys() && input.is_none());
    }

    #[test]
    fn letters_typed_into_the_chat_are_not_the_screens_keys() {
        let mut input = Some((String::new(), false));
        let keys = ChatKeys {
            chars: vec!['l', 'p', 'k'],
            ..Default::default()
        };
        let c = chat(&mut input, &keys);
        assert_eq!(c, Chat::Typing);
        assert_eq!(input.as_ref().unwrap().0, "lpk");
        let all = |_: KeyCode| true;
        assert_eq!(end_key(!c.took_keys(), all, true, true), None);
    }

    #[test]
    fn with_the_chat_closed_the_screens_keys_work() {
        let mut input = None;
        let c = chat(&mut input, &ChatKeys::default());
        assert!(!c.took_keys());
        let key = |want: KeyCode| move |k: KeyCode| k == want;
        assert_eq!(end_key(true, key(HIDE), true, true), Some(EndKey::Hide));
        assert_eq!(end_key(true, key(LOBBY), true, true), Some(EndKey::Lobby));
        assert_eq!(
            end_key(true, key(AGAIN), true, true),
            Some(EndKey::PlayAgain)
        );
        // no report to hide, no playing again offered: those keys do nothing
        assert_eq!(end_key(true, key(HIDE), false, false), None);
        assert_eq!(end_key(true, key(AGAIN), false, false), None);
    }
}
