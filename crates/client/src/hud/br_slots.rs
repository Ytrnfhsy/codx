//! The battle royale's inventory as a grid of cells: what is worn and in hand on the left
//! (it takes no cells), the backpack's cells on the right, a stack of one kind in each,
//! how many are taken, and what lies on the ground near by and whether it fits.

use super::icons::{draw_icon, Icon};
use super::*;
use crate::inv_ui::{Drag, Dst, Fit, Menu, Picker, Src, Target, DOUBLE_CLICK};
use toon_shared::inventory::{
    armor_durability, helmet_durability, level_name, mod_name, port_name, ports, AmmoType, Bag,
    Throwables, MAX_LEVEL, MOD_COMPENSATOR, MOD_EXTMAG, MOD_GRIP, MOD_SUPPRESSOR, PORT_MAG,
    PORT_MUZZLE, PORT_SIGHT,
};
use toon_shared::protocol::{EntSnap, LootKind, C2S};

/// The grid: columns, a cell's side and the gap (at 1280 wide).
const COLS: usize = 7;
const CELL: f32 = 84.0;
const GAP: f32 = 8.0;
/// A gun's card (with its row of attachment cells), a cell in that row.
const GUN_H: f32 = 112.0;
const PORT_W: f32 = 60.0;
const PORT_H: f32 = 42.0;

/// A picture for a kind of thing in a cell, `sz` across, centred on (cx, cy).
fn draw_bag_icon(b: Bag, cx: f32, cy: f32, sz: f32) {
    let u = sz / 24.0;
    let brass = Color::from_rgba(230, 190, 90, 255);
    match b {
        Bag::Ammo(t) => {
            // cartridges: more and thinner for small calibres, a rocket for the RPG
            if t == AmmoType::Rocket {
                draw_triangle(
                    vec2(cx, cy - 11.0 * u),
                    vec2(cx - 4.0 * u, cy - 4.0 * u),
                    vec2(cx + 4.0 * u, cy - 4.0 * u),
                    Color::from_rgba(120, 140, 90, 255),
                );
                draw_rectangle(
                    cx - 3.0 * u,
                    cy - 4.0 * u,
                    6.0 * u,
                    13.0 * u,
                    Color::from_rgba(120, 140, 90, 255),
                );
                return;
            }
            let (n, w, h) = match t {
                AmmoType::Pistol | AmmoType::Smg => (3, 3.4, 10.0),
                AmmoType::Shotgun => (2, 6.0, 12.0),
                AmmoType::Sniper => (2, 4.0, 18.0),
                AmmoType::Bolt => (3, 1.6, 20.0),
                _ => (3, 3.6, 15.0),
            };
            let tip = if t == AmmoType::Shotgun {
                Color::from_rgba(200, 60, 50, 255)
            } else {
                Color::from_rgba(200, 120, 60, 255)
            };
            for i in 0..n {
                let x = cx + (i as f32 - (n - 1) as f32 / 2.0) * (w + 2.5) * u - w * u / 2.0;
                let y = cy - h * u / 2.0 + 2.0 * u;
                draw_rectangle(x, y, w * u, h * u, brass);
                draw_rectangle(x, y - 3.0 * u, w * u, 3.5 * u, tip);
            }
        }
        Bag::Medkit => draw_icon(Icon::Medkit, cx, cy, sz, Color::from_rgba(225, 70, 70, 255)),
        Bag::Bandage => {
            let c = Color::from_rgba(235, 215, 185, 255);
            draw_line(
                cx - 9.0 * u,
                cy + 6.0 * u,
                cx + 9.0 * u,
                cy - 6.0 * u,
                8.0 * u,
                c,
            );
            for k in [-1.0f32, 0.0, 1.0] {
                draw_circle(cx + k * 4.0 * u, cy - k * 2.7 * u, 0.9 * u, GRAY);
            }
        }
        Bag::Drink => {
            round_rect(
                cx - 5.0 * u,
                cy - 10.0 * u,
                10.0 * u,
                20.0 * u,
                2.0 * u,
                Color::from_rgba(70, 160, 240, 255),
            );
            draw_triangle(
                vec2(cx + 1.5 * u, cy - 6.0 * u),
                vec2(cx - 3.0 * u, cy + 1.0 * u),
                vec2(cx + 1.0 * u, cy + 1.0 * u),
                YELLOW,
            );
            draw_triangle(
                vec2(cx - 1.0 * u, cy + 1.0 * u),
                vec2(cx + 3.0 * u, cy + 0.5 * u),
                vec2(cx - 1.5 * u, cy + 7.0 * u),
                YELLOW,
            );
        }
        Bag::Frag => {
            draw_circle(
                cx,
                cy + 2.0 * u,
                8.0 * u,
                Color::from_rgba(80, 120, 60, 255),
            );
            draw_rectangle(cx - 2.5 * u, cy - 9.0 * u, 5.0 * u, 4.0 * u, GRAY);
            draw_circle_lines(cx + 5.0 * u, cy - 8.0 * u, 2.5 * u, 1.2 * u, LIGHTGRAY);
        }
        Bag::Molotov => {
            round_rect(
                cx - 5.0 * u,
                cy - 3.0 * u,
                10.0 * u,
                13.0 * u,
                3.0 * u,
                Color::from_rgba(120, 170, 90, 200),
            );
            draw_rectangle(
                cx - 2.0 * u,
                cy - 9.0 * u,
                4.0 * u,
                7.0 * u,
                Color::from_rgba(120, 170, 90, 200),
            );
            draw_circle(cx, cy - 11.0 * u, 2.5 * u, ORANGE);
        }
        Bag::Smoke | Bag::Flash => {
            let c = if b == Bag::Smoke {
                Color::from_rgba(160, 165, 175, 255)
            } else {
                Color::from_rgba(70, 80, 95, 255)
            };
            round_rect(cx - 5.0 * u, cy - 7.0 * u, 10.0 * u, 17.0 * u, 2.0 * u, c);
            draw_rectangle(cx - 5.0 * u, cy - 3.0 * u, 10.0 * u, 2.5 * u, WHITE);
            if b == Bag::Smoke {
                for (dx, dy) in [(-3.0f32, -10.0f32), (2.0, -12.0), (5.0, -9.0)] {
                    draw_circle(cx + dx * u, cy + dy * u, 3.0 * u, LIGHTGRAY);
                }
            } else {
                draw_rectangle(cx - 1.5 * u, cy - 10.0 * u, 3.0 * u, 3.0 * u, GRAY);
            }
        }
        Bag::Sight(l) => draw_icon(
            if l == 1 { Icon::RedDot } else { Icon::Scope },
            cx,
            cy,
            sz,
            Color::from_rgba(230, 230, 235, 255),
        ),
        Bag::Mod(k) => draw_mod_icon(k, cx, cy, sz, Color::from_rgba(150, 155, 165, 255)),
    }
}

/// An attachment of a kind (`MOD_*`): a long tube, a short slotted one, a curved
/// magazine, a grip.
fn draw_mod_icon(kind: u8, cx: f32, cy: f32, sz: f32, c: Color) {
    let u = sz / 24.0;
    match kind {
        MOD_SUPPRESSOR => {
            round_rect(cx - 11.0 * u, cy - 3.5 * u, 22.0 * u, 7.0 * u, 3.0 * u, c);
            draw_rectangle(cx - 11.0 * u, cy - 1.0 * u, 2.0 * u, 2.0 * u, BLACK);
        }
        MOD_COMPENSATOR => {
            round_rect(cx - 6.0 * u, cy - 3.5 * u, 12.0 * u, 7.0 * u, 1.5 * u, c);
            for i in 0..3 {
                draw_rectangle(
                    cx + (-4.0 + i as f32 * 3.0) * u,
                    cy - 3.5 * u,
                    1.2 * u,
                    3.0 * u,
                    BLACK,
                );
            }
        }
        MOD_EXTMAG => {
            // a magazine curving forward
            for i in 0..4 {
                let t = i as f32;
                draw_rectangle(
                    cx - 3.5 * u + t * 1.2 * u,
                    cy - 9.0 * u + t * 4.5 * u,
                    7.0 * u,
                    5.0 * u,
                    c,
                );
            }
        }
        MOD_GRIP => {
            draw_rectangle(cx - 8.0 * u, cy - 7.0 * u, 16.0 * u, 3.5 * u, c);
            round_rect(cx - 3.0 * u, cy - 5.0 * u, 6.0 * u, 14.0 * u, 2.0 * u, c);
        }
        _ => {
            round_rect(cx - 10.0 * u, cy - 3.0 * u, 20.0 * u, 6.0 * u, 2.0 * u, c);
        }
    }
}

/// An empty place on a gun: what goes there, as an outline's picture.
fn draw_port_icon(port: u8, cx: f32, cy: f32, sz: f32, c: Color) {
    match port {
        PORT_SIGHT => draw_icon(Icon::Scope, cx, cy, sz, c),
        PORT_MUZZLE => draw_mod_icon(MOD_SUPPRESSOR, cx, cy, sz, c),
        PORT_MAG => draw_mod_icon(MOD_EXTMAG, cx, cy, sz, c),
        _ => draw_mod_icon(MOD_GRIP, cx, cy, sz, c),
    }
}

/// A short name under an attachment's cell.
fn port_short(b: Bag) -> String {
    match b {
        Bag::Sight(l) => toon_shared::inventory::sight_short(l).into(),
        Bag::Mod(MOD_SUPPRESSOR) => t_("Глушник", "Suppr."),
        Bag::Mod(MOD_COMPENSATOR) => t_("Компенс.", "Comp."),
        Bag::Mod(MOD_EXTMAG) => t_("Магазин+", "Ext. mag"),
        Bag::Mod(MOD_GRIP) => t_("Руків'я", "Grip"),
        b => b.name(),
    }
}

/// A short name for a cell's foot.
fn short_name(b: Bag) -> String {
    match b {
        Bag::Ammo(t) => match t {
            AmmoType::Pistol => t_("9 мм", "9 mm"),
            AmmoType::Smg => t_("ПП", "SMG"),
            AmmoType::Rifle => "5,56".into(),
            AmmoType::Shotgun => t_("Дріб", "Shells"),
            AmmoType::Sniper => ".338".into(),
            AmmoType::Lmg => t_("Стрічка", "Belt"),
            AmmoType::Rocket => t_("Ракети", "Rockets"),
            AmmoType::Bolt => t_("Стріли", "Bolts"),
        },
        Bag::Sight(l) => toon_shared::inventory::sight_short(l).into(),
        Bag::Mod(k) => mod_name(k).into(),
        b => b.name(),
    }
}

fn t_(uk: &'static str, en: &'static str) -> String {
    t(uk, en).into()
}

/// What a thing on the ground is, as the backpack would hold it.
fn bag_of(kind: LootKind) -> Option<Bag> {
    Some(match kind {
        LootKind::Ammo(t) => Bag::Ammo(t),
        LootKind::Medkit => Bag::Medkit,
        LootKind::Bandages => Bag::Bandage,
        LootKind::Drink => Bag::Drink,
        LootKind::Frag => Bag::Frag,
        LootKind::Molotov => Bag::Molotov,
        LootKind::Smoke => Bag::Smoke,
        LootKind::Flash => Bag::Flash,
        LootKind::Sight(l) => Bag::Sight(l),
        LootKind::Mod(k) => Bag::Mod(k),
        _ => return None,
    })
}

/// What a choice in the right button's menu does.
#[derive(Clone)]
enum Act {
    Send(C2S),
    Pick(Bag, u16),
}

impl GameClient {
    fn thrown(&self) -> Throwables {
        Throwables {
            frags: self.grenades,
            smokes: self.smokes,
        }
    }

    /// The guns in the hand slots (None: none there).
    fn guns(&self) -> crate::inv_ui::Guns {
        let empty = self.br.as_ref().map_or(0b11, |b| b.empty);
        [0, 1].map(|k| (empty & (1 << k) == 0).then_some(self.weapons[k].0))
    }

    /// Cells taken and cells there are, in a battle royale.
    pub fn br_cells(&self) -> (u16, u16) {
        let Some(br) = &self.br else { return (0, 0) };
        let w = &self.tuning.br;
        (br.inv.used(w, self.thrown()), br.inv.cells(w))
    }

    /// The choices of the right button's menu for `target`.
    fn menu_items(&self, target: Target) -> Vec<(String, Color, Act)> {
        use toon_shared::protocol::{Item, ItemAction};
        let Some(br) = &self.br else {
            return Vec::new();
        };
        let inv = br.inv;
        let drop = |item: Item, n: u16| Act::Send(C2S::Item(ItemAction::Drop(item, n)));
        let mut v: Vec<(String, Color, Act)> = Vec::new();
        match target {
            Target::Cell(b, n) => {
                let all = inv.count(b, self.thrown());
                let item = crate::inv_ui::item_of(b);
                match b {
                    Bag::Medkit => {
                        v.push((t_("Використати", "Use"), TEXT, Act::Send(C2S::UseMedkit)))
                    }
                    Bag::Bandage => {
                        v.push((t_("Використати", "Use"), TEXT, Act::Send(C2S::UseBandage)))
                    }
                    Bag::Drink => {
                        v.push((t_("Використати", "Use"), TEXT, Act::Send(C2S::UseDrink)))
                    }
                    _ => {}
                }
                // a spare sight or attachment: onto a gun it fits
                for k in 0..2u8 {
                    let (wid, _, _) = self.weapons[k as usize];
                    if br.empty & (1 << k) != 0 {
                        continue;
                    }
                    let to = match b {
                        Bag::Sight(l) if toon_shared::inventory::sight_fits(l, wid) => {
                            Some(ItemAction::AttachSight { level: l, slot: k })
                        }
                        Bag::Mod(m) if toon_shared::inventory::mod_fits(m, wid) => {
                            Some(ItemAction::AttachMod { kind: m, slot: k })
                        }
                        _ => None,
                    };
                    if let Some(a) = to {
                        v.push((
                            tr!(
                                "На зброю {} ({})",
                                "Onto gun {} ({})",
                                k + 1,
                                wid.def().name()
                            ),
                            TEXT,
                            Act::Send(C2S::Item(a)),
                        ));
                    }
                }
                v.push((t_("Викинути 1", "Drop 1"), TEXT, drop(item, 1)));
                if n > 1 {
                    v.push((
                        tr!("Викинути половину ({})", "Drop half ({})", n / 2),
                        TEXT,
                        drop(item, n / 2),
                    ));
                }
                if all > 1 {
                    v.push((t_("Викинути N…", "Drop N…"), TEXT, Act::Pick(b, all)));
                }
                v.push((
                    tr!("Викинути все ({})", "Drop all ({})", all),
                    BAD,
                    drop(item, all),
                ));
            }
            Target::Gun(k) => {
                for (label, a) in crate::inv_ui::gun_menu(&inv, k) {
                    let c = if matches!(a, ItemAction::Drop(..)) {
                        BAD
                    } else {
                        TEXT
                    };
                    v.push((label.to_string(), c, Act::Send(C2S::Item(a))));
                }
            }
            Target::Port(k, port) => {
                for (label, a) in crate::inv_ui::port_menu(&inv, k, port, self.guns()) {
                    let c = if matches!(a, ItemAction::DropAttached { .. }) {
                        BAD
                    } else {
                        TEXT
                    };
                    v.push((label, c, Act::Send(C2S::Item(a))));
                }
            }
            Target::Wear(item) => {
                v.push((t_("Викинути", "Drop"), BAD, drop(item, 1)));
            }
        }
        v
    }

    /// The inventory: gear on the left, the backpack's grid on the right.
    pub(super) fn draw_slot_inventory(&mut self, ui: &mut Ui) {
        let Some(br) = self.br.clone() else {
            self.overlay = Overlay::None;
            return;
        };
        if !self.alive || br.in_plane {
            self.overlay = Overlay::None;
            return;
        }
        // Esc: first what is open on the screen, then the screen
        let esc = self.keys_free() && is_key_pressed(KeyCode::Escape);
        if esc && (self.inv_ui.pick.is_some() || self.inv_ui.menu.is_some()) {
            self.inv_ui.pick = None;
            self.inv_ui.menu = None;
        } else {
            let again =
                crate::binds::pressed(Action::Inventory) && self.now > self.inventory_opened;
            if esc || again && self.keys_free() {
                self.overlay = Overlay::None;
                self.inv_ui.menu = None;
                self.inv_ui.drag = None;
                self.inv_ui.pick = None;
                return;
            }
        }
        let inv = br.inv;
        let wt = self.tuning.br.clone();
        let thrown = self.thrown();
        let (w, h) = (screen_width(), screen_height());
        let (mx, my) = mouse_position();
        let inside =
            |x: f32, y: f32, w: f32, h: f32| mx >= x && mx < x + w && my >= y && my < y + h;
        let lmb = is_mouse_button_pressed(MouseButton::Left);
        let rmb = is_mouse_button_pressed(MouseButton::Right);
        let released = is_mouse_button_released(MouseButton::Left);
        // (a menu or the picker open: the screen under it does not take clicks)
        let modal = self.inv_ui.menu.is_some() || self.inv_ui.pick.is_some();
        let mut acts: Vec<Act> = Vec::new();

        soft_rect(0.0, 0.0, w, h, Color::new(0.0, 0.0, 0.0, 0.5));
        let grid_w = COLS as f32 * CELL + (COLS - 1) as f32 * GAP;
        let (pw, ph) = (24.0 + 290.0 + 24.0 + grid_w + 24.0, 600.0);
        let (x, y) = ((w - pw) / 2.0, ((h - ph) / 2.0).max(8.0));
        ui.panel(x, y, pw, ph);
        ui.bold(t("ІНВЕНТАР", "INVENTORY"), x + 24.0, y + 40.0, 26, ACCENT);
        let close = tr!(
            "{} / Esc — закрити",
            "{} / Esc — close",
            key(Action::Inventory)
        );
        let cw = ui.width(&close, 14, false);
        ui.text(&close, x + pw - 24.0 - cw, y + 36.0, 14, MUTED);

        // ---- the left: what is in hand and worn (no cells); the right button's menu on each
        let (lx, lw) = (x + 24.0, 290.0);
        let mut ly = y + 64.0;
        ui.text(
            t(
                "Спорядження  (не займає клітинок)",
                "Gear  (takes no cells)",
            ),
            lx,
            ly,
            14,
            MUTED,
        );
        ly += 12.0;
        let mut menu_for: Option<Target> = None;
        let guns = self.guns();
        let dragging = self.inv_ui.drag.filter(|d| d.moved);
        // what a press of the left button is on: a drag starts there, two make a double
        // click (what the place holds, for a drag: None when nothing can be dragged)
        let mut press: Option<(Src, Option<(Bag, u16)>)> = None;
        // the place on a gun under the mouse
        let mut port_hover: Option<(u8, u8, Option<Bag>)> = None;
        let card = |ui: &Ui,
                    ly: f32,
                    h: f32,
                    title: &str,
                    sub: &str,
                    sub_c: Color,
                    badge: Option<&str>| {
            let hot = !modal && inside(lx, ly, lw, h);
            soft_rect(
                lx,
                ly,
                lw,
                h,
                Color::new(0.0, 0.0, 0.0, if hot { 0.5 } else { 0.35 }),
            );
            let tx = if let Some(b) = badge {
                round_rect(lx + 10.0, ly + 13.0, 34.0, 36.0, 7.0, ACCENT);
                let bw = ui.width(b, 20, true);
                ui.bold(b, lx + 27.0 - bw / 2.0, ly + 39.0, 20, DARK_TEXT);
                lx + 56.0
            } else {
                lx + 14.0
            };
            ui.bold(
                &ui.fit(title, 18, true, lw - (tx - lx) - 10.0),
                tx,
                ly + 27.0,
                18,
                TEXT,
            );
            ui.text(
                &ui.fit(sub, 13, false, lw - (tx - lx) - 10.0),
                tx,
                ly + 49.0,
                13,
                sub_c,
            );
            hot
        };
        for k in 0..2usize {
            let (wid, mag, res) = self.weapons[k];
            let badge = Some(if k == 0 { "1" } else { "2" });
            if guns[k].is_none() {
                card(
                    ui,
                    ly,
                    GUN_H,
                    t("— порожньо —", "— empty —"),
                    "",
                    MUTED,
                    badge,
                );
                ly += GUN_H + 8.0;
                continue;
            }
            let hot = card(
                ui,
                ly,
                GUN_H,
                wid.def().name(),
                &format!("{mag} / {res}"),
                MUTED,
                badge,
            );
            // a cell for each place the gun has: what is on it, or what would go there
            let py = ly + 62.0;
            for (i, port) in ports(wid).into_iter().enumerate() {
                let px = lx + 12.0 + i as f32 * (PORT_W + 6.0);
                let on = inv.on_port(k, port);
                let over = !modal && inside(px, py, PORT_W, PORT_H);
                let fit =
                    dragging.map(|d| crate::inv_ui::port_fit(d.bag, d.src, k as u8, port, guns));
                let dim = fit == Some(Fit::Other);
                let from_here = dragging.is_some_and(|d| {
                    d.src
                        == (Src::Port {
                            slot: k as u8,
                            port,
                        })
                });
                soft_rect(
                    px,
                    py,
                    PORT_W,
                    PORT_H,
                    match fit {
                        Some(Fit::Yes) => Color::new(0.2, 0.6, 0.3, if over { 0.75 } else { 0.5 }),
                        Some(Fit::No) => Color::new(0.65, 0.18, 0.18, 0.5),
                        _ => Color::new(0.12, 0.14, 0.22, if on.is_some() { 0.95 } else { 0.6 }),
                    },
                );
                let edge = match fit {
                    Some(Fit::Yes) => Some((GOOD, 3.0)),
                    Some(Fit::No) => Some((BAD, 3.0)),
                    _ if over => Some((ACCENT, 2.0)),
                    _ if on.is_none() => {
                        Some((with_alpha(MUTED, if dim { 0.2 } else { 0.45 }), 1.0))
                    }
                    _ => None,
                };
                if let Some((c, th)) = edge {
                    draw_rectangle_lines(px, py, PORT_W, PORT_H, th, c);
                }
                let (icx, icy) = (px + PORT_W / 2.0, py + 16.0);
                let label = match on {
                    Some(b) if !from_here => {
                        draw_bag_icon(b, icx, icy, 22.0);
                        (port_short(b), TEXT)
                    }
                    _ => {
                        let a = if dim { 0.2 } else { 0.45 };
                        draw_port_icon(port, icx, icy, 20.0, with_alpha(MUTED, a));
                        (port_name(port).to_string(), with_alpha(MUTED, a + 0.2))
                    }
                };
                let name = ui.fit(&label.0, 10, false, PORT_W - 4.0);
                let nw = ui.width(&name, 10, false);
                ui.text(
                    &name,
                    px + (PORT_W - nw) / 2.0,
                    py + PORT_H - 5.0,
                    10,
                    label.1,
                );
                if over {
                    port_hover = Some((k as u8, port, on));
                    if let Some(b) = on {
                        press = Some((
                            Src::Port {
                                slot: k as u8,
                                port,
                            },
                            Some((b, 1)),
                        ));
                    }
                }
            }
            if hot && rmb {
                menu_for = Some(match port_hover {
                    Some((slot, port, Some(_))) => Target::Port(slot, port),
                    _ => Target::Gun(k as u8),
                });
            }
            ly += GUN_H + 8.0;
        }
        use toon_shared::protocol::Item;
        let gear: [(String, String, Color, Option<Item>); 3] = [
            if inv.armor > 0 {
                (
                    format!("{} {}", t("Бронежилет", "Vest"), level_name(inv.armor)),
                    tr!(
                        "{:.0}% · +{} клітинки",
                        "{:.0}% · +{} cells",
                        inv.armor_hp / armor_durability(inv.armor) * 100.0,
                        wt.vest_cells
                    ),
                    GOOD,
                    Some(Item::Armor),
                )
            } else {
                (
                    t_("Бронежилет: немає", "Vest: none"),
                    tr!("дав би +{} клітинки", "would give +{} cells", wt.vest_cells),
                    MUTED,
                    None,
                )
            },
            if inv.helmet > 0 {
                (
                    format!("{} {}", t("Шолом", "Helmet"), level_name(inv.helmet)),
                    format!(
                        "{:.0}%",
                        inv.helmet_hp / helmet_durability(inv.helmet) * 100.0
                    ),
                    MUTED,
                    Some(Item::Helmet),
                )
            } else {
                (
                    t_("Шолом: немає", "Helmet: none"),
                    String::new(),
                    MUTED,
                    None,
                )
            },
            if inv.backpack > 0 {
                (
                    format!("{} {}", t("Рюкзак", "Backpack"), level_name(inv.backpack)),
                    tr!(
                        "{} клітинок",
                        "{} cells",
                        wt.cells[inv.backpack.min(MAX_LEVEL) as usize]
                    ),
                    GOOD,
                    Some(Item::Backpack),
                )
            } else {
                (
                    t_("Рюкзак: немає", "Backpack: none"),
                    tr!("{} клітинок без нього", "{} cells without one", wt.cells[0]),
                    MUTED,
                    None,
                )
            },
        ];
        for (title, sub, c, item) in &gear {
            if card(ui, ly, 62.0, title, sub, *c, None) && rmb {
                if let Some(i) = item {
                    menu_for = Some(Target::Wear(*i));
                }
            }
            ly += 70.0;
        }
        for (i, line) in [
            t(
                "ПКМ — що зробити · тягни — перемістити",
                "RMB — what to do · drag — move",
            ),
            t(
                "Подвійний клік: у рюкзаку — викинути,",
                "Double click: in the backpack — drop,",
            ),
            t(
                "на обвісі — зняти, на землі — підняти",
                "on an attachment — off, on the ground — take",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            ui.text(
                line,
                lx,
                ly + 8.0 + i as f32 * 17.0,
                13,
                with_alpha(MUTED, 0.8),
            );
        }

        // ---- the right: the backpack's grid, in the player's order
        let gx = lx + lw + 24.0;
        let gy = y + 76.0;
        let cells = inv.cells(&wt) as usize;
        let most = (wt.cells[MAX_LEVEL as usize] + wt.vest_cells) as usize;
        let stacks = crate::inv_ui::arrange(&inv.stacks(&wt, thrown), &self.inv_ui.order);
        let head = match (inv.backpack, inv.armor > 0) {
            (0, false) => t_("Без рюкзака", "No backpack"),
            (0, true) => t_("Без рюкзака + бронежилет", "No backpack + vest"),
            (l, false) => format!("{} {}", t("Рюкзак", "Backpack"), level_name(l)),
            (l, true) => tr!(
                "Рюкзак {} + бронежилет",
                "Backpack {} + vest",
                level_name(l)
            ),
        };
        ui.text(&head, gx, y + 64.0, 14, MUTED);
        // putting the kinds back in their type order
        let (tbx, tbw) = (gx + grid_w - 150.0, 150.0);
        if !modal && ui.button2(t("Впорядкувати", "Tidy up"), tbx, y + 44.0, tbw, 26.0)
        {
            self.inv_ui.order.clear();
            self.inv_ui.order_changed = true;
        }
        let mut hover: Option<usize> = None;
        let rows = most.div_ceil(COLS);
        let cell_at = |i: usize| {
            (
                gx + (i % COLS) as f32 * (CELL + GAP),
                gy + (i / COLS) as f32 * (CELL + GAP),
            )
        };
        let grid_h = rows as f32 * (CELL + GAP) - GAP;
        // something off a gun or off the ground held over the backpack: it goes in
        let onto_bag = dragging.is_some_and(|d| !matches!(d.src, Src::Cell(_)))
            && inside(gx, gy, grid_w, grid_h);
        for i in 0..most {
            let (cx, cy) = cell_at(i);
            let over = !modal && inside(cx, cy, CELL, CELL);
            if i >= cells {
                // not there yet: what would open it
                soft_rect(cx, cy, CELL, CELL, Color::new(0.0, 0.0, 0.0, 0.45));
                let vest = if inv.armor > 0 {
                    wt.vest_cells as usize
                } else {
                    0
                };
                let need = (1..=MAX_LEVEL)
                    .find(|l| wt.cells[*l as usize] as usize + vest > i)
                    .map(|l| format!("{} {}", t("Рюкзак", "Backpack"), level_name(l)))
                    .unwrap_or_else(|| t_("Бронежилет", "Vest"));
                draw_icon(
                    Icon::Backpack,
                    cx + CELL / 2.0,
                    cy + 34.0,
                    22.0,
                    with_alpha(MUTED, 0.5),
                );
                let nw = ui.width(&need, 11, false);
                ui.text(
                    &need,
                    cx + (CELL - nw) / 2.0,
                    cy + CELL - 10.0,
                    11,
                    with_alpha(MUTED, 0.7),
                );
                continue;
            }
            let Some(&(b, n)) = stacks.get(i) else {
                soft_rect(cx, cy, CELL, CELL, Color::new(0.0, 0.0, 0.0, 0.25));
                let f = t("вільно", "free");
                let fw = ui.width(f, 12, false);
                ui.text(
                    f,
                    cx + (CELL - fw) / 2.0,
                    cy + CELL / 2.0 + 4.0,
                    12,
                    with_alpha(MUTED, 0.6),
                );
                continue;
            };
            if over {
                hover = Some(i);
            }
            let dragged = dragging.is_some_and(|d| d.src == Src::Cell(i as u16));
            let selected = self
                .inv_ui
                .menu
                .is_some_and(|m| m.target == Target::Cell(b, n));
            soft_rect(
                cx,
                cy,
                CELL,
                CELL,
                Color::new(0.12, 0.14, 0.22, if dragged { 0.5 } else { 0.95 }),
            );
            if over && !onto_bag || selected {
                draw_rectangle_lines(cx, cy, CELL, CELL, 3.0, ACCENT);
            }
            draw_bag_icon(b, cx + CELL / 2.0, cy + 36.0, 30.0);
            let num = format!("×{n}");
            let nw = ui.width(&num, 15, true);
            let full = n >= b.stack(&wt);
            ui.bold(
                &num,
                cx + CELL - nw - 6.0,
                cy + 18.0,
                15,
                if full { TEXT } else { ACCENT },
            );
            let s = b.stack(&wt);
            if s > 1 {
                draw_rectangle(
                    cx + 6.0,
                    cy + CELL - 24.0,
                    CELL - 12.0,
                    4.0,
                    Color::new(0.0, 0.0, 0.0, 0.5),
                );
                draw_rectangle(
                    cx + 6.0,
                    cy + CELL - 24.0,
                    (CELL - 12.0) * n as f32 / s as f32,
                    4.0,
                    ACCENT,
                );
            }
            let name = ui.fit(&short_name(b), 11, false, CELL - 10.0);
            ui.text(&name, cx + 5.0, cy + CELL - 6.0, 11, MUTED);
        }
        if onto_bag {
            draw_rectangle_lines(gx - 4.0, gy - 4.0, grid_w + 8.0, grid_h + 8.0, 3.0, GOOD);
        }
        if let Some(i) = hover {
            let (b, n) = stacks[i];
            press = Some((Src::Cell(i as u16), Some((b, n))));
            if rmb {
                menu_for = Some(Target::Cell(b, n));
            }
        }
        // how many are taken
        let used = inv.used(&wt, thrown) as usize;
        let by = gy + rows as f32 * (CELL + GAP) + 18.0;
        ui.bold(t("Зайнято", "Taken"), gx, by + 15.0, 16, TEXT);
        let seg_w = ((grid_w - 330.0) / most as f32).min(22.0);
        for i in 0..most {
            let c = if i < used.min(cells) {
                ACCENT
            } else if i < cells {
                Color::new(0.25, 0.28, 0.4, 1.0)
            } else {
                Color::new(0.12, 0.13, 0.19, 1.0)
            };
            round_rect(
                gx + 90.0 + i as f32 * (seg_w + 4.0),
                by,
                seg_w,
                20.0,
                4.0,
                c,
            );
        }
        let over_full = used > cells;
        ui.bold(
            &format!("{used} / {cells}"),
            gx + 90.0 + most as f32 * (seg_w + 4.0) + 12.0,
            by + 16.0,
            18,
            if over_full { BAD } else { TEXT },
        );
        if over_full {
            ui.text(
                t(
                    "Більше, ніж уміщується (бронежилет зламався): нічого не підняти",
                    "More than fits (the vest broke): nothing can be picked up",
                ),
                gx,
                by + 42.0,
                14,
                BAD,
            );
        }

        // ---- the ground near by: what lies there and whether it fits; drop onto it
        let (fx, fy, fw, fh) = (gx, y + ph - 130.0, grid_w, 110.0);
        let onto_ground = dragging.is_some_and(|d| !matches!(d.src, Src::Ground { .. }))
            && inside(fx, fy, fw, fh);
        if onto_ground {
            soft_rect(fx, fy, fw, fh, Color::new(1.0, 0.8, 0.3, 0.12));
        }
        draw_rectangle_lines(
            fx,
            fy,
            fw,
            fh,
            2.0,
            if onto_ground {
                ACCENT
            } else {
                with_alpha(MUTED, 0.6)
            },
        );
        ui.bold(
            t(
                "Земля поруч — тягни сюди, щоб викинути (з Shift — половину)",
                "The ground near by — drag here to drop (with Shift: half)",
            ),
            fx + 14.0,
            fy + 24.0,
            15,
            MUTED,
        );
        let me = self.body.pos;
        let mut near: Vec<(LootKind, u16, f32, u16)> = self
            .ents
            .iter()
            .filter_map(|e| match e {
                EntSnap::Loot {
                    id,
                    kind,
                    amount,
                    pos,
                } => {
                    let d = Vec3::from_array(*pos).distance(me);
                    (d < 4.0).then_some((*kind, *amount, d, *id))
                }
                _ => None,
            })
            .collect();
        near.sort_by(|a, b| a.2.total_cmp(&b.2));
        let col = (fw - 28.0) / 3.0;
        for (k, (kind, amount, _, ent)) in near.iter().take(3).enumerate() {
            let tx = fx + 14.0 + k as f32 * col;
            // each a thing to drag onto a gun or into the backpack, or to double click
            let (ix, iy, iw, ih) = (tx - 8.0, fy + 38.0, col - 6.0, 62.0);
            let src = Src::Ground { ent: *ent };
            let held = dragging.is_some_and(|d| d.src == src);
            if !modal && dragging.is_none() && inside(ix, iy, iw, ih) {
                soft_rect(ix, iy, iw, ih, Color::new(1.0, 1.0, 1.0, 0.06));
                draw_rectangle_lines(ix, iy, iw, ih, 2.0, ACCENT);
                press = Some((src, bag_of(*kind).map(|b| (b, *amount))));
            } else if held {
                soft_rect(ix, iy, iw, ih, Color::new(0.0, 0.0, 0.0, 0.25));
            }
            let label = match kind {
                LootKind::Armor(_) | LootKind::Helmet(_) | LootKind::Backpack(_) => kind.name(),
                _ if *amount > 1 => format!("{} ×{amount}", kind.name()),
                _ => kind.name(),
            };
            ui.bold(
                &ui.fit(&label, 15, true, col - 10.0),
                tx,
                fy + 58.0,
                15,
                TEXT,
            );
            let (hint, c) = match (*kind, bag_of(*kind)) {
                (LootKind::Backpack(l), _) if l > inv.backpack => (
                    tr!(
                        "+{} клітинки",
                        "+{} cells",
                        wt.cells[l.min(MAX_LEVEL) as usize]
                            - wt.cells[inv.backpack.min(MAX_LEVEL) as usize]
                    ),
                    GOOD,
                ),
                (LootKind::Armor(_), _) if inv.armor == 0 => {
                    (tr!("+{} клітинки", "+{} cells", wt.vest_cells), GOOD)
                }
                (_, Some(b)) => {
                    let room = inv.room(&wt, thrown, b);
                    if room == 0 {
                        (t_("немає місця", "no room"), BAD)
                    } else if room < *amount {
                        (tr!("влізе лише {room}", "only {room} fit"), ACCENT)
                    } else {
                        (t_("влізе", "fits"), GOOD)
                    }
                }
                _ => (String::new(), MUTED),
            };
            ui.text(&hint, tx, fy + 82.0, 14, c);
        }
        if near.is_empty() {
            ui.text(t("нічого", "nothing"), fx + 14.0, fy + 62.0, 14, MUTED);
        }

        // ---- a press: a drag begins (it moves once the mouse does), or a double click
        if lmb && !modal {
            if let Some((src, what)) = press {
                let now = self.now;
                let twice = self
                    .inv_ui
                    .last_click
                    .is_some_and(|(s, at)| s == src && now - at < DOUBLE_CLICK);
                if twice {
                    self.inv_ui.last_click = None;
                    self.inv_ui.drag = None;
                    if let Some(a) = crate::inv_ui::double_click(src, what) {
                        acts.push(Act::Send(C2S::Item(a)));
                    }
                } else {
                    self.inv_ui.last_click = Some((src, now));
                    self.inv_ui.drag = what.map(|(bag, n)| Drag {
                        src,
                        bag,
                        n,
                        from: (mx, my),
                        moved: false,
                        half: false,
                    });
                }
            }
        }

        // ---- dragging: a ghost under the cursor; let go on a gun's cell, in the
        // backpack, on the ground
        if let Some(d) = &mut self.inv_ui.drag {
            if !d.moved && (vec2(mx, my) - vec2(d.from.0, d.from.1)).length() > 6.0 {
                d.moved = true;
            }
            // (Shift held on the way counts: let go of both at once and it is still half)
            if is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift) {
                d.half = true;
            }
        }
        if let Some(d) = self.inv_ui.drag.filter(|d| d.moved) {
            // (beside the cursor, not over the place it is let go on)
            soft_rect(
                mx + 10.0,
                my + 6.0,
                48.0,
                48.0,
                Color::new(0.12, 0.14, 0.22, 0.85),
            );
            draw_bag_icon(d.bag, mx + 34.0, my + 30.0, 24.0);
            // over a gun's cell it does not fit: why not
            if let Some((slot, port, _)) = port_hover {
                if crate::inv_ui::port_fit(d.bag, d.src, slot, port, guns) == Fit::No {
                    let why = t("не підходить до цієї зброї", "does not fit this gun");
                    let ww = ui.width(why, 13, true);
                    soft_rect(
                        mx + 62.0,
                        my + 18.0,
                        ww + 12.0,
                        22.0,
                        Color::new(0.0, 0.0, 0.0, 0.8),
                    );
                    ui.bold(why, mx + 68.0, my + 34.0, 13, BAD);
                }
            }
        }
        if released {
            if let Some(d) = self.inv_ui.drag.take().filter(|d| d.moved) {
                let dst = if let Some((slot, port, _)) = port_hover {
                    Some(Dst::Port { slot, port })
                } else if onto_ground {
                    Some(Dst::Ground)
                } else if inside(gx, gy, grid_w, grid_h) {
                    Some(Dst::Backpack)
                } else {
                    None
                };
                if let Some(a) = dst.and_then(|dst| crate::inv_ui::drop_action(&d, dst, guns)) {
                    acts.push(Act::Send(C2S::Item(a)));
                } else if dst == Some(Dst::Backpack) && matches!(d.src, Src::Cell(_)) {
                    // a cell onto another: only the order of the kinds changes
                    if let Some(&(onto, _)) = (0..stacks.len())
                        .find(|i| {
                            let (cx, cy) = cell_at(*i);
                            inside(cx, cy, CELL, CELL)
                        })
                        .and_then(|i| stacks.get(i))
                    {
                        if crate::inv_ui::move_before(&mut self.inv_ui.order, d.bag, onto) {
                            self.inv_ui.order_changed = true;
                        }
                    }
                }
            }
        }

        // ---- the right button's menu
        if let Some(target) = menu_for.filter(|_| !modal) {
            self.inv_ui.menu = Some(Menu {
                target,
                x: mx,
                y: my,
            });
        } else if let Some(m) = self.inv_ui.menu {
            let items = self.menu_items(m.target);
            let mw = items
                .iter()
                .map(|i| ui.width(&i.0, 16, false))
                .fold(200.0, f32::max)
                + 28.0;
            let mh = 12.0 + items.len() as f32 * 32.0;
            let (ax, ay) = (m.x.min(w - mw - 4.0), m.y.min(h - mh - 4.0));
            round_rect(ax, ay, mw, mh, 8.0, Color::new(0.05, 0.06, 0.1, 0.97));
            let mut chosen = None;
            for (k, (label, c, act)) in items.iter().enumerate() {
                let iy = ay + 6.0 + k as f32 * 32.0;
                let hot = inside(ax, iy, mw, 32.0);
                if hot {
                    round_rect(
                        ax + 4.0,
                        iy,
                        mw - 8.0,
                        30.0,
                        6.0,
                        Color::new(0.25, 0.28, 0.4, 1.0),
                    );
                    if lmb {
                        chosen = Some(act.clone());
                    }
                }
                ui.text(label, ax + 14.0, iy + 21.0, 16, *c);
            }
            if let Some(a) = chosen {
                acts.push(a);
                self.inv_ui.menu = None;
            } else if (lmb || rmb) && !inside(ax, ay, mw, mh) {
                self.inv_ui.menu = None;
            }
        }

        // ---- "Drop N…": how many
        if let Some(mut p) = self.inv_ui.pick {
            let (bw, bh) = (360.0, 190.0);
            let (bx, byy) = ((w - bw) / 2.0, (h - bh) / 2.0);
            round_rect(bx, byy, bw, bh, 12.0, Color::new(0.05, 0.06, 0.1, 0.98));
            draw_rectangle_lines(bx, byy, bw, bh, 2.0, ACCENT);
            ui.bold(
                &tr!("Викинути: {}", "Drop: {}", p.bag.name()),
                bx + 18.0,
                byy + 32.0,
                17,
                ACCENT,
            );
            let num = format!("{} / {}", p.n, p.max);
            let nw = ui.width(&num, 26, true);
            ui.bold(&num, bx + (bw - nw) / 2.0, byy + 74.0, 26, TEXT);
            let step = |d: i32, p: &mut Picker| {
                p.n = (p.n as i32 + d).clamp(1, p.max as i32) as u16;
            };
            for (k, (label, d)) in [("−10", -10), ("−1", -1), ("+1", 1), ("+10", 10)]
                .into_iter()
                .enumerate()
            {
                let sx = bx
                    + 18.0
                    + if k < 2 {
                        k as f32 * 56.0
                    } else {
                        bw - 36.0 - (4 - k) as f32 * 56.0
                    };
                if ui.button2(label, sx, byy + 90.0, 50.0, 32.0) {
                    step(d, &mut p);
                }
            }
            let wheel = mouse_wheel().1;
            if wheel != 0.0 {
                step(wheel.signum() as i32, &mut p);
            }
            self.inv_ui.pick = Some(p);
            if ui.button2(
                t("Скасувати", "Cancel"),
                bx + 18.0,
                byy + bh - 50.0,
                150.0,
                34.0,
            ) {
                self.inv_ui.pick = None;
            }
            if ui.button2(
                t("Викинути", "Drop"),
                bx + bw - 168.0,
                byy + bh - 50.0,
                150.0,
                34.0,
            ) {
                acts.push(Act::Send(C2S::Item(
                    toon_shared::protocol::ItemAction::Drop(crate::inv_ui::item_of(p.bag), p.n),
                )));
                self.inv_ui.pick = None;
            }
        }

        // ---- the hint for the cell under the mouse
        if self.inv_ui.menu.is_none() && self.inv_ui.pick.is_none() && dragging.is_none() {
            if let Some(i) = hover {
                let (b, n) = stacks[i];
                let total = inv.count(b, thrown);
                let mut lines = vec![tr!(
                    "{n} / {} у клітинці",
                    "{n} / {} in the cell",
                    b.stack(&wt)
                )];
                if total > n {
                    lines[0] += &tr!(" · усього {total}", " · {total} in all");
                }
                if let Bag::Ammo(t) = b {
                    lines.push(tr!("для {}", "for {}", t.guns().join(", ")));
                }
                lines.push(t_(
                    "ПКМ — меню · тягни — перемістити або на землю",
                    "RMB — menu · drag — move it, or onto the ground",
                ));
                lines.push(t_(
                    "подвійний клік — викинути клітинку",
                    "double click — drop the cell",
                ));
                let title = b.name();
                let tw = lines
                    .iter()
                    .map(|l| ui.width(l, 13, false))
                    .fold(ui.width(&title, 16, true), f32::max)
                    + 28.0;
                let th = 34.0 + lines.len() as f32 * 20.0;
                let (tx, ty) = ((mx + 18.0).min(w - tw - 4.0), (my + 18.0).min(h - th - 4.0));
                round_rect(tx, ty, tw, th, 8.0, Color::new(0.05, 0.06, 0.1, 0.97));
                draw_rectangle_lines(tx, ty, tw, th, 2.0, ACCENT);
                ui.bold(&title, tx + 14.0, ty + 24.0, 16, ACCENT);
                for (k, l) in lines.iter().enumerate() {
                    ui.text(l, tx + 14.0, ty + 46.0 + k as f32 * 20.0, 13, MUTED);
                }
            }
        }

        // ---- a sight or attachment under the mouse: what it is, what to do with it
        if self.inv_ui.menu.is_none() && self.inv_ui.pick.is_none() && dragging.is_none() {
            if let Some((slot, port, on)) = port_hover {
                let (title, lines) = match on {
                    Some(b) => (
                        b.name(),
                        vec![
                            t_(
                                "тягни — у рюкзак, на іншу зброю або на землю",
                                "drag — into the backpack, onto the other gun or the ground",
                            ),
                            t_(
                                "подвійний клік — зняти в рюкзак · ПКМ — меню",
                                "double click — off, into the backpack · RMB — menu",
                            ),
                        ],
                    ),
                    None => (
                        format!("{}: {}", port_name(port), t("порожньо", "empty")),
                        vec![tr!(
                            "перетягни сюди з рюкзака або з землі (що підходить до {})",
                            "drag here from the backpack or the ground (what fits the {})",
                            self.weapons[slot as usize & 1].0.def().name()
                        )],
                    ),
                };
                let tw = lines
                    .iter()
                    .map(|l| ui.width(l, 13, false))
                    .fold(ui.width(&title, 16, true), f32::max)
                    + 28.0;
                let th = 34.0 + lines.len() as f32 * 20.0;
                let (tx, ty) = ((mx + 18.0).min(w - tw - 4.0), (my + 18.0).min(h - th - 4.0));
                round_rect(tx, ty, tw, th, 8.0, Color::new(0.05, 0.06, 0.1, 0.97));
                draw_rectangle_lines(tx, ty, tw, th, 2.0, ACCENT);
                ui.bold(&title, tx + 14.0, ty + 24.0, 16, ACCENT);
                for (k, l) in lines.iter().enumerate() {
                    ui.text(l, tx + 14.0, ty + 46.0 + k as f32 * 20.0, 13, MUTED);
                }
            }
        }

        // ---- what the server said (no room, does not fit…): over the screen, or it would
        // be lost under it
        if let Some((text, until, c)) = self.center.clone() {
            if self.now < until {
                let tw = ui.width(&text, 16, true) + 32.0;
                let (tx, ty) = (gx + (grid_w - tw) / 2.0, fy - 52.0);
                round_rect(tx, ty, tw, 34.0, 8.0, Color::new(0.05, 0.06, 0.1, 0.95));
                draw_rectangle_lines(tx, ty, tw, 34.0, 2.0, ACCENT);
                ui.bold(&text, tx + 16.0, ty + 23.0, 16, c);
            }
        }

        for a in acts {
            match a {
                Act::Send(m) => self.net.send(m),
                Act::Pick(b, max) => {
                    self.inv_ui.pick = Some(Picker {
                        bag: b,
                        n: (max / 2).max(1),
                        max,
                    })
                }
            }
        }
    }

    /// The backpack's cells next to the ammo, bottom right: taken of how many (red when
    /// none is free).
    pub(super) fn draw_cells_badge(&self, ui: &Ui, x: f32, y: f32) {
        let (used, cells) = self.br_cells();
        if cells == 0 {
            return;
        }
        let txt = format!("{used}/{cells}");
        let full = used >= cells;
        let tw = ui.width(&txt, 16, true);
        soft_rect(x, y, tw + 40.0, 28.0, Color::new(0.0, 0.0, 0.0, 0.5));
        draw_icon(
            Icon::Backpack,
            x + 14.0,
            y + 14.0,
            18.0,
            if full { BAD } else { ACCENT },
        );
        ui.bold(&txt, x + 28.0, y + 20.0, 16, if full { BAD } else { TEXT });
    }
}

/// Dark text on the yellow badge.
const DARK_TEXT: Color = Color::new(0.09, 0.11, 0.17, 1.0);
