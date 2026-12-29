//! What a player has done over all their matches, kept on their own computer: experience
//! and rank, medals, records and the day's three challenges. It changes nothing in the
//! game: no server is told, and nothing is unlocked by it.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use toon_shared::lang::t;
use toon_shared::rng::Rng;
use toon_shared::tr;

/// Something done well in a match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Medal {
    FirstBlood,
    Triple,
    Rampage,
    Longshot,
    Revenge,
    OnTheEdge,
    Blade,
    Collateral,
    Streak5,
    Streak10,
    BossSlayer,
    Winner,
}

impl Medal {
    pub const ALL: [Medal; 12] = [
        Medal::FirstBlood,
        Medal::Triple,
        Medal::Rampage,
        Medal::Longshot,
        Medal::Revenge,
        Medal::OnTheEdge,
        Medal::Blade,
        Medal::Collateral,
        Medal::Streak5,
        Medal::Streak10,
        Medal::BossSlayer,
        Medal::Winner,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Medal::FirstBlood => t("Перша кров", "First blood"),
            Medal::Triple => t("Потрійне", "Triple kill"),
            Medal::Rampage => t("Шалений", "Rampage"),
            Medal::Longshot => t("Далекий постріл", "Longshot"),
            Medal::Revenge => t("Помста", "Revenge"),
            Medal::OnTheEdge => t("На волосині", "On the edge"),
            Medal::Blade => t("Клинок", "Blade"),
            Medal::Collateral => t("Одним махом", "Two at once"),
            Medal::Streak5 => t("Серія 5", "Streak of 5"),
            Medal::Streak10 => t("Нестримний: 10", "Unstoppable: 10"),
            Medal::BossSlayer => t("Гроза босів", "Boss slayer"),
            Medal::Winner => t("Переможець", "Winner"),
        }
    }

    /// Experience for it.
    pub fn xp(self) -> u32 {
        match self {
            Medal::Revenge | Medal::Blade | Medal::Longshot => 25,
            Medal::FirstBlood | Medal::Triple | Medal::OnTheEdge | Medal::Collateral => 50,
            Medal::Streak5 => 50,
            Medal::Rampage | Medal::Streak10 | Medal::BossSlayer => 100,
            Medal::Winner => 150,
        }
    }

    /// Its colour (the rarer, the warmer).
    pub fn rgb(self) -> [u8; 3] {
        match self.xp() {
            0..=25 => [126, 224, 208],
            26..=50 => [107, 184, 255],
            51..=100 => [229, 139, 255],
            _ => [255, 201, 74],
        }
    }
}

/// What a day's challenge counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Goal {
    Kills,
    Headshots,
    Knife,
    Longshots,
    Medals,
    Matches,
    /// The best wave reached in a siege that day.
    Wave,
    /// The furthest step in a gun game that day.
    Ladder,
    /// Points taken in Domination.
    Points,
}

impl Goal {
    const ALL: [Goal; 9] = [
        Goal::Kills,
        Goal::Headshots,
        Goal::Knife,
        Goal::Longshots,
        Goal::Medals,
        Goal::Matches,
        Goal::Wave,
        Goal::Ladder,
        Goal::Points,
    ];

    /// The best of the day counts, not the sum.
    fn is_best(self) -> bool {
        matches!(self, Goal::Wave | Goal::Ladder)
    }

    fn sizes(self) -> [u32; 3] {
        match self {
            Goal::Kills => [25, 40, 60],
            Goal::Headshots => [8, 12, 18],
            Goal::Knife => [2, 3, 5],
            Goal::Longshots => [2, 4, 6],
            Goal::Medals => [6, 10, 15],
            Goal::Matches => [2, 3, 4],
            Goal::Wave => [4, 5, 7],
            Goal::Ladder => [8, 11, 14],
            Goal::Points => [4, 6, 9],
        }
    }

    pub fn text(self, n: u32) -> String {
        match self {
            Goal::Kills => tr!("Знищ ворогів: {n}", "Kill {n} enemies"),
            Goal::Headshots => tr!("Влучань у голову: {n}", "{n} headshot kills"),
            Goal::Knife => tr!("Вбий ножем: {n}", "{n} knife kills"),
            Goal::Longshots => tr!("Далеких пострілів: {n}", "{n} longshots"),
            Goal::Medals => tr!("Здобудь медалей: {n}", "Earn {n} medals"),
            Goal::Matches => tr!("Дограй матчів: {n}", "Finish {n} matches"),
            Goal::Wave => tr!("Облога: дійди до хвилі {n}", "Siege: reach wave {n}"),
            Goal::Ladder => tr!("Гонка: дійди до сходинки {n}", "Gun Game: reach step {n}"),
            Goal::Points => tr!("Захопи точок: {n}", "Take {n} points"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Challenge {
    pub goal: Goal,
    pub need: u32,
    pub have: u32,
}

impl Challenge {
    pub fn done(&self) -> bool {
        self.have >= self.need
    }
}

/// Experience for a day's challenge, and for all three.
pub const CHALLENGE_XP: u32 = 250;
pub const ALL_THREE_XP: u32 = 500;
/// Experience for playing a match to its end.
const FINISH_XP: u32 = 100;

/// The three challenges of a day (days since 1970): the same for everybody.
pub fn challenges_of(day: u64) -> Vec<Challenge> {
    let mut rng = Rng::new(day.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x51E6E);
    let mut from = Goal::ALL.to_vec();
    (0..3)
        .map(|_| {
            let goal = from.remove(rng.below(from.len()));
            Challenge {
                goal,
                need: goal.sizes()[rng.below(3)],
                have: 0,
            }
        })
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub xp: u32,
    pub kills: u32,
    pub headshots: u32,
    pub matches: u32,
    pub wins: u32,
    /// Records: the furthest kill (m), the longest streak, the furthest siege wave and the
    /// squad's best score in one.
    pub longest: f32,
    pub streak: u32,
    pub wave: u16,
    pub siege_score: u32,
    pub medals: BTreeMap<Medal, u32>,
    pub day: u64,
    pub today: Vec<Challenge>,
    /// Days in a row with all three challenges done, and the last such day.
    pub days_row: u32,
    pub last_full: u64,
}

/// Something to show: a challenge done, a new rank.
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    Done(Goal, u32),
    AllThree(u32),
    Rank(u32),
}

/// Experience needed to go from rank `r` (from 1) to the next.
fn step(r: u32) -> u32 {
    300 + 150 * (r - 1).min(60)
}

pub const MOST_RANK: u32 = 100;

/// The rank for so much experience, how much of the next one is there, and how much it
/// takes.
pub fn rank(xp: u32) -> (u32, u32, u32) {
    let (mut r, mut left) = (1, xp);
    while r < MOST_RANK && left >= step(r) {
        left -= step(r);
        r += 1;
    }
    (r, left.min(step(r)), step(r))
}

pub fn rank_name(r: u32) -> &'static str {
    match r {
        0..=4 => t("Новобранець", "Recruit"),
        5..=9 => t("Солдат", "Private"),
        10..=14 => t("Капрал", "Corporal"),
        15..=19 => t("Сержант", "Sergeant"),
        20..=27 => t("Лейтенант", "Lieutenant"),
        28..=35 => t("Капітан", "Captain"),
        36..=45 => t("Майор", "Major"),
        46..=59 => t("Полковник", "Colonel"),
        60..=79 => t("Генерал", "General"),
        80..=99 => t("Маршал", "Marshal"),
        _ => t("Легенда", "Legend"),
    }
}

impl Progress {
    /// A new day: new challenges.
    pub fn new_day(&mut self, day: u64) {
        if self.day != day || self.today.len() != 3 {
            self.day = day;
            self.today = challenges_of(day);
            // (a day missed ends the row)
            if self.last_full + 1 < day {
                self.days_row = 0;
            }
        }
    }

    pub fn add_xp(&mut self, n: u32, notes: &mut Vec<Note>) {
        let was = rank(self.xp).0;
        self.xp = self.xp.saturating_add(n);
        let now = rank(self.xp).0;
        if now > was {
            notes.push(Note::Rank(now));
        }
    }

    pub fn count(&mut self, goal: Goal, n: u32, notes: &mut Vec<Note>) {
        let Some(c) = self.today.iter_mut().find(|c| c.goal == goal && !c.done()) else {
            return;
        };
        c.have = if goal.is_best() {
            c.have.max(n)
        } else {
            c.have + n
        };
        if !c.done() {
            return;
        }
        c.have = c.need;
        notes.push(Note::Done(c.goal, c.need));
        self.add_xp(CHALLENGE_XP, notes);
        if self.today.iter().all(Challenge::done) {
            self.days_row = if self.last_full + 1 == self.day {
                self.days_row + 1
            } else {
                1
            };
            self.last_full = self.day;
            // (every day of the row after the first adds a hundred, up to five)
            let xp = ALL_THREE_XP + 100 * (self.days_row - 1).min(5);
            notes.push(Note::AllThree(self.days_row));
            self.add_xp(xp, notes);
        }
    }

    pub fn medal(&mut self, m: Medal, notes: &mut Vec<Note>) {
        *self.medals.entry(m).or_default() += 1;
        self.add_xp(m.xp(), notes);
        self.count(Goal::Medals, 1, notes);
    }

    pub fn finish(&mut self, won: bool, notes: &mut Vec<Note>) {
        self.matches += 1;
        self.add_xp(FINISH_XP, notes);
        self.count(Goal::Matches, 1, notes);
        if won {
            self.wins += 1;
            self.medal(Medal::Winner, notes);
        }
    }
}

// ------------------------------------------------------------------- the kept one

static KEPT: OnceLock<Mutex<Progress>> = OnceLock::new();
/// (Measurements, screenshots) nothing is written back.
pub static READ_ONLY: AtomicBool = AtomicBool::new(false);

fn path() -> std::path::PathBuf {
    crate::settings::path().with_file_name("progress.json")
}

fn load() -> Progress {
    if cfg!(test) {
        return Progress::default();
    }
    let p = path();
    match std::fs::read_to_string(&p) {
        Ok(s) => serde_json::from_str(&s).unwrap_or_else(|_| {
            // (a file that cannot be read is put aside, not written over)
            let _ = std::fs::rename(&p, p.with_extension("json.bad"));
            Progress::default()
        }),
        Err(_) => Progress::default(),
    }
}

pub fn today() -> u64 {
    crate::settings::unix_now() / 86_400
}

/// The player's progress, today's challenges in it.
pub fn with<R>(f: impl FnOnce(&mut Progress) -> R) -> R {
    let m = KEPT.get_or_init(|| Mutex::new(load()));
    let mut p = m.lock().unwrap_or_else(|e| e.into_inner());
    p.new_day(today());
    f(&mut p)
}

/// Written at a match's end and on leaving one, not in the middle of a fight. A crash on
/// the way leaves the old file whole.
pub fn save() {
    if cfg!(test) || READ_ONLY.load(Ordering::Relaxed) {
        return;
    }
    let Ok(text) = with(|p| serde_json::to_string_pretty(p)) else {
        return;
    };
    let (p, tmp) = (path(), path().with_extension("json.new"));
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, &p);
    }
}

// ----------------------------------------------------------------------- one match

/// A kill as the feed tells it.
pub struct Kill<'a> {
    pub mine: bool,
    /// We are the one killed, and by whom (another player).
    pub me_by: Option<&'a str>,
    pub victim: &'a str,
    /// Nobody had been killed in the match before.
    pub first: bool,
    pub headshot: bool,
    pub knife: bool,
    pub gun: bool,
    pub dist: f32,
    pub boss: bool,
    /// Our health at that moment, 0..1.
    pub health: f32,
    pub now: f64,
}

/// What the current match has given so far, for the medals in it and its end.
#[derive(Default)]
pub struct MatchProgress {
    pub xp0: u32,
    pub medals: Vec<Medal>,
    /// To show, and since when (the first is on the screen).
    pub shown: Vec<(Toast, f64)>,
    any_kill: bool,
    rung: f64,
    nemesis: Option<String>,
    times: Vec<f64>,
    streak: u32,
    finished: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Toast {
    Medal(Medal),
    Note(Note),
}

/// How long one of them stays (s).
pub const TOAST: f64 = 2.2;
/// From here a gun's kill is a longshot (m).
const LONG: f32 = 35.0;

impl MatchProgress {
    pub fn new() -> Self {
        let mut m = MatchProgress::default();
        m.xp0 = with(|p| p.xp);
        m
    }

    pub fn notes(&mut self, notes: Vec<Note>, now: f64) {
        for n in notes {
            self.show(Toast::Note(n), now);
        }
    }

    fn show(&mut self, t: Toast, now: f64) {
        // (one after the other; a fight that gives more than can be read loses the oldest)
        if self.shown.len() >= 5 {
            self.shown.remove(1);
        }
        let at = self.shown.last().map_or(now, |l| (l.1 + TOAST).max(now));
        self.shown.push((t, at));
    }

    /// Takes off what has been shown; whether the next has just come up (its sound).
    pub fn tidy(&mut self, now: f64) -> bool {
        self.shown.retain(|s| now < s.1 + TOAST);
        match self.shown.first() {
            Some((_, at)) if now >= *at && *at != self.rung => {
                self.rung = *at;
                true
            }
            _ => false,
        }
    }

    pub fn kill(&mut self, k: &Kill) {
        let first = !std::mem::replace(&mut self.any_kill, true) && k.first;
        if let Some(by) = k.me_by {
            self.nemesis = Some(by.to_string());
        }
        if !k.mine {
            return;
        }
        let mut got = Vec::new();
        if first {
            got.push(Medal::FirstBlood);
        }
        if self.nemesis.as_deref() == Some(k.victim) {
            self.nemesis = None;
            got.push(Medal::Revenge);
        }
        if k.gun && k.dist >= LONG {
            got.push(Medal::Longshot);
        }
        if k.knife {
            got.push(Medal::Blade);
        }
        if k.health > 0.0 && k.health < 0.2 {
            got.push(Medal::OnTheEdge);
        }
        if k.boss {
            got.push(Medal::BossSlayer);
        }
        self.streak += 1;
        match self.streak {
            5 => got.push(Medal::Streak5),
            10 => got.push(Medal::Streak10),
            _ => {}
        }
        if self.times.last().is_some_and(|l| k.now - l < 0.08) {
            got.push(Medal::Collateral);
        }
        self.times.retain(|x| k.now - x < 4.0);
        self.times.push(k.now);
        match self.times.len() {
            3 => got.push(Medal::Triple),
            5 => got.push(Medal::Rampage),
            _ => {}
        }
        let streak = self.streak;
        let notes = with(|p| {
            let mut n = Vec::new();
            p.kills += 1;
            p.longest = p.longest.max(k.dist);
            p.streak = p.streak.max(streak);
            p.count(Goal::Kills, 1, &mut n);
            if k.headshot {
                p.headshots += 1;
                p.count(Goal::Headshots, 1, &mut n);
            }
            if k.knife {
                p.count(Goal::Knife, 1, &mut n);
            }
            if got.contains(&Medal::Longshot) {
                p.count(Goal::Longshots, 1, &mut n);
            }
            for m in &got {
                p.medal(*m, &mut n);
            }
            n
        });
        for m in got {
            self.medals.push(m);
            self.show(Toast::Medal(m), k.now);
        }
        self.notes(notes, k.now);
    }

    pub fn died(&mut self) {
        self.streak = 0;
        self.times.clear();
    }

    /// Score the server gave us is experience.
    pub fn score(&mut self, points: i32, now: f64) {
        let mut n = Vec::new();
        with(|p| p.add_xp(points.max(0) as u32, &mut n));
        self.notes(n, now);
    }

    pub fn goal(&mut self, g: Goal, k: u32, now: f64) {
        let mut n = Vec::new();
        with(|p| p.count(g, k, &mut n));
        self.notes(n, now);
    }

    /// (Siege) the wave being fought and the squad's score.
    pub fn siege(&mut self, wave: u16, score: u32, now: f64) {
        with(|p| {
            p.wave = p.wave.max(wave);
            p.siege_score = p.siege_score.max(score);
        });
        self.goal(Goal::Wave, wave as u32, now);
    }

    /// The match is over (once).
    pub fn finish(&mut self, won: bool, now: f64) {
        if std::mem::replace(&mut self.finished, true) {
            return;
        }
        let mut n = Vec::new();
        with(|p| p.finish(won, &mut n));
        if won {
            self.medals.push(Medal::Winner);
        }
        self.notes(n, now);
        save();
    }
}

/// Leaving in the middle of a match: what it gave so far is kept.
impl Drop for MatchProgress {
    fn drop(&mut self) {
        if !self.finished && self.xp0 != with(|p| p.xp) {
            save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_go_up_with_experience_and_stop_at_the_last() {
        assert_eq!(rank(0), (1, 0, 300));
        assert_eq!(rank(299).0, 1);
        assert_eq!(rank(300), (2, 0, 450));
        let mut last = 0;
        for xp in (0..2_000_000).step_by(5_000) {
            let (r, have, need) = rank(xp);
            assert!(r >= last && have <= need && r <= MOST_RANK);
            last = r;
        }
        assert_eq!(rank(u32::MAX).0, MOST_RANK);
    }

    #[test]
    fn a_days_challenges_are_three_different_ones_and_change() {
        for d in 20_000..20_400 {
            let c = challenges_of(d);
            assert_eq!(c.len(), 3);
            assert!(c[0].goal != c[1].goal && c[1].goal != c[2].goal && c[0].goal != c[2].goal);
            assert_eq!(c, challenges_of(d));
        }
        assert!((20_000..20_020).any(|d| challenges_of(d) != challenges_of(d + 1)));
    }

    #[test]
    fn challenges_are_paid_once_and_a_row_of_days_grows() {
        let mut p = Progress::default();
        for (k, day) in [100, 101, 102].into_iter().enumerate() {
            p.new_day(day);
            let mut notes = Vec::new();
            for c in p.today.clone() {
                p.count(c.goal, 1000, &mut notes);
                p.count(c.goal, 1000, &mut notes);
            }
            let done = notes.iter().filter(|n| matches!(n, Note::Done(..)));
            assert_eq!(done.count(), 3);
            assert!(notes.contains(&Note::AllThree(k as u32 + 1)));
        }
        p.new_day(104);
        assert_eq!(p.days_row, 0);
    }

    #[test]
    fn medals_of_a_fight() {
        let mut m = MatchProgress::default();
        let k = |now: f64, victim: &'static str, mine: bool| Kill {
            mine,
            me_by: (!mine).then_some("Ворог"),
            victim,
            first: true,
            headshot: false,
            knife: false,
            gun: true,
            dist: 10.0,
            boss: false,
            health: 1.0,
            now,
        };
        m.kill(&k(0.0, "я", false));
        m.died();
        m.kill(&k(10.0, "Ворог", true));
        assert_eq!(m.medals, vec![Medal::Revenge]);
        m.kill(&k(11.0, "Ворог", true));
        m.kill(&k(12.0, "інший", true));
        assert_eq!(m.medals, vec![Medal::Revenge, Medal::Triple]);
        // toasts follow one another
        assert!(m.shown.windows(2).all(|w| w[1].1 >= w[0].1 + TOAST));
        m.tidy(1000.0);
        assert!(m.shown.is_empty());
    }

    #[test]
    fn a_match_is_finished_once() {
        let mut m = MatchProgress::default();
        m.finish(true, 0.0);
        m.finish(true, 1.0);
        assert_eq!(m.medals, vec![Medal::Winner]);
    }

    #[test]
    fn progress_survives_the_file() {
        let mut p = Progress::default();
        p.new_day(20_000);
        p.medal(Medal::Blade, &mut Vec::new());
        let text = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<Progress>(&text).unwrap(), p);
        // a file of another version loses only what it does not know
        let old: Progress = serde_json::from_str(r#"{"xp": 70, "gone": 1}"#).unwrap();
        assert_eq!(old.xp, 70);
    }
}
