//! Who a key belongs to this frame. While the chat is open every key is the chat's:
//! the Enter that sends a message (or the Esc that closes it) is not seen again by the
//! screens under it, so it does not also take the player to the lobby or the pause menu.
//! The results screens' own keys are letters bound to nothing else by default (not
//! Enter), and the player may bind them elsewhere (`binds::Action::Results*`).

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

/// Whether the game may act on this frame's keys: not while the chat had them (open,
/// sending, put away) nor in the frame it opened. On a slow computer (a frame of 35–50 ms)
/// the last letter and Enter come in one frame: they are the chat's alone.
pub fn game_gets_keys(chat: &Chat, opened_now: bool) -> bool {
    !chat.took_keys() && !opened_now
}

impl Chat {
    /// (`game_gets_keys` for a chat that had the keys or not)
    pub fn had(took: bool) -> Chat {
        if took {
            Chat::Typing
        } else {
            Chat::Closed
        }
    }
}

/// Keys still held when the chat let go of the keyboard (the letter typed just before
/// Enter): they count for the game only once let go and pressed again. A bit per action.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Swallow {
    mask: u64,
}

impl Swallow {
    pub const fn new() -> Swallow {
        Swallow { mask: 0 }
    }

    /// The chat had the keys this frame: whatever is `held` now is the chat's until let go.
    pub fn chat_had(&mut self, held: u64) {
        self.mask |= held;
    }

    /// A new frame with these keys held: those let go are the game's again. Returns what
    /// the game sees held.
    pub fn frame(&mut self, held: u64) -> u64 {
        self.mask &= held;
        held & !self.mask
    }

    /// Whether the game may see action `bit` this frame.
    pub fn lets(&self, bit: u64) -> bool {
        self.mask & bit == 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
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
    pressed: impl Fn(EndKey) -> bool,
    hide: bool,
    again: bool,
) -> Option<EndKey> {
    if !keys_free {
        return None;
    }
    if hide && pressed(EndKey::Hide) {
        Some(EndKey::Hide)
    } else if pressed(EndKey::Lobby) {
        Some(EndKey::Lobby)
    } else if again && pressed(EndKey::PlayAgain) {
        Some(EndKey::PlayAgain)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// «g4» and Enter in one frame (a slow computer): only the message, no grenade and no
    /// killstreak; the «g» still held the next frame is not a tap of the grenade key; let
    /// go and pressed again, it is.
    #[test]
    fn the_last_letters_and_enter_in_one_frame_are_only_the_chats() {
        let mut input = Some((String::new(), false));
        let keys = ChatKeys {
            chars: vec!['g', '4'],
            enter: true,
            ..Default::default()
        };
        let c = chat(&mut input, &keys);
        assert_eq!(c, Chat::Sent("g4".into(), false));
        assert!(input.is_none());
        assert!(
            !game_gets_keys(&c, false),
            "the game acted on the chat's keys"
        );
        // (bits: the grenade key 1, the killstreak 2)
        let (g, ks) = (1u64, 2u64);
        let mut sw = Swallow::default();
        sw.frame(g | ks);
        sw.chat_had(g | ks);
        assert!(!sw.lets(g) && !sw.lets(ks));
        // next frame: the chat closed, «g» still down — not the game's
        let next = chat(&mut input, &ChatKeys::default());
        assert!(game_gets_keys(&next, false));
        assert_eq!(sw.frame(g), 0);
        assert!(!sw.lets(g));
        // let go, then pressed again: the game's
        assert_eq!(sw.frame(0), 0);
        assert_eq!(sw.frame(g), g);
        assert!(sw.lets(g) && sw.lets(ks));
        // the frame the chat opens is not the game's either
        assert!(!game_gets_keys(&Chat::Closed, true));
    }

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
        let all = |_: EndKey| true;
        assert_eq!(end_key(!c.took_keys(), all, true, true), None);
        // and with nothing of the screens' pressed (Enter alone), nothing happens
        let none = |_: EndKey| false;
        assert_eq!(end_key(true, none, true, true), None);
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
        let all = |_: EndKey| true;
        assert_eq!(end_key(!c.took_keys(), all, true, true), None);
    }

    #[test]
    fn with_the_chat_closed_the_screens_keys_work() {
        let mut input = None;
        let c = chat(&mut input, &ChatKeys::default());
        assert!(!c.took_keys());
        let key = |want: EndKey| move |k: EndKey| k == want;
        for k in [EndKey::Hide, EndKey::Lobby, EndKey::PlayAgain] {
            assert_eq!(end_key(true, key(k), true, true), Some(k));
        }
        // no report to hide, no playing again offered: those keys do nothing
        assert_eq!(end_key(true, key(EndKey::Hide), false, false), None);
        assert_eq!(end_key(true, key(EndKey::PlayAgain), false, false), None);
    }
}
