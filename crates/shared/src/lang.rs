//! The game's two languages. Every text the player sees is written in both, side by side,
//! at the place it is used: `t("Під'єднатися", "Connect")`, or `tr!` for formatted text.
//!
//! The current language is per thread: the game's main thread uses the player's choice,
//! while a server (even one hosted inside the game) builds each message in its
//! recipient's language with `with`.

use serde::{Deserialize, Serialize};
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    Uk,
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::Uk, Lang::En];

    /// The language's own name.
    pub fn name(self) -> &'static str {
        match self {
            Lang::Uk => "Українська",
            Lang::En => "English",
        }
    }

    /// Picks a language from a locale name such as "uk_UA.UTF-8" or "en-US".
    pub fn from_locale(locale: &str) -> Lang {
        let l = locale.to_lowercase();
        if l.starts_with("uk") {
            Lang::Uk
        } else {
            Lang::En
        }
    }
}

thread_local! {
    static CURRENT: Cell<Lang> = const { Cell::new(Lang::Uk) };
}

pub fn set(l: Lang) {
    CURRENT.with(|c| c.set(l));
}

pub fn get() -> Lang {
    CURRENT.with(|c| c.get())
}

pub fn en() -> bool {
    get() == Lang::En
}

/// Runs `f` with `l` as the current language.
pub fn with<R>(l: Lang, f: impl FnOnce() -> R) -> R {
    let old = get();
    set(l);
    let r = f();
    set(old);
    r
}

/// A text in both languages, for passing around before it is shown.
pub type Text = (&'static str, &'static str);

/// `Text` in the current language.
pub fn pick(x: Text) -> &'static str {
    t(x.0, x.1)
}

/// The text in the current language.
pub fn t(uk: &'static str, en: &'static str) -> &'static str {
    if self::en() {
        en
    } else {
        uk
    }
}

/// What the use key does, as its hint says it: "F — pick up AK", "F — open the door".
/// One table for every interaction (`interact::Kind::prompt`), the verb only.
pub mod prompt {
    use super::Text;

    pub const PICK_UP: Text = ("підібрати", "pick up");
    pub const SWAP: Text = ("замінити на", "swap for");
    pub const SEARCH_BOX: Text = ("обшукати ящик", "search the box");
    pub const OPEN_CRATE: Text = ("відкрити скидання", "open the drop");
    pub const OPEN_DOOR: Text = ("відчинити двері", "open the door");
    pub const SHUT_DOOR: Text = ("зачинити двері", "shut the door");
    pub const GET_IN: Text = ("сісти", "get in");
    pub const CHANGE_SEAT: Text = ("пересісти", "change seats");
    pub const REVIVE: Text = ("підняти", "revive");
    pub const TAKE_BOMB: Text = ("взяти бомбу", "take the bomb");
    pub const PLANT: Text = ("закласти бомбу", "plant the bomb");
    pub const DEFUSE: Text = ("знешкодити бомбу", "defuse the bomb");
    /// Before the verb of a held action: "hold F — revive".
    pub const HOLD: Text = ("утримуй", "hold");
}

/// The squad's notices and labels (`hud::allies`).
pub mod squad {
    use super::Text;

    /// "Taras is down — 45 m"
    pub const DOWN: Text = ("поранений", "is down");
    /// "Being picked up: Taras"
    pub const BEING_REVIVED_NOTICE: Text = ("Піднімають", "Being picked up");
    /// Under a downed squadmate's badge while somebody picks them up.
    pub const BEING_REVIVED: Text = ("піднімають", "being picked up");
    /// "Taras is lost"
    pub const LOST: Text = ("загинув", "is lost");
    /// In the squad list: knocked down, seconds left.
    pub const DOWN_SHORT: Text = ("ПОРАНЕНИЙ", "DOWN");
}

/// Why the server turned an interaction down (`interact::Refusal`).
pub mod refusal {
    use super::Text;

    pub const GONE: Text = ("Цього вже немає", "It is gone");
    pub const TOO_FAR: Text = ("Задалеко", "Too far");
    pub const BLOCKED: Text = ("Не дотягнутися", "Cannot reach it");
    pub const NOT_NOW: Text = ("Не зараз", "Not now");
    pub const WRONG_ACTION: Text = ("Утримуй клавішу", "Hold the key");
    pub const UNAVAILABLE: Text = ("Не вийшло", "Cannot do that");
}

/// `format!` in the current language: `tr!("{n} вбивств", "{n} kills")`.
#[macro_export]
macro_rules! tr {
    ($uk:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::lang::en() {
            format!($en $(, $arg)*)
        } else {
            format!($uk $(, $arg)*)
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_and_formats_per_thread() {
        let n = 3;
        assert_eq!(tr!("{n} вбивства", "{n} kills"), "3 вбивства");
        with(Lang::En, || {
            assert_eq!(tr!("{n} вбивства", "{n} kills"), "3 kills");
            assert_eq!(t("Так", "Yes"), "Yes");
            // another thread keeps its own language
            std::thread::spawn(|| assert_eq!(t("Так", "Yes"), "Так"))
                .join()
                .unwrap();
        });
        assert_eq!(t("Так", "Yes"), "Так");
        assert_eq!(Lang::from_locale("uk_UA.UTF-8"), Lang::Uk);
        assert_eq!(Lang::from_locale("en-US"), Lang::En);
        assert_eq!(Lang::from_locale("de_DE"), Lang::En);
    }
}
