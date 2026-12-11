//! How good the network is: in full under the scoreboard, a sign on the HUD when bad.

use super::*;
use crate::game::netq::NetFigures;

/// A share as a percentage with one decimal, written the language's way ("1,5" / "1.5").
fn pct(x: f32) -> String {
    let s = format!("{:.1}", x * 100.0);
    if toon_shared::lang::get() == toon_shared::lang::Lang::Uk {
        s.replace('.', ",")
    } else {
        s
    }
}

/// Metres with one decimal, written the language's way.
fn metres(m: f32) -> String {
    let s = format!("{m:.1}");
    if toon_shared::lang::get() == toon_shared::lang::Lang::Uk {
        s.replace('.', ",")
    } else {
        s
    }
}

/// The figures as a line: ping, losses each way, jitter, interpolation delay.
pub fn net_line(f: &NetFigures) -> String {
    tr!(
        "Твоя мережа: пінг {} мс · втрати ↓{}% ↑{}% · джитер {} мс · затримка показу {} мс",
        "Your network: ping {} ms · loss ↓{}% ↑{}% · jitter {} ms · display delay {} ms",
        (f.ping * 1000.0).round(),
        pct(f.down),
        pct(f.up),
        (f.jitter * 1000.0).round(),
        (f.interp * 1000.0).round()
    )
}

/// What is worst, in a few words (for the sign).
pub fn worst(f: &NetFigures) -> String {
    // each figure against its mark: the one furthest past it
    match f.worst() {
        0 => tr!("пінг {} мс", "ping {} ms", (f.ping * 1000.0).round()),
        1 => tr!("втрати ↓{}%", "loss ↓{}%", pct(f.down)),
        2 => tr!("втрати ↑{}%", "loss ↑{}%", pct(f.up)),
        _ => tr!("джитер {} мс", "jitter {} ms", (f.jitter * 1000.0).round()),
    }
}

impl GameClient {
    /// The full figures in a strip under a table that ends at `y`.
    pub(super) fn draw_net_line(&self, ui: &Ui, cx: f32, y: f32) {
        let s = net_line(&self.net_now);
        let w = ui.width(&s, 14, true) + 24.0;
        soft_rect(cx - w / 2.0, y, w, 26.0, Color::new(0.0, 0.0, 0.0, 0.55));
        let c = if self.net_now.bad() { BAD } else { MUTED };
        ui.centered(&s, cx, y + 18.0, 14, c);
        // the server putting us back shows as jerks: how often and why
        let n = &self.netstat;
        if n.corrections > 0 {
            let s = tr!(
                "Сервер повертав тебе: {} раз ({}) · найбільше {} м",
                "The server put you back: {} times ({}) · at most {} m",
                n.corrections,
                n.fixes_by_why(),
                metres(n.fix_most)
            );
            let w = ui.width(&s, 13, false) + 24.0;
            soft_rect(
                cx - w / 2.0,
                y + 28.0,
                w,
                22.0,
                Color::new(0.0, 0.0, 0.0, 0.55),
            );
            ui.centered(&s, cx, y + 44.0, 13, BAD);
        }
    }

    /// The network is bad: a sign at the top with what is worst.
    pub(super) fn draw_net_sign(&self, ui: &Ui, cx: f32, y: f32) {
        let s = tr!("Погана мережа: {}", "Bad network: {}", worst(&self.net_now));
        let tw = ui.width(&s, 15, true);
        let w = tw + 46.0;
        let x = cx - w / 2.0;
        soft_rect(x, y, w, 28.0, Color::new(0.0, 0.0, 0.0, 0.6));
        draw_rectangle_lines(x, y, w, 28.0, 2.0, with_alpha(BAD, 0.8));
        // signal bars, the last ones dim
        for k in 0..4 {
            let bh = 5.0 + k as f32 * 4.0;
            let c = if k < 2 { BAD } else { with_alpha(BAD, 0.25) };
            draw_rectangle(x + 10.0 + k as f32 * 6.0, y + 22.0 - bh, 4.0, bh, c);
        }
        ui.shadowed(&s, x + 38.0, y + 20.0, 15, BAD);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sign_names_what_is_furthest_past_its_mark() {
        let f = NetFigures {
            ping: 0.16,
            down: 0.05,
            up: 0.0,
            jitter: 0.01,
            interp: 0.1,
        };
        toon_shared::lang::with(toon_shared::lang::Lang::Uk, || {
            assert_eq!(worst(&f), "втрати ↓5,0%");
            assert!(net_line(&f).contains("пінг 160 мс"));
        });
        let f = NetFigures { jitter: 0.09, ..f };
        toon_shared::lang::with(toon_shared::lang::Lang::En, || {
            assert_eq!(worst(&f), "jitter 90 ms");
        });
    }
}
