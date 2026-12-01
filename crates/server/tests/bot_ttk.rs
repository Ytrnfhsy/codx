//! How fast a bot kills: a player appears in front of a bot with an assault rifle (it
//! looks their way, nothing in between) and stands or runs from side to side, 15, 20 or
//! 40 m off. Measured from the moment they appear: when the bot takes them as its target,
//! its first shot, the kill, and how many of its first five shots hit. Twenty runs per
//! case, medians.
//!
//! `cargo test --release --test bot_ttk -- --ignored --nocapture` prints the table (the
//! same file runs on older versions to compare); `bot_skill.rs` holds the limits.

use glam::vec3;
use toon_server::config::ServerConfig;
use toon_server::game::Game;
use toon_shared::consts::TICK_DT;
use toon_shared::protocol::{MatchState, C2S};
use toon_shared::rng::Rng;
use toon_shared::weapons::DEFAULT_CLASSES;
use toon_shared::{Mode, Team};

/// One run: (noticed, first shot, killed; first five shots: fired, hit), seconds from the
/// player's appearing (None: not within 10 s).
pub struct Run {
    pub noticed: Option<f32>,
    pub first_shot: Option<f32>,
    pub killed: Option<f32>,
    pub first5: (u32, u32),
}

/// What the player does once shown.
#[derive(Clone, Copy, PartialEq)]
pub enum Does {
    Stands,
    Runs,
    /// Stands and fires (away from the bot): heard and seen at once.
    Shoots,
}

pub fn run(skill: f32, dist: f32, does: Does, seed: u64) -> Run {
    let running = does == Does::Runs;
    let cfg = ServerConfig {
        ready_check: false,
        bots: 2,
        bot_skill: skill,
        spawn_protection: 0.0,
        data_dir: std::env::temp_dir().join("tw-ttk").to_string_lossy().into(),
        ..Default::default()
    };
    let mut g = Game::new(cfg);
    g.rng = Rng::new(seed);
    g.play_on(toon_shared::maps::test_yard(), Mode::Tdm);
    let human = g
        .connect(
            "127.0.0.1:5000".parse().unwrap(),
            "Ціль",
            "",
            toon_shared::consts::PROTOCOL_VERSION,
        )
        .unwrap();
    g.handle(human, C2S::JoinTeam(Some(Team::Allies)));
    g.handle(human, C2S::SetLoadout(DEFAULT_CLASSES[0].1));
    // (bots join on the first ticks)
    for _ in 0..5 {
        g.tick(TICK_DT);
    }
    let bot = g.players.iter().flatten().find(|p| p.is_bot()).unwrap().id;
    // a clear lane: the north road and on through the middle
    let (bx, bz) = (0.0f32, 38.0f32);
    // `shown`: in front of the bot; else hidden away, still
    let hold = |g: &mut Game, t: f32, shown: bool| {
        if let Some(h) = g.pm(human) {
            if shown {
                let x = if running { (t * 1.6).sin() * 2.5 } else { 0.0 };
                let vx = if running { (t * 1.6).cos() * 4.0 } else { 0.0 };
                h.body.pos = vec3(bx + x, 0.0, bz - dist);
                h.body.vel = vec3(vx, 0.0, 0.0);
            } else {
                // inside the west warehouse, out of the bot's sight
                h.body.pos = vec3(-27.0, 0.0, 3.0);
                h.body.vel = glam::Vec3::ZERO;
                h.hp = 100.0;
            }
            h.protected_until = 0.0;
            if shown && does == Does::Shoots {
                h.last_shot = h.history.back().map_or(0.0, |e| e.t);
            }
        }
        if let Some(b) = g.pm(bot) {
            b.body.pos = vec3(bx, 0.0, bz);
            b.body.vel = glam::Vec3::ZERO;
            b.protected_until = 0.0;
            if let Some(m) = b.bot.as_mut() {
                m.skill_offset = 0.0;
            }
        }
    };
    // (until the match plays and a while on, the player is hidden)
    let mut warm = 0;
    for _ in 0..(30.0 / TICK_DT) as usize {
        hold(&mut g, 0.0, false);
        if let Some(b) = g.pm(bot) {
            b.yaw = 0.0;
            b.pitch = 0.0;
            let m4 = DEFAULT_CLASSES[0].1;
            b.loadout = m4;
            b.weapons[0].id = m4.primary;
            b.weapons[0].mag = 30;
            b.weapons[0].reserve = 900;
            b.slot = 0;
        }
        g.tick(TICK_DT);
        g.outbox.clear();
        g.shots.clear();
        if g.state == MatchState::Playing {
            warm += 1;
            if warm > 30 {
                break;
            }
        }
    }
    assert_eq!(g.state, MatchState::Playing);
    let (fired0, hit0) = {
        let b = g.p(bot).unwrap();
        (b.shots_fired, b.shots_hit)
    };
    let mut r = Run {
        noticed: None,
        first_shot: None,
        killed: None,
        first5: (0, 0),
    };
    if let Some(h) = g.pm(human) {
        h.hp = 100.0;
    }
    for k in 0..(10.0 / TICK_DT) as usize {
        let t = k as f32 * TICK_DT;
        hold(&mut g, t, true);
        g.tick(TICK_DT);
        g.outbox.clear();
        g.shots.clear();
        let now = t + TICK_DT;
        let b = g.p(bot).unwrap();
        if r.noticed.is_none() && b.bot.as_ref().and_then(|m| m.target()) == Some(human) {
            r.noticed = Some(now);
        }
        let fired = b.shots_fired - fired0;
        if r.first_shot.is_none() && fired > 0 {
            r.first_shot = Some(now);
        }
        if fired <= 5 {
            r.first5 = (fired, b.shots_hit - hit0);
        }
        let h = g.p(human).unwrap();
        if !h.alive || h.hp <= 0.0 {
            r.killed = Some(now);
            break;
        }
    }
    r
}

fn median(mut v: Vec<f32>) -> Option<f32> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f32::total_cmp);
    Some(v[v.len() / 2])
}

/// Medians over `n` runs: (noticed, first shot, killed, share of first five shots that
/// hit, runs with no kill within 10 s).
pub fn measure(skill: f32, dist: f32, does: Does, n: u64) -> (f32, f32, f32, f32, usize) {
    let runs: Vec<Run> = (0..n).map(|s| run(skill, dist, does, 100 + s)).collect();
    let pick = |f: &dyn Fn(&Run) -> Option<f32>| {
        median(runs.iter().filter_map(f).collect()).unwrap_or(f32::NAN)
    };
    let (f5, h5) = runs
        .iter()
        .fold((0, 0), |a, r| (a.0 + r.first5.0, a.1 + r.first5.1));
    (
        pick(&|r| r.noticed),
        pick(&|r| r.first_shot),
        pick(&|r| r.killed),
        h5 as f32 / f5.max(1) as f32,
        runs.iter().filter(|r| r.killed.is_none()).count(),
    )
}

#[test]
#[ignore]
fn print_the_table() {
    println!("| рівень | ціль | м | помітив | 1-й постріл | вбив | влучань з перших 5 | не вбив за 10 с |");
    println!("|---|---|---:|---:|---:|---:|---:|---:|");
    for (name, skill) in [
        ("легкий", 0.1),
        ("звичайний", 0.4),
        ("важкий", 0.7),
        ("ветеран", 1.0),
    ] {
        for does in [Does::Stands, Does::Runs, Does::Shoots] {
            for dist in [15.0, 20.0, 40.0] {
                let (n, f, k, a, miss) = measure(skill, dist, does, 20);
                println!(
                    "| {name} | {} | {dist:.0} | {n:.2} | {f:.2} | {k:.2} | {:.0}% | {miss} |",
                    match does {
                        Does::Stands => "стоїть",
                        Does::Runs => "біжить",
                        Does::Shoots => "стоїть і стріляє",
                    },
                    a * 100.0
                );
            }
        }
    }
}

#[test]
#[ignore]
fn print_around_normal() {
    println!("| рівень | ціль | м | помітив | 1-й постріл | вбив | влучань з перших 5 | не вбив за 10 с |");
    for skill in [0.3, 0.4, 0.5, 0.6] {
        for does in [Does::Stands, Does::Shoots] {
            let (n, f, k, a, miss) = measure(skill, 20.0, does, 20);
            println!(
                "| {skill} | {} | 20 | {n:.2} | {f:.2} | {k:.2} | {:.0}% | {miss} |",
                if does == Does::Shoots {
                    "стріляє"
                } else {
                    "стоїть"
                },
                a * 100.0
            );
        }
    }
}
