//! Key bindings: every game action has two slots, each a keyboard key or a mouse button,
//! chosen by the player on the Controls page and saved with the settings.
//!
//! The game asks `binds::down(Action::Fire)` (or `pressed`, `released`) instead of looking
//! at a fixed key. Escape, Enter and Backspace stay fixed: they drive the menus.

use macroquad::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};
use toon_shared::lang::t;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Action {
    Forward,
    Back,
    Left,
    Right,
    Jump,
    Crouch,
    Prone,
    Sprint,
    Fire,
    Aim,
    Reload,
    Primary,
    Secondary,
    Grenade,
    Knife,
    Use,
    Killstreak,
    Scoreboard,
    ChatAll,
    ChatTeam,
    Class,
    Leave,
    /// Battle royale: use a medkit.
    Heal,
    Inventory,
    Ready,
    Bandage,
    Drink,
    /// Point out what the crosshair rests on to our side.
    Ping,
    /// In a car: to its seat 1 (the wheel) .. 4, if free.
    Seat1,
    Seat2,
    Seat3,
    Seat4,
    /// The results screens (out of a battle royale, a match's end): put the report away
    /// to watch on, go to the lobby, play again.
    ResultsHide,
    ResultsLobby,
    ResultsAgain,
    /// Put the weapon away (a quicker sprint) or draw it again.
    Holster,
    /// A rifle's or an SMG's fire mode: automatic, single shots (a burst, if it has one).
    FireMode,
}

impl Action {
    /// The keys to a car's seats, the driver's first.
    pub const SEATS: [Action; 4] = [Action::Seat1, Action::Seat2, Action::Seat3, Action::Seat4];

    pub const ALL: [Action; 37] = [
        Action::Forward,
        Action::Back,
        Action::Left,
        Action::Right,
        Action::Jump,
        Action::Crouch,
        Action::Prone,
        Action::Sprint,
        Action::Fire,
        Action::Aim,
        Action::Reload,
        Action::Primary,
        Action::Secondary,
        Action::Grenade,
        Action::Knife,
        Action::Use,
        Action::Killstreak,
        Action::Scoreboard,
        Action::ChatAll,
        Action::ChatTeam,
        Action::Class,
        Action::Leave,
        Action::Heal,
        Action::Inventory,
        Action::Ready,
        Action::Bandage,
        Action::Drink,
        Action::Ping,
        Action::Seat1,
        Action::Seat2,
        Action::Seat3,
        Action::Seat4,
        Action::ResultsHide,
        Action::ResultsLobby,
        Action::ResultsAgain,
        Action::Holster,
        Action::FireMode,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Action::Forward => t("Вперед", "Forward"),
            Action::Back => t("Назад", "Back"),
            Action::Left => t("Ліворуч", "Left"),
            Action::Right => t("Праворуч", "Right"),
            Action::Jump => t("Стрибок / вгору", "Jump / up"),
            Action::Crouch => t("Присісти", "Crouch"),
            Action::Prone => t("Лягти / вниз", "Prone / down"),
            Action::Sprint => t("Біг / дихання", "Sprint / breath"),
            Action::Fire => t("Вогонь", "Fire"),
            Action::Aim => t("Приціл", "Aim"),
            Action::Reload => t("Перезарядка", "Reload"),
            Action::Primary => t("Основна зброя", "Primary"),
            Action::Secondary => t("Додаткова зброя", "Secondary"),
            Action::Grenade => t(
                "Граната: натиснути — в руку, утримати — вибір",
                "Grenade: tap to hand, hold to pick",
            ),
            Action::Knife => t("Ніж", "Knife"),
            Action::Use => t("Дія (бомба, зброя, лут)", "Use (bomb, gun, loot)"),
            Action::Killstreak => t("Кілстрік", "Killstreak"),
            Action::Scoreboard => t("Рахунок", "Scoreboard"),
            Action::ChatAll => t("Чат: всім", "Chat: all"),
            Action::ChatTeam => t("Чат: команді", "Chat: team"),
            Action::Class => t("Спорядження", "Loadout"),
            Action::Leave => t("Вийти з техніки", "Leave vehicle"),
            Action::Heal => t("Аптечка", "Medkit"),
            Action::Inventory => t("Інвентар", "Inventory"),
            Action::Ready => t("Готовий до матчу", "Ready for the match"),
            Action::Bandage => t("Бинт", "Bandage"),
            Action::Drink => t("Енергетик", "Energy drink"),
            Action::Ping => t(
                "Позначка (двічі — «тут ворог»)",
                "Ping (twice: «enemy here»)",
            ),
            Action::Seat1 => t("У машині: за кермо", "In a car: the wheel"),
            Action::Seat2 => t("У машині: пасажир спереду", "In a car: front passenger"),
            Action::Seat3 => t(
                "У машині: пасажир ззаду ліворуч",
                "In a car: rear left passenger",
            ),
            Action::Seat4 => t(
                "У машині: пасажир ззаду праворуч",
                "In a car: rear right passenger",
            ),
            Action::ResultsHide => t(
                "Підсумок: сховати й дивитися далі",
                "Results: put away, watch on",
            ),
            Action::ResultsLobby => t("Підсумок: у лобі", "Results: to the lobby"),
            Action::ResultsAgain => t("Підсумок: грати знову", "Results: play again"),
            Action::Holster => t("Сховати / дістати зброю", "Put away / draw the weapon"),
            Action::FireMode => t(
                "Режим вогню (авто / один / черга)",
                "Fire mode (auto / single / burst)",
            ),
        }
    }

    /// The factory keys: (main, extra).
    fn defaults(self) -> [Bind; 2] {
        use KeyCode as K;
        let k = Bind::Key;
        match self {
            Action::Forward => [k(K::W), k(K::Up)],
            Action::Back => [k(K::S), k(K::Down)],
            Action::Left => [k(K::A), k(K::Left)],
            Action::Right => [k(K::D), k(K::Right)],
            Action::Jump => [k(K::Space), Bind::None],
            Action::Crouch => [k(K::C), Bind::None],
            Action::Prone => [k(K::LeftControl), k(K::Z)],
            Action::Sprint => [k(K::LeftShift), Bind::None],
            Action::Fire => [Bind::Mouse(0), Bind::None],
            Action::Aim => [Bind::Mouse(1), Bind::None],
            Action::Reload => [k(K::R), Bind::None],
            Action::Primary => [k(K::Key1), Bind::None],
            Action::Secondary => [k(K::Key2), Bind::None],
            Action::Grenade => [k(K::G), Bind::None],
            Action::Knife => [k(K::V), Bind::None],
            Action::Use => [k(K::F), Bind::None],
            Action::Killstreak => [k(K::Key5), k(K::Key4)],
            Action::Scoreboard => [k(K::Tab), Bind::None],
            Action::ChatAll => [k(K::T), Bind::None],
            Action::ChatTeam => [k(K::Y), Bind::None],
            Action::Class => [k(K::M), Bind::None],
            Action::Leave => [k(K::E), Bind::None],
            Action::Heal => [k(K::H), Bind::None],
            Action::Inventory => [k(K::I), Bind::None],
            Action::Ready => [k(K::F1), Bind::None],
            Action::Bandage => [k(K::B), Bind::None],
            Action::Drink => [k(K::N), Bind::None],
            Action::Ping => [Bind::Mouse(2), Bind::None],
            // (1 and 2 pick the gun, which passengers shoot; 4 and 5 the killstreak)
            Action::Seat1 => [k(K::Key6), Bind::None],
            Action::Seat2 => [k(K::Key7), Bind::None],
            Action::Seat3 => [k(K::Key8), Bind::None],
            Action::Seat4 => [k(K::Key9), Bind::None],
            // (letters bound to nothing else: Enter is the chat's)
            Action::ResultsHide => [k(K::K), Bind::None],
            Action::ResultsLobby => [k(K::L), Bind::None],
            Action::ResultsAgain => [k(K::P), Bind::None],
            Action::Holster => [k(K::Q), Bind::None],
            Action::FireMode => [k(K::X), Bind::None],
        }
    }
}

/// One slot: a key, a mouse button (0 left, 1 right, 2 middle) or nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bind {
    None,
    Key(KeyCode),
    Mouse(u8),
}

fn mouse(b: u8) -> MouseButton {
    match b {
        0 => MouseButton::Left,
        1 => MouseButton::Right,
        _ => MouseButton::Middle,
    }
}

impl Bind {
    fn down(self) -> bool {
        match self {
            Bind::None => false,
            Bind::Key(k) => is_key_down(k),
            Bind::Mouse(b) => is_mouse_button_down(mouse(b)),
        }
    }
    fn pressed(self) -> bool {
        match self {
            Bind::None => false,
            Bind::Key(k) => is_key_pressed(k),
            Bind::Mouse(b) => is_mouse_button_pressed(mouse(b)),
        }
    }

    /// How it reads on screen ("W", "Shift", "ЛКМ").
    pub fn label(self) -> String {
        match self {
            Bind::None => "—".into(),
            Bind::Mouse(0) => t("ЛКМ", "LMB").into(),
            Bind::Mouse(1) => t("ПКМ", "RMB").into(),
            Bind::Mouse(_) => t("СКМ", "MMB").into(),
            Bind::Key(k) => match k {
                KeyCode::Space => t("Пробіл", "Space").into(),
                KeyCode::LeftShift => "Shift".into(),
                KeyCode::RightShift => t("Пр. Shift", "R Shift").into(),
                KeyCode::LeftControl => "Ctrl".into(),
                KeyCode::RightControl => t("Пр. Ctrl", "R Ctrl").into(),
                KeyCode::LeftAlt => "Alt".into(),
                KeyCode::RightAlt => t("Пр. Alt", "R Alt").into(),
                KeyCode::Up => "↑".into(),
                KeyCode::Down => "↓".into(),
                KeyCode::Left => "←".into(),
                KeyCode::Right => "→".into(),
                KeyCode::CapsLock => "Caps".into(),
                other => {
                    let n = key_name(other);
                    n.strip_prefix("Key").unwrap_or(&n).to_string()
                }
            },
        }
    }

    /// Saved form: "W", "LeftShift", "Mouse0", "".
    fn save(self) -> String {
        match self {
            Bind::None => String::new(),
            Bind::Key(k) => key_name(k),
            Bind::Mouse(b) => format!("Mouse{b}"),
        }
    }
    fn load(s: &str) -> Bind {
        if s.is_empty() {
            return Bind::None;
        }
        if let Some(b) = s.strip_prefix("Mouse").and_then(|n| n.parse().ok()) {
            return Bind::Mouse(b);
        }
        KEYS.iter()
            .find(|k| key_name(**k) == s)
            .map(|k| Bind::Key(*k))
            .unwrap_or(Bind::None)
    }
}

fn key_name(k: KeyCode) -> String {
    format!("{k:?}")
}

/// Keys a player may bind (Escape, Enter and Backspace stay with the menus).
const KEYS: &[KeyCode] = {
    use KeyCode::*;
    &[
        A,
        B,
        C,
        D,
        E,
        F,
        G,
        H,
        I,
        J,
        K,
        L,
        M,
        N,
        O,
        P,
        Q,
        R,
        S,
        T,
        U,
        V,
        W,
        X,
        Y,
        Z,
        Key0,
        Key1,
        Key2,
        Key3,
        Key4,
        Key5,
        Key6,
        Key7,
        Key8,
        Key9,
        Space,
        Tab,
        LeftShift,
        RightShift,
        LeftControl,
        RightControl,
        LeftAlt,
        RightAlt,
        CapsLock,
        Up,
        Down,
        Left,
        Right,
        Insert,
        Delete,
        Home,
        End,
        PageUp,
        PageDown,
        F1,
        F2,
        F3,
        F4,
        F5,
        F6,
        F7,
        F8,
        F9,
        F10,
        F11,
        F12,
        Kp0,
        Kp1,
        Kp2,
        Kp3,
        Kp4,
        Kp5,
        Kp6,
        Kp7,
        Kp8,
        Kp9,
        KpAdd,
        KpSubtract,
        KpMultiply,
        KpDivide,
        KpDecimal,
        Apostrophe,
        Comma,
        Minus,
        Period,
        Slash,
        Semicolon,
        Equal,
        LeftBracket,
        Backslash,
        RightBracket,
        GraveAccent,
    ]
};

/// The player's bindings (saved as `{"Fire": ["Mouse0", ""], …}`; missing actions get
/// the factory keys).
#[derive(Clone, Debug, PartialEq)]
pub struct Binds {
    map: BTreeMap<Action, [Bind; 2]>,
}

impl Default for Binds {
    fn default() -> Self {
        Binds {
            map: Action::ALL.iter().map(|a| (*a, a.defaults())).collect(),
        }
    }
}

impl Serialize for Binds {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let m: BTreeMap<Action, [String; 2]> = self
            .map
            .iter()
            .map(|(a, b)| (*a, [b[0].save(), b[1].save()]))
            .collect();
        m.serialize(s)
    }
}

impl<'de> Deserialize<'de> for Binds {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        // unknown action names are skipped, missing ones keep their factory keys
        let raw: BTreeMap<String, [String; 2]> = BTreeMap::deserialize(d)?;
        let b = Binds::from_saved(&raw);
        if !b.1.is_empty() {
            if let Ok(mut n) = NEWS.lock() {
                *n = b.1;
            }
        }
        Ok(b.0)
    }
}

/// Actions new since the saved bindings were written, as they were loaded: each with the
/// action that already had its factory key (it is then left unbound), if any.
pub type News = Vec<(Action, Option<Action>)>;

/// What the last load of saved bindings found new (`take_news`).
static NEWS: Mutex<News> = Mutex::new(Vec::new());

/// Once: the new actions the saved bindings did not know, for a word to the player.
pub fn take_news() -> News {
    NEWS.lock()
        .map(|mut n| std::mem::take(&mut *n))
        .unwrap_or_default()
}

/// Whether loading found new actions (the settings are then written back at once, so the
/// word comes only once).
pub fn has_news() -> bool {
    NEWS.lock().is_ok_and(|n| !n.is_empty())
}

impl Binds {
    /// Bindings as saved (action name → two slots). An action the saved ones do not name
    /// gets its factory keys, unless another action took one of them already: that slot
    /// stays empty, and the action is told in the news (with who has its key).
    pub fn from_saved(raw: &BTreeMap<String, [String; 2]>) -> (Binds, News) {
        let mut b = Binds::default();
        let mut named = Vec::new();
        for (name, slots) in raw {
            if let Ok(a) = serde_json::from_value::<Action>(serde_json::Value::String(name.clone()))
            {
                b.map
                    .insert(a, [Bind::load(&slots[0]), Bind::load(&slots[1])]);
                named.push(a);
            }
        }
        let mut news = News::new();
        if named.is_empty() {
            return (b, news);
        }
        for a in Action::ALL {
            if named.contains(&a) {
                continue;
            }
            let mut taken_by = None;
            let mut slots = a.defaults();
            for s in slots.iter_mut() {
                if *s == Bind::None {
                    continue;
                }
                if let Some(other) = named.iter().find(|o| b.map[o].contains(s)) {
                    taken_by = Some(*other);
                    *s = Bind::None;
                }
            }
            b.map.insert(a, slots);
            news.push((a, taken_by));
        }
        (b, news)
    }

    pub fn get(&self, a: Action) -> [Bind; 2] {
        self.map.get(&a).copied().unwrap_or_else(|| a.defaults())
    }

    /// Puts `bind` into slot `slot` of `a`, taking it off any other action first.
    pub fn set(&mut self, a: Action, slot: usize, bind: Bind) {
        if bind != Bind::None {
            for v in self.map.values_mut() {
                for s in v.iter_mut() {
                    if *s == bind {
                        *s = Bind::None;
                    }
                }
            }
        }
        self.map.entry(a).or_insert_with(|| a.defaults())[slot.min(1)] = bind;
    }
}

fn current() -> &'static Mutex<Binds> {
    static B: OnceLock<Mutex<Binds>> = OnceLock::new();
    B.get_or_init(|| Mutex::new(Binds::default()))
}

/// Makes `b` the bindings the game reads from now on.
pub fn use_binds(b: &Binds) {
    if let Ok(mut c) = current().lock() {
        *c = b.clone();
    }
}

fn slots(a: Action) -> [Bind; 2] {
    current()
        .lock()
        .map(|b| b.get(a))
        .unwrap_or_else(|_| a.defaults())
}

/// The action's key or button is held (one the chat had is not, until let go).
pub fn down(a: Action) -> bool {
    raw_down(a) && lets(a)
}

/// It went down this frame.
pub fn pressed(a: Action) -> bool {
    (slots(a).iter().any(|b| b.pressed()) || fake_bits().1 & bit(a) != 0) && lets(a)
}

fn raw_down(a: Action) -> bool {
    slots(a).iter().any(|b| b.down()) || fake_bits().0 & bit(a) != 0
}

/// Keys the chat had and that are still held (`keys::Swallow`).
static SWALLOW: Mutex<crate::keys::Swallow> = Mutex::new(crate::keys::Swallow::new());

fn lets(a: Action) -> bool {
    SWALLOW.lock().map_or(true, |s| s.lets(bit(a)))
}

/// Once a frame, after the chat had its keys: keys let go are the game's again; while the
/// chat had the keyboard (`chat_had`), those held stay the chat's until let go.
pub fn frame_keys(chat_had: bool) {
    let held = Action::ALL
        .iter()
        .filter(|a| raw_down(**a))
        .fold(0, |m, a| m | bit(*a));
    if let Ok(mut s) = SWALLOW.lock() {
        s.frame(held);
        if chat_had {
            s.chat_had(held);
        }
    }
}

/// (Testing, `--auto-play`) actions held as if by hand: (held, went down this frame).
static FAKE: Mutex<(u64, u64)> = Mutex::new((0, 0));

fn bit(a: Action) -> u64 {
    1 << (a as u64)
}

fn fake_bits() -> (u64, u64) {
    FAKE.lock().map(|f| *f).unwrap_or((0, 0))
}

/// (Testing) for this frame, these actions are held as if by hand (those that were not
/// last frame went down now).
pub fn fake(held: &[Action]) {
    let now = held.iter().fold(0, |m, a| m | bit(*a));
    if let Ok(mut f) = FAKE.lock() {
        *f = (now, now & !f.0);
    }
}

/// Its main key as shown in hints ("F", "ЛКМ").
pub fn key(a: Action) -> String {
    let s = slots(a);
    if s[0] != Bind::None { s[0] } else { s[1] }.label()
}

/// While the Controls page waits for a key, the game and the menus ignore input.
static CAPTURING: Mutex<bool> = Mutex::new(false);

pub fn capturing() -> bool {
    CAPTURING.lock().map(|c| *c).unwrap_or(false)
}

fn set_capturing(v: bool) {
    if let Ok(mut c) = CAPTURING.lock() {
        *c = v;
    }
}

/// One row of the key table.
const ROW_H: f32 = 31.0;

/// A row of the table: smaller on a low window, so the page's buttons stay on it.
fn row_h() -> f32 {
    let rows = Action::ALL.len().div_ceil(2) as f32;
    ROW_H.min(((screen_height() - 190.0) / rows).max(24.0))
}

/// The Controls page's state: which slot waits for a key.
#[derive(Default)]
pub struct Editor {
    listening: Option<(Action, usize)>,
}

impl Editor {
    /// Draws the bindings in two columns at (x, y) across `w`. Click a slot, then press a
    /// key or a mouse button; Escape cancels, Backspace clears. Returns true when `b`
    /// changed.
    /// Height the key table takes (rows and the hint under them).
    pub fn height() -> f32 {
        Action::ALL.len().div_ceil(2) as f32 * row_h() + 30.0
    }

    pub fn draw(&mut self, ui: &mut crate::ui::Ui, b: &mut Binds, x: f32, y: f32, w: f32) -> bool {
        use crate::ui::*;
        let mut changed = false;
        // a click that binds a mouse button must not also press a slot
        let was_listening = self.listening.is_some();
        // a key or a button for the slot that is waiting
        if let Some((a, slot)) = self.listening {
            let got = if is_key_pressed(KeyCode::Escape) {
                Some(None)
            } else if is_key_pressed(KeyCode::Backspace) {
                Some(Some(Bind::None))
            } else if let Some(k) = get_last_key_pressed().filter(|k| KEYS.contains(k)) {
                Some(Some(Bind::Key(k)))
            } else if is_mouse_button_pressed(MouseButton::Left) {
                Some(Some(Bind::Mouse(0)))
            } else if is_mouse_button_pressed(MouseButton::Right) {
                Some(Some(Bind::Mouse(1)))
            } else if is_mouse_button_pressed(MouseButton::Middle) {
                Some(Some(Bind::Mouse(2)))
            } else {
                None
            };
            if let Some(r) = got {
                if let Some(bind) = r {
                    b.set(a, slot, bind);
                    changed = true;
                }
                self.listening = None;
            }
        }
        let rows = Action::ALL.len().div_ceil(2);
        let col_w = (w - 28.0) / 2.0;
        let slot_w = 78.0;
        for (i, a) in Action::ALL.iter().enumerate() {
            let (col, row) = (i / rows, i % rows);
            let cx = x + col as f32 * (col_w + 28.0);
            let cy = y + row as f32 * row_h();
            // the name in what is left of the row beside the two keys
            let room = col_w - 2.0 * (slot_w + 6.0) - 8.0;
            ui.text(
                &ui.fit(a.name(), 15, false, room),
                cx,
                cy + row_h() * 0.62,
                15,
                TEXT,
            );
            for slot in 0..2 {
                let bx = cx + col_w - (2 - slot) as f32 * (slot_w + 6.0);
                let waiting = self.listening == Some((*a, slot));
                let label = if waiting {
                    "…".to_string()
                } else {
                    b.get(*a)[slot].label()
                };
                // while a slot waits for a key, clicks go to it, not to other buttons
                let clicked = ui.button2(&label, bx, cy, slot_w, row_h() - 3.0) && !was_listening;
                if waiting {
                    draw_rectangle_lines(bx, cy, slot_w, row_h() - 3.0, 3.0, ACCENT);
                }
                if clicked {
                    self.listening = Some((*a, slot));
                }
            }
        }
        let hint = if self.listening.is_some() {
            t(
                "Натисни клавішу або кнопку миші · Esc — скасувати · Backspace — очистити",
                "Press a key or a mouse button · Esc — cancel · Backspace — clear",
            )
        } else {
            t(
                "Клацни клавішу, щоб змінити. У кожної дії дві клавіші.",
                "Click a key to change it. Every action has two.",
            )
        };
        ui.text(hint, x, y + rows as f32 * row_h() + 20.0, 14, MUTED);
        set_capturing(self.listening.is_some());
        changed
    }

    pub fn listening(&self) -> bool {
        self.listening.is_some()
    }

    /// Stops waiting (the page was closed).
    pub fn close(&mut self) {
        self.listening = None;
        set_capturing(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bindings saved before the holster and the fire mode: their keys are free (the old
    /// smoke on Q and the next throw on X are gone), so they get Q and X, and the player
    /// is told; one who had put the reload on X keeps it there, the fire mode stays
    /// unbound and the word says who has its key.
    #[test]
    fn new_actions_take_free_keys_and_leave_taken_ones_to_the_player() {
        let old = |reload: &str| -> BTreeMap<String, [String; 2]> {
            let mut m = BTreeMap::new();
            for a in Action::ALL {
                if matches!(a, Action::Holster | Action::FireMode) {
                    continue;
                }
                let d = a.defaults();
                m.insert(
                    serde_json::to_value(a)
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .to_string(),
                    [d[0].save(), d[1].save()],
                );
            }
            m.insert("Smoke".into(), ["Q".into(), "".into()]);
            m.insert("NextThrow".into(), ["X".into(), "".into()]);
            m.insert("Reload".into(), [reload.into(), "".into()]);
            m
        };
        let (b, news) = Binds::from_saved(&old("R"));
        assert_eq!(b.get(Action::Holster)[0], Bind::Key(KeyCode::Q));
        assert_eq!(b.get(Action::FireMode)[0], Bind::Key(KeyCode::X));
        assert_eq!(
            news,
            vec![(Action::Holster, None), (Action::FireMode, None)]
        );
        let (b, news) = Binds::from_saved(&old("X"));
        assert_eq!(b.get(Action::Reload)[0], Bind::Key(KeyCode::X));
        assert_eq!(b.get(Action::FireMode), [Bind::None, Bind::None]);
        assert_eq!(
            news,
            vec![
                (Action::Holster, None),
                (Action::FireMode, Some(Action::Reload))
            ]
        );
        // nothing saved yet: the factory keys, nothing to tell
        let (_, news) = Binds::from_saved(&BTreeMap::new());
        assert!(news.is_empty());
    }

    #[test]
    fn saves_and_loads_and_moves_a_key() {
        let mut b = Binds::default();
        // F to fire: it leaves "use"
        b.set(Action::Fire, 1, Bind::Key(KeyCode::F));
        assert_eq!(b.get(Action::Fire), [Bind::Mouse(0), Bind::Key(KeyCode::F)]);
        assert_eq!(b.get(Action::Use)[0], Bind::None);
        let json = serde_json::to_string(&b).unwrap();
        let back: Binds = serde_json::from_str(&json).unwrap();
        assert_eq!(back, b);
        // an old or partial file keeps the factory keys for what it lacks
        let partial: Binds =
            serde_json::from_str(r#"{"Jump": ["J", ""], "Nonsense": ["X", ""]}"#).unwrap();
        assert_eq!(partial.get(Action::Jump)[0], Bind::Key(KeyCode::J));
        assert_eq!(partial.get(Action::Fire)[0], Bind::Mouse(0));
        assert_eq!(Bind::Key(KeyCode::Key5).label(), "5");
    }
}
