//! How fast a bot kills, as a table (`common/ttk.rs` measures; `bot_skill.rs` holds the
//! limits): every difficulty, a player standing, running or shooting, 15, 20 and 40 m off,
//! on a good network and on Wi-Fi. Times are medians of twenty runs; the bot's reaction
//! and the kill count from when it noticed the player.
//!
//! `cargo test --release --test bot_ttk -- --ignored --nocapture`

mod common;
use common::ttk::*;

fn row(name: &str, does: Does, dist: f32, m: &Sum) {
    println!(
        "| {name} | {} | {dist:.0} | {:.2} | {:.2} | {:.2} | {:.2} | {:.0}% | {:.0}% | {} | {} |",
        match does {
            Does::Stands => "стоїть",
            Does::Runs => "біжить",
            Does::Shoots => "стоїть і стріляє",
        },
        m.noticed,
        m.reaction,
        m.kill,
        m.fastest,
        m.first5 * 100.0,
        m.all * 100.0,
        m.unseen,
        m.no_kill
    );
}

const HEAD: &str = "| рівень | ціль | м | помітив (від появи) | реакція (від «помітив») | \
                    вбив (від «помітив») | найшвидше | влучань з перших 5 | з усіх | не помітив | \
                    помітив, не вбив за 10 с |\n\
                    |---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|";

#[test]
#[ignore]
fn print_the_table() {
    for (net, lag) in [("добрий", GOOD), ("Wi-Fi", WIFI)] {
        println!(
            "\nмережа гравця: {net} (пінг {:.0} мс, інтерполяція {:.0} мс)\n{HEAD}",
            lag.0 * 1000.0,
            lag.1 * 1000.0
        );
        for (name, skill) in LEVELS {
            for does in [Does::Stands, Does::Runs, Does::Shoots] {
                for dist in [15.0, 20.0, 40.0] {
                    row(name, does, dist, &measure(skill, dist, does, lag, 20));
                }
            }
        }
    }
}

/// The few cases the targets are about, quickly (20 m, a good network).
#[test]
#[ignore]
fn print_targets() {
    println!("{HEAD}");
    for (name, skill) in LEVELS {
        for does in [Does::Stands, Does::Shoots] {
            row(name, does, 20.0, &measure(skill, 20.0, does, GOOD, 20));
        }
    }
}
