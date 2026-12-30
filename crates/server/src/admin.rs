//! Admin commands — shared by the server console, the web panel and in-game `/rcon`.

use crate::game::Game;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use toon_shared::cars::CarKind;
use toon_shared::map::MapId;
use toon_shared::protocol::{Farewell, S2C};
use toon_shared::tr;
use toon_shared::tuning::{
    BotLevel, FieldInfo, GrenadeTuning, MoveTuning, StreakTuning, Tuning, WeaponStats,
};
use toon_shared::weapons::WeaponId;
use toon_shared::{Mode, Team};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ban {
    pub ip: String,
    pub name: String,
    pub reason: String,
}

#[derive(Default)]
pub struct Bans {
    pub list: Vec<Ban>,
    path: Option<PathBuf>,
}

impl Bans {
    pub fn load(dir: &str) -> Bans {
        let path = PathBuf::from(dir).join("bans.json");
        let list = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Bans {
            list,
            path: Some(path),
        }
    }
    pub fn save(&self) {
        if let Some(p) = &self.path {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Ok(t) = serde_json::to_string_pretty(&self.list) {
                if let Err(e) = std::fs::write(p, t) {
                    eprintln!("Не вдалося зберегти бани: {e}");
                }
            }
        }
    }
    pub fn find(&self, ip: &str) -> Option<&Ban> {
        self.list.iter().find(|b| b.ip == ip)
    }
}

pub const HELP: &str = "Команди:
  status                     — стан сервера і список гравців
  say <текст>                — повідомлення всім
  kick <id|ім'я> [причина]   — вигнати гравця
  ban <id|ім'я> [причина]    — заблокувати за IP
  public on|off              — показувати сервер у загальному каталозі гри
  banip <ip> [причина]       — заблокувати адресу (і вигнати всіх, хто з неї грає)
  unban <ip>                 — розблокувати
  banlist                    — список банів
  map <wreck|site|depot|market|cargo|island> [tdm|sab|br] — змінити карту (і режим)
  mode <tdm|sab|br>             — змінити режим на поточній карті
  nextmap                    — наступна карта з ротації
  rotation                   — показати ротацію
  restart                    — перезапустити матч
  endround                   — завершити матч зараз
  team <id|ім'я> <allies|axis|spec> — перевести гравця
  kill <id|ім'я>             — вбити гравця
  bots <n>                   — заповнювати ботами до n гравців (командні режими)
  brbots <n>                 — те саме для королівської битви
  zone next                  — зона королівської битви звужується зараз, за 15 с (швидко дійти до фіналу)
  givestreak <id|ім'я> <radar|airstrike|artillery|heli|fpv|bomber|nrk> — видати кілстрік
  boom <x> <y> <z> [радіус] | boom <гравець> [відстань] [радіус] — вибух (перевірити, як ламаються речі)
  givebomb <id|ім'я> — дати бомбу гравцю (Саботаж)
  give bomb [here|<id|ім'я>] — те саме; here — тому, хто ввів команду в грі
  drop [here|<id|ім'я>]      — скидання припасів приземлиться за 5 м перед гравцем (королівська битва)
  boom [метри | <x> <z>]     — вибух за N м (типово 8) перед тим, хто ввів команду, або в точці карти (руйнування)
  down <id|ім'я|mate> [here|<id|ім'я>] — збити гравця (бота із загону; mate — першого напарника) і покласти пораненим поруч
  bring <id|ім'я|mate> [метри] — поставити гравця (mate — свого напарника) за N м (типово 3) перед тим, хто ввів команду (мінус — позаду)
  bots passive on|off        — боти ходять, але не стріляють і не кидають гранат
  bots parade on|off         — ворожі боти рядами перед гравцем, нікого не чіпають (для замірів FPS)
  plant here                 — бомбу закладено на найближчій точці (Саботаж)
  give gun <зброя> [here|<id|ім'я>] — зброю в руки, з набоями (королівська битва: у вільну руку, якщо є)
  give sight <0..4> [here|<id|ім'я>] — приціл на зброю в руках (королівська битва)
  give loot <що> [скільки] [here|<id|ім'я>] — покласти лут під ноги (rifle, medkit, frag, backpack2, vest1, sight3, grip…)
  give take <що> [скільки] [here|<id|ім'я>] — те саме й одразу підібрати за звичайними правилами
  give car [jeep|boat] [here|<id|ім'я>] — джип (або човен на воді) за 6 м перед гравцем, носом туди ж (королівська битва)
  land [here|<id|ім'я>]      — на землю під собою (королівська битва: одразу з літака)
  goto <x> <z>               — на землю в точці карти (перевірити щось там)
  (кілька команд через ;)
  tune [movement|weapons|<зброя>]           — показати параметри руху/зброї
  tune <шлях> <значення>     — змінити: tune movement.sprint_speed 8; tune negev.rpm 850
  tune reset [movement|<зброя>|all]         — повернути заводські значення
  set <ключ> <значення>      — scorelimit, timelimit, siegelives, siegefoes (0 — як завжди), sabtime, rounds, bombtimer, planttime,
                               defusetime, ff, autobalance, maxplayers, brmaxplayers (королівська
                               битва), password, name, motd,
                               botskill (0..1 або easy/normal/hard/veteran), spawnprotect (секунди),
                               postmatch (5..90 с між матчами: підсумки й кращі моменти),
                               bleedtime, revivetime (с), revivehp — поранені в королівській битві
  profile on|off|reset       — заміри тіку: час кожної системи, трафік, пам'ять
  profile                    — звіт (p50/p99/max за весь час із profile on)
  save                       — зберегти налаштування у файл
  help                       — ця довідка";

/// `profile on|off|reset`, or the report so far. (The numbers are the server loop's own:
/// it runs this command too.)
fn profile(arg: Option<&str>) -> String {
    use toon_shared::prof;
    match arg {
        Some("on") => {
            prof::enable();
            prof::reset();
            "Заміри почато: profile — звіт".into()
        }
        Some("off") => {
            prof::disable();
            "Заміри зупинено (звіт лишився: profile)".into()
        }
        Some("reset") => {
            prof::reset();
            "Заміри почато наново".into()
        }
        Some(other) => format!("Невідомо: {other} (on, off, reset)"),
        None => {
            let (ticks, lines) = prof::lines();
            if ticks == 0 {
                return "Немає замірів: спершу profile on".into();
            }
            let mem = prof::resident_mb().map_or("—".into(), |m| format!("{m:.0} МБ"));
            format!(
                "Тіків: {ticks} ({:.0} с), пам'ять процесу: {mem}\n{}",
                ticks as f64 * toon_shared::consts::TICK_DT as f64,
                prof::table(&lines)
            )
        }
    }
}

/// The testing commands (`drop`, `down`, `give bomb`): `here`/`me` is the caller (in-game
/// `/rcon`), from the console a player's id or name. None: not one of them.
fn testing(g: &mut Game, caller: Option<u8>, line: &str) -> Option<String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let (cmd, rest) = words.split_first()?;
    let cmd = cmd.to_lowercase();
    // whom: `here`/`me` (or nothing) is the caller
    let who = |g: &Game, w: Option<&&str>| -> Result<u8, String> {
        match w.map(|w| w.to_lowercase()) {
            None => caller.ok_or_else(|| "Вкажи гравця (з консолі here не працює)".to_string()),
            Some(w) if w == "here" || w == "me" => {
                caller.ok_or_else(|| "here працює лише з гри (/rcon)".to_string())
            }
            Some(w) => find_player(g, &w).ok_or(format!("Гравця «{w}» не знайдено")),
        }
    };
    // a point `ahead` metres in front of a player, and where they look along the ground
    let ahead = |g: &Game, id: u8, m: f32| -> Option<glam::Vec3> {
        let p = g.p(id)?;
        let f = toon_shared::look_dir(p.yaw, 0.0);
        Some(p.body.pos + glam::vec3(f.x, 0.0, f.z).normalize_or_zero() * m)
    };
    let reply = match cmd.as_str() {
        "drop" => {
            if g.mode != Mode::Br || !g.br.running {
                return Some("Скидання є лише в раунді королівської битви".into());
            }
            let id = match who(g, rest.first()) {
                Ok(id) => id,
                Err(e) => return Some(e),
            };
            let Some(at) = ahead(g, id, 5.0) else {
                return Some("Гравця не знайдено".into());
            };
            let d = g.br_drop_at(at);
            format!("Скидання #{d} приземляється за 5 м перед гравцем")
        }
        "boom" => {
            let num = |k: usize| {
                rest.get(k)
                    .and_then(|v| v.parse::<f32>().ok())
                    .filter(|v| v.is_finite())
            };
            // `boom x z`: on the ground at that point; `boom [m]`: in front of the caller
            let at = if let (Some(x), Some(z)) = (num(0), num(1)) {
                let y = g.world.floor_below(glam::vec3(x, 500.0, z), 1000.0);
                let Some(y) = y else {
                    return Some("Там немає землі".into());
                };
                glam::vec3(x, y, z)
            } else {
                let id = match who(g, None) {
                    Ok(id) => id,
                    Err(e) => return Some(e),
                };
                match ahead(g, id, num(0).unwrap_or(8.0)) {
                    Some(at) => at,
                    None => return Some("Гравця не знайдено".into()),
                }
            };
            let at = at + glam::vec3(0.0, 0.5, 0.0);
            g.explode(
                at,
                6.0,
                0.0,
                caller,
                toon_shared::weapons::Cause::World,
                true,
            );
            format!("Вибух: {:.0} {:.0} {:.0}", at.x, at.y, at.z)
        }
        "down" => {
            if g.mode != Mode::Br || !g.br.running {
                return Some("Поранені є лише в раунді королівської битви".into());
            }
            let Some(target) = rest.first() else {
                return Some("Використання: down <id|ім'я> [here|<id|ім'я>]".into());
            };
            let near = match who(g, rest.get(1)) {
                Ok(id) => id,
                Err(e) => return Some(e),
            };
            let Some(v) = mate_or(g, near, target) else {
                return Some(format!("Гравця «{target}» не знайдено"));
            };
            // (still in the plane: out first)
            for id in [v, near] {
                if g.p(id).is_some_and(|p| p.in_plane) {
                    g.br_jump(id);
                }
            }
            let (Some(vp), Some(np)) = (g.p(v), g.p(near)) else {
                return Some("Гравця не знайдено".into());
            };
            if !vp.alive || vp.downed {
                return Some("Гравець має бути живим і на ногах".into());
            }
            if vp.squad == 0 || vp.squad != np.squad || v == near {
                return Some(
                    "Збити можна лише іншого гравця зі свого загону (запусти з --squad 2..4)"
                        .into(),
                );
            }
            // next to them, on the floor, and a hit too strong to stand
            let Some(at) = ahead(g, near, 1.5) else {
                return Some("Гравця не знайдено".into());
            };
            let floor = g
                .world
                .floor_below(at + glam::vec3(0.0, 1.0, 0.0), 10.0)
                .unwrap_or(at.y);
            if let Some(p) = g.pm(v) {
                p.body.pos = glam::vec3(at.x, floor, at.z);
                p.body.vel = glam::Vec3::ZERO;
                p.body.chute = toon_shared::physics::Chute::None;
                p.in_plane = false;
                p.protected_until = 0.0;
            }
            let hp = g.p(v).map_or(100.0, |p| p.hp);
            g.damage(
                v,
                None,
                hp + 1.0,
                toon_shared::weapons::Cause::Weapon(WeaponId::Uar15),
                false,
                at,
            );
            match g.p(v) {
                Some(p) if p.downed => format!("{} поранений поруч", p.name),
                _ => "Не вдалося збити (у загоні має стояти ще хтось)".into(),
            }
        }
        "bots"
            if rest
                .first()
                .is_some_and(|w| w.eq_ignore_ascii_case("parade")) =>
        {
            let on = match rest.get(1).map(|w| w.to_lowercase()).as_deref() {
                Some("on") => true,
                Some("off") => false,
                _ => return Some("Використання: bots parade on|off".into()),
            };
            // (and the others keep out of it)
            (g.bots_parade, g.bots_passive) = (on, on);
            // (whoever came in before the command stands somewhere else)
            let here: Vec<u8> = g
                .players
                .iter()
                .flatten()
                .filter(|p| on && !p.is_bot() && p.alive)
                .map(|p| p.id)
                .collect();
            for id in here {
                g.spawn_player(id, false);
            }
            if on {
                "Ворожі боти стоять рядами перед гравцем (для замірів)".into()
            } else {
                "Боти знову б'ються".into()
            }
        }
        "bots"
            if rest
                .first()
                .is_some_and(|w| w.eq_ignore_ascii_case("passive")) =>
        {
            g.bots_passive = match rest.get(1).map(|w| w.to_lowercase()).as_deref() {
                Some("on") => true,
                Some("off") => false,
                _ => return Some("Використання: bots passive on|off".into()),
            };
            if g.bots_passive {
                "Боти не стріляють і не кидають гранат".into()
            } else {
                "Боти знову б'ються".into()
            }
        }
        "bring" => {
            let Some(target) = rest.first() else {
                return Some("Використання: bring <id|ім'я|mate> [метри]".into());
            };
            let near = match who(g, None) {
                Ok(id) => id,
                Err(e) => return Some(e),
            };
            let v = mate_or(g, near, target);
            let Some(v) = v else {
                return Some(format!("Гравця «{target}» не знайдено"));
            };
            let m: f32 = rest.get(1).and_then(|s| s.parse().ok()).unwrap_or(3.0);
            if g.mode == Mode::Br && g.p(v).is_some_and(|p| p.in_plane) {
                g.br_jump(v);
            }
            // (a negative distance: behind)
            let m = m.clamp(-200.0, 200.0);
            let Some(at) = ahead(g, near, if m.abs() < 0.5 { 0.5 } else { m }) else {
                return Some("Гравця не знайдено".into());
            };
            let floor = g
                .world
                .floor_below(at + glam::vec3(0.0, 1.5, 0.0), 30.0)
                .unwrap_or(at.y);
            let Some(p) = g.pm(v) else {
                return Some("Гравця не знайдено".into());
            };
            p.body.pos = glam::vec3(at.x, floor, at.z);
            p.body.vel = glam::Vec3::ZERO;
            p.body.chute = toon_shared::physics::Chute::None;
            format!(
                "{} за {:.0} м {}",
                p.name,
                m.abs(),
                if m < 0.0 {
                    "позаду"
                } else {
                    "перед тобою"
                }
            )
        }
        "plant" if rest.first().is_none_or(|w| w.eq_ignore_ascii_case("here")) => {
            if g.mode != Mode::Sab {
                return Some("Бомба є лише в режимі Саботаж".into());
            }
            let near = match who(g, None) {
                Ok(id) => id,
                Err(e) => return Some(e),
            };
            let Some(at) = g.p(near).map(|p| p.body.pos) else {
                return Some("Гравця не знайдено".into());
            };
            // the nearest site; planted by the other side
            let site = if g.map.sites[0].distance(at) <= g.map.sites[1].distance(at) {
                Team::Allies
            } else {
                Team::Axis
            };
            g.sab.carrier = None;
            g.sab.plant = None;
            g.sab.defuse = None;
            g.sab.owner = Some(site.enemy());
            g.sab.planted_at = Some(site);
            g.sab.pos = g.map.sites[site.index()];
            g.sab.explode_at = g.time + g.cfg.sab.bomb_timer as f64;
            g.say(crate::game::Dest::All, || S2C::BombEvent {
                text: toon_shared::lang::t("Бомбу закладено!", "The bomb is planted!").into(),
            });
            format!(
                "Бомбу закладено на точці {} ({:.0} м)",
                if site == Team::Allies { "A" } else { "B" },
                g.sab.pos.distance(at)
            )
        }
        // (battle royale) a gun in the hand in use, with rounds; a sight on it
        "give" if rest.first().is_some_and(|w| w.eq_ignore_ascii_case("gun")) => {
            let Some(key) = rest.get(1) else {
                return Some("Використання: give gun <зброя> [here|<id|ім'я>]".into());
            };
            let Some(w) = WeaponId::all().find(|w| w.key() == key.to_lowercase()) else {
                return Some(format!("Немає зброї «{key}»"));
            };
            let id = match who(g, rest.get(2)) {
                Ok(id) => id,
                Err(e) => return Some(e),
            };
            let mag = g.tuning.weapon(w).mag;
            let br = g.mode == Mode::Br;
            let Some(p) = g.pm(id) else {
                return Some("Гравця не знайдено".into());
            };
            // (battle royale: into the free hand if there is one, as a gun picked up)
            if br && !p.is_empty(p.slot as usize & 1) && p.is_empty(1 - (p.slot as usize & 1)) {
                p.slot = 1 - (p.slot & 1);
            }
            let slot = p.slot as usize & 1;
            *p.weapon_mut() = crate::game::WState {
                id: w,
                mag,
                reserve: mag * 4,
            };
            if br {
                p.empty &= !(1 << slot);
                // (an admin's: whatever it weighs)
                p.inv.ammo[toon_shared::inventory::AmmoType::of(w).index()] += mag * 4;
                p.br_refresh_reserve();
            }
            format!("{} у руках", w.def().name())
        }
        "give"
            if rest
                .first()
                .is_some_and(|w| w.eq_ignore_ascii_case("sight")) =>
        {
            let Some(level) = rest.get(1).and_then(|l| l.parse::<u8>().ok()) else {
                return Some("Використання: give sight <0..4> [here|<id|ім'я>]".into());
            };
            if g.mode != Mode::Br {
                return Some("Приціли є лише в королівській битві".into());
            }
            let id = match who(g, rest.get(2)) {
                Ok(id) => id,
                Err(e) => return Some(e),
            };
            let Some(p) = g.pm(id) else {
                return Some("Гравця не знайдено".into());
            };
            let slot = p.slot as usize & 1;
            if !toon_shared::inventory::sight_fits(level, p.weapon().id) {
                return Some("Цей приціл на цю зброю не ставиться".into());
            }
            p.inv.sights[slot] = level;
            toon_shared::inventory::sight_name(level).into()
        }
        // on the ground below, on a walkable spot (out of the plane first)
        "land" | "goto" => {
            // goto: on the ground at a point of the map (x z), for trying things out there
            let point = if cmd == "goto" {
                match (
                    rest.first().and_then(|v| v.parse::<f32>().ok()),
                    rest.get(1).and_then(|v| v.parse::<f32>().ok()),
                ) {
                    (Some(x), Some(z)) if x.is_finite() && z.is_finite() => Some((x, z)),
                    _ => return Some("Використання: goto <x> <z>".into()),
                }
            } else {
                None
            };
            let id = match who(g, if point.is_some() { None } else { rest.first() }) {
                Ok(id) => id,
                Err(e) => return Some(e),
            };
            if g.p(id).is_some_and(|p| p.in_plane) {
                g.br_jump(id);
            }
            let Some(at) = g.p(id).map(|p| p.body.pos) else {
                return Some("Гравця не знайдено".into());
            };
            let at = point.map_or(at, |(x, z)| glam::vec3(x, at.y, z));
            // the nearest dry walkable spot: rings round us, 20 m apart
            let dry = |g: &Game, p: glam::Vec3| {
                g.world
                    .terrain
                    .as_ref()
                    .is_none_or(|t| t.height(p.x, p.z) > t.water + 0.5)
            };
            let spot = (0..12)
                .flat_map(|ring| {
                    let n = (ring * 6).max(1);
                    (0..n).map(move |k| {
                        let a = k as f32 / n as f32 * std::f32::consts::TAU;
                        glam::vec3(
                            at.x + a.cos() * ring as f32 * 20.0,
                            400.0,
                            at.z + a.sin() * ring as f32 * 20.0,
                        )
                    })
                })
                .filter_map(|q| g.nav.snap(q))
                .find(|p| dry(g, *p));
            let Some(spot) = spot else {
                return Some("Ніде стати".into());
            };
            if let Some(p) = g.pm(id) {
                p.body.pos = spot;
                p.body.vel = glam::Vec3::ZERO;
                p.body.chute = toon_shared::physics::Chute::None;
            }
            format!("На землі ({:.0}, {:.0})", spot.x, spot.z)
        }
        // battle royale supplies at a player's feet (to try picking things up)
        "give"
            if rest.first().is_some_and(|w| {
                w.eq_ignore_ascii_case("loot") || w.eq_ignore_ascii_case("take")
            }) =>
        {
            let take = rest[0].eq_ignore_ascii_case("take");
            use toon_shared::inventory::AmmoType;
            use toon_shared::protocol::LootKind;
            if g.mode != Mode::Br {
                return Some("Лут є лише в королівській битві".into());
            }
            let usage = "Використання: give loot <pistol|smg|rifle|shotgun|sniper|lmg|rocket|bolt|medkit|bandages|drink|frag|smoke|molotov|flash|backpack1..3|vest1..3|helmet1..3|sight1..4|suppressor|compensator|extmag|grip> [скільки] [here|<id|ім'я>]";
            let Some(what) = rest.get(1).map(|w| w.to_lowercase()) else {
                return Some(usage.into());
            };
            let level = |p: &str| {
                what.strip_prefix(p)
                    .and_then(|l| l.parse::<u8>().ok())
                    .filter(|l| (1..=4).contains(l))
            };
            let ammo = AmmoType::ALL
                .into_iter()
                .find(|t| format!("{t:?}").to_lowercase() == what);
            let kind = match what.as_str() {
                _ if ammo.is_some() => LootKind::Ammo(ammo.unwrap()),
                "medkit" => LootKind::Medkit,
                "bandages" => LootKind::Bandages,
                "drink" => LootKind::Drink,
                "frag" => LootKind::Frag,
                "smoke" => LootKind::Smoke,
                "molotov" => LootKind::Molotov,
                "flash" => LootKind::Flash,
                "suppressor" => LootKind::Mod(toon_shared::inventory::MOD_SUPPRESSOR),
                "compensator" => LootKind::Mod(toon_shared::inventory::MOD_COMPENSATOR),
                "extmag" => LootKind::Mod(toon_shared::inventory::MOD_EXTMAG),
                "grip" => LootKind::Mod(toon_shared::inventory::MOD_GRIP),
                _ if level("backpack").is_some_and(|l| l <= 3) => {
                    LootKind::Backpack(level("backpack").unwrap())
                }
                _ if level("vest").is_some_and(|l| l <= 3) => {
                    LootKind::Armor(level("vest").unwrap())
                }
                _ if level("helmet").is_some_and(|l| l <= 3) => {
                    LootKind::Helmet(level("helmet").unwrap())
                }
                _ if level("sight").is_some() => LootKind::Sight(level("sight").unwrap()),
                _ => return Some(usage.into()),
            };
            let n = rest.get(2).and_then(|n| n.parse::<u16>().ok());
            let id = match who(g, rest.get(if n.is_some() { 3 } else { 2 })) {
                Ok(id) => id,
                Err(e) => return Some(e),
            };
            let amount = match kind {
                LootKind::Armor(_) | LootKind::Helmet(_) => 100,
                LootKind::Ammo(t) => n.unwrap_or(t.box_size()),
                _ => n.unwrap_or(1),
            };
            let Some(p) = g.p(id) else {
                return Some("Гравця не знайдено".into());
            };
            let pos = p.body.pos + toon_shared::look_dir(p.yaw, 0.0) * 1.0;
            let ent = g.new_ent_id();
            g.br.loot.push(crate::br::Loot {
                id: ent,
                kind,
                amount,
                pos,
            });
            if take {
                // picked up at once, by the usual rules
                g.br_pick(id, ent);
                let left =
                    g.br.loot
                        .iter()
                        .find(|l| l.id == ent)
                        .map_or(0, |l| l.amount);
                return Some(format!(
                    "{}: узято {} з {amount}",
                    kind.name(),
                    amount - left
                ));
            }
            format!("{} ×{amount} на землі", kind.name())
        }
        "give" if rest.first().is_some_and(|w| w.eq_ignore_ascii_case("car")) => {
            if g.mode != Mode::Br {
                return Some("Машини є лише в королівській битві".into());
            }
            let (kind, whom) = match rest.get(1).map(|w| w.to_lowercase()) {
                Some(w) if w == "boat" => (CarKind::Boat, rest.get(2)),
                Some(w) if w == "jeep" => (CarKind::Jeep, rest.get(2)),
                _ => (CarKind::Jeep, rest.get(1)),
            };
            let id = match who(g, whom) {
                Ok(id) => id,
                Err(e) => return Some(e),
            };
            let (Some(at), Some(yaw)) = (ahead(g, id, 6.0), g.p(id).map(|p| p.yaw)) else {
                return Some("Гравця не знайдено".into());
            };
            let y = match kind {
                CarKind::Boat => match g.world.terrain.as_ref() {
                    Some(t) if t.height(at.x, at.z) < t.water - 0.5 => t.water - 0.15,
                    _ => return Some("Човну треба воду перед гравцем".into()),
                },
                CarKind::Jeep => g
                    .world
                    .floor_below(at + glam::vec3(0.0, 3.0, 0.0), 30.0)
                    .unwrap_or(at.y),
            };
            g.add_car(kind, glam::vec3(at.x, y, at.z), yaw);
            format!("{} перед тобою", kind.name())
        }
        "give" if rest.first().is_some_and(|w| w.eq_ignore_ascii_case("bomb")) => {
            let id = match who(g, rest.get(1)) {
                Ok(id) => id,
                Err(e) => return Some(e),
            };
            return Some(exec_as(g, None, &format!("givebomb {id}")));
        }
        _ => return None,
    };
    Some(reply)
}

/// `mate`: the first other player on `near`'s side (their squad, or team); otherwise a
/// player by id or name.
fn mate_or(g: &Game, near: u8, who: &str) -> Option<u8> {
    if !who.eq_ignore_ascii_case("mate") {
        return find_player(g, who);
    }
    let (team, squad) = g
        .p(near)
        .map_or((Team::Spectator, 0), |p| (p.team, p.squad));
    g.players
        .iter()
        .flatten()
        .find(|p| {
            p.id != near
                && if g.mode == Mode::Br {
                    squad != 0 && p.squad == squad
                } else {
                    p.team == team
                }
        })
        .map(|p| p.id)
}

fn find_player(g: &Game, who: &str) -> Option<u8> {
    if let Ok(id) = who.trim_start_matches('#').parse::<u8>() {
        if g.p(id).is_some() {
            return Some(id);
        }
    }
    let low = who.to_lowercase();
    g.players
        .iter()
        .flatten()
        .find(|p| p.name.to_lowercase() == low)
        .map(|p| p.id)
        .or_else(|| {
            g.players
                .iter()
                .flatten()
                .find(|p| p.name.to_lowercase().contains(&low))
                .map(|p| p.id)
        })
}

fn parse_bool(v: &str) -> Option<bool> {
    match v.to_lowercase().as_str() {
        "1" | "on" | "true" | "так" | "yes" => Some(true),
        "0" | "off" | "false" | "ні" | "no" => Some(false),
        _ => None,
    }
}

pub fn status(g: &Game) -> String {
    let mut s = format!(
        "{} | карта: {} | режим: {} | стан: {:?} | рахунок {}:{} | гравців: {}/{}\n",
        g.cfg.name,
        g.map.name,
        g.mode.name(),
        g.state,
        g.scores[0],
        g.scores[1],
        g.players.iter().flatten().count(),
        g.max_players()
    );
    s.push_str(" id  ім'я                  команда   рах.  K/D/A     пінг  IP\n");
    for p in g.players.iter().flatten() {
        s.push_str(&format!(
            " {:<3} {:<21} {:<9} {:<5} {}/{}/{:<5} {:<5} {}\n",
            p.id,
            p.name,
            g.side_name(p),
            p.score,
            p.kills,
            p.deaths,
            p.assists,
            if p.is_bot() {
                "-".to_string()
            } else {
                format!("{}", (p.ping * 1000.0) as u32)
            },
            p.ip
        ));
    }
    s
}

/// Executes an admin command and returns the textual reply.
pub fn exec(g: &mut Game, line: &str) -> String {
    exec_as(g, None, line)
}

/// `exec` for a player in the game (in-game `/rcon`): `here` or `me` in a command means
/// them.
pub fn exec_as(g: &mut Game, caller: Option<u8>, line: &str) -> String {
    let line = line.trim();
    // several commands at once: `give gun awm; give sight 4`
    if line.contains(';') {
        return line
            .split(';')
            .map(|c| exec_as(g, caller, c))
            .filter(|r| !r.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
    }
    // (testing commands that act where the caller stands)
    if let Some(reply) = testing(g, caller, line) {
        return reply;
    }
    let (cmd, rest) = match line.split_once(char::is_whitespace) {
        Some((c, r)) => (c.to_lowercase(), r.trim()),
        None => (line.to_lowercase(), ""),
    };
    let mut args = rest.split_whitespace();
    match cmd.as_str() {
        "" => String::new(),
        "help" | "?" => HELP.into(),
        "status" | "players" => status(g),
        "profile" => profile(args.next()),
        "say" => {
            if rest.is_empty() {
                return "Використання: say <текст>".into();
            }
            g.say(crate::game::Dest::All, || S2C::Chat {
                from: toon_shared::lang::t("Адмін", "Admin").into(),
                team: Team::Spectator,
                text: rest.into(),
                team_only: false,
            });
            g.logf(format!("Адмін: {rest}"));
            "Надіслано".into()
        }
        "kick" | "ban" => {
            let Some(who) = args.next() else {
                return format!("Використання: {cmd} <id|ім'я> [причина]");
            };
            let reason: String = args.collect::<Vec<_>>().join(" ");
            let reason = if reason.is_empty() {
                "без причини".to_string()
            } else {
                reason
            };
            let Some(id) = find_player(g, who) else {
                return format!("Гравця «{who}» не знайдено");
            };
            let (name, ip, bot) = {
                let p = g.p(id).unwrap();
                (p.name.clone(), p.ip.clone(), p.is_bot())
            };
            if cmd == "ban" {
                if bot {
                    return "Ботів не можна банити — використай kick або bots".into();
                }
                g.bans.list.push(Ban {
                    ip: ip.clone(),
                    name: name.clone(),
                    reason: reason.clone(),
                });
                g.bans.save();
            }
            if bot {
                let (bots, _) = g.limits_mut();
                *bots = bots.saturating_sub(1);
                g.remove_player(id, None);
            } else {
                g.kicked.push((
                    id,
                    if cmd == "ban" {
                        Farewell::Banned(reason.clone())
                    } else {
                        Farewell::Kicked(reason.clone())
                    },
                ));
            }
            let msg = format!(
                "{name} {} ({reason})",
                if cmd == "ban" {
                    "заблоковано"
                } else {
                    "вигнано"
                }
            );
            g.broadcast(S2C::Chat {
                from: String::new(),
                team: Team::Spectator,
                text: msg.clone(),
                team_only: false,
            });
            g.logf(msg.clone());
            msg
        }
        "public" => {
            use std::sync::atomic::Ordering;
            match args.next() {
                Some("on" | "1" | "true" | "так") => {
                    g.cfg.public = Some(true);
                    g.public.store(true, Ordering::Relaxed);
                    "Сервер буде в загальному каталозі (за хвилину). save — щоб запам'ятати".into()
                }
                Some("off" | "0" | "false" | "ні") => {
                    g.cfg.public = Some(false);
                    g.public.store(false, Ordering::Relaxed);
                    "Сервер прибрано з загального каталогу (зникне за 3 хв). save — щоб запам'ятати"
                        .into()
                }
                _ => format!(
                    "Загальний каталог ({}): {}. Використання: public on|off",
                    g.cfg.master,
                    if g.public.load(Ordering::Relaxed) {
                        "сервер у ньому"
                    } else {
                        "сервера в ньому немає"
                    }
                ),
            }
        }
        "banip" => {
            let Some(ip) = args.next().map(str::to_string) else {
                return "Використання: banip <ip> [причина]".into();
            };
            if ip.parse::<std::net::IpAddr>().is_err() {
                return format!("«{ip}» — не IP-адреса");
            }
            let reason: String = args.collect::<Vec<_>>().join(" ");
            let reason = if reason.is_empty() {
                "без причини".to_string()
            } else {
                reason
            };
            if g.bans.find(&ip).is_some() {
                return format!("{ip} уже в списку банів");
            }
            // (the name it was last played under, for the ban list)
            let name = g
                .registry
                .players
                .values()
                .filter(|e| e.ips.iter().any(|s| s.ip == ip))
                .max_by_key(|e| e.last_seen)
                .map(|e| e.name.clone())
                .unwrap_or_default();
            g.bans.list.push(Ban {
                ip: ip.clone(),
                name: name.clone(),
                reason: reason.clone(),
            });
            g.bans.save();
            let here: Vec<u8> = g
                .players
                .iter()
                .flatten()
                .filter(|p| !p.is_bot() && p.ip == ip)
                .map(|p| p.id)
                .collect();
            for id in here {
                g.kicked.push((id, Farewell::Banned(reason.clone())));
            }
            let msg = format!("{ip} ({name}) заблоковано: {reason}");
            g.logf(msg.clone());
            msg
        }
        "unban" => {
            let Some(ip) = args.next() else {
                return "Використання: unban <ip>".into();
            };
            let before = g.bans.list.len();
            g.bans.list.retain(|b| b.ip != ip);
            g.bans.save();
            if g.bans.list.len() < before {
                format!("{ip} розблоковано")
            } else {
                format!("{ip} немає в списку банів")
            }
        }
        "banlist" => {
            if g.bans.list.is_empty() {
                "Список банів порожній".into()
            } else {
                g.bans
                    .list
                    .iter()
                    .map(|b| format!("{}  {}  ({})", b.ip, b.name, b.reason))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        }
        "map" => {
            let Some(m) = args.next().and_then(MapId::parse) else {
                return "Використання: map <wreck|site|depot|market|cargo|island|canyon> [tdm|sab|siege|gun|dom|br]"
                    .into();
            };
            // (the battle royale's maps are for it only, and the other way round: a map
            // named without a mode keeps the current one where it can)
            let asked = args.next().and_then(Mode::parse);
            let mode = match asked {
                Some(Mode::Br) if !m.is_br() => {
                    return "Королівська битва — лише на картах island і canyon".into();
                }
                Some(mode) if m.is_br() && mode != Mode::Br => {
                    return format!("На карті {} — лише королівська битва (br)", m.short());
                }
                Some(mode) => mode,
                None if m.is_br() => Mode::Br,
                None if g.mode == Mode::Br => Mode::Tdm,
                None => g.mode,
            };
            g.change_map(m, mode);
            format!("Карта змінена: {} ({})", g.map.name, mode.name())
        }
        "mode" => {
            let Some(mode) = args.next().and_then(Mode::parse) else {
                return "Використання: mode <tdm|sab|siege|gun|dom|br>".into();
            };
            let m = match (g.map.id, mode) {
                // (on a battle royale map already: stays there)
                (m, Mode::Br) if m.is_br() => m,
                (_, Mode::Br) => MapId::Island,
                (m, _) if m.is_br() => {
                    return format!(
                        "На карті {} — лише королівська битва: map <карта> <tdm|sab|siege|gun|dom>",
                        m.short()
                    );
                }
                (m, _) => m,
            };
            g.change_map(m, mode);
            format!("Режим змінено: {} ({})", mode.name(), g.map.name)
        }
        "nextmap" => {
            g.next_map();
            format!("Наступна карта: {} ({})", g.map.name, g.mode.name())
        }
        "rotation" => g
            .cfg
            .rotation
            .iter()
            .enumerate()
            .map(|(i, r)| {
                format!(
                    "{}{} {} {}",
                    if i == g.rotation_idx { "> " } else { "  " },
                    i + 1,
                    r.map,
                    r.mode
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
        "restart" => {
            let (m, mode) = (g.map.id, g.mode);
            g.change_map(m, mode);
            "Матч перезапущено".into()
        }
        "wave" => {
            let Some(n) = args.next().and_then(|v| v.parse::<u16>().ok()) else {
                return "Використання: wave <1..99> [zombies] — наступна хвиля облоги".into();
            };
            let n = n.clamp(1, 99);
            use toon_shared::protocol::MatchState;
            if g.mode != Mode::Siege || g.state == MatchState::PostMatch {
                return "Лише під час облоги (mode siege)".into();
            }
            if g.state == MatchState::Playing {
                g.siege_jump(n);
            } else {
                // (not begun yet: it begins from there)
                g.siege.from = n;
            }
            g.siege.horde = args.next() == Some("zombies");
            format!("Далі хвиля {n}")
        }
        "endround" | "endmatch" => {
            let w = if g.scores[0] > g.scores[1] {
                Some(Team::Allies)
            } else if g.scores[1] > g.scores[0] {
                Some(Team::Axis)
            } else {
                None
            };
            g.end_match(w, ("Завершено адміністратором", "Ended by an admin"));
            "Матч завершено".into()
        }
        "team" => {
            let (Some(who), Some(t)) = (args.next(), args.next()) else {
                return "Використання: team <id|ім'я> <allies|axis|spec>".into();
            };
            let team = match t.to_lowercase().as_str() {
                "allies" | "a" | "1" => Team::Allies,
                "axis" | "b" | "2" => Team::Axis,
                "spec" | "spectator" | "0" => Team::Spectator,
                _ => return "Команда: allies | axis | spec".into(),
            };
            let Some(id) = find_player(g, who) else {
                return format!("Гравця «{who}» не знайдено");
            };
            g.set_team(id, team, true);
            "Готово".into()
        }
        "kill" => {
            let Some(who) = args.next() else {
                return "Використання: kill <id|ім'я>".into();
            };
            let Some(id) = find_player(g, who) else {
                return format!("Гравця «{who}» не знайдено");
            };
            g.kill(id, None, toon_shared::weapons::Cause::World, false);
            "Готово".into()
        }
        "zone" => {
            if g.mode != Mode::Br || !g.br.running {
                return "Зона є лише в раунді королівської битви".into();
            }
            if args.next() != Some("next") {
                return "Використання: zone next".into();
            }
            g.br_zone_hurry();
            format!(
                "Зона звужується зараз (фаза {}), за 15 с",
                g.br.zone.phase + 1
            )
        }
        "brbots" => match args.next().and_then(|v| v.parse::<usize>().ok()) {
            Some(n) => {
                g.cfg.br.bots = n.min(g.cfg.br.max_players);
                format!(
                    "Королівська битва заповнюватиметься ботами до {} гравців",
                    g.cfg.br.bots
                )
            }
            None => format!(
                "Ботів у королівській битві: до {} гравців. Використання: brbots <n>",
                g.cfg.br.bots
            ),
        },
        "brsquad" => match args.next().and_then(|v| v.parse::<u8>().ok()) {
            Some(n) if [1, 2, 4].contains(&n) => {
                g.cfg.br.squad = n;
                format!("Загони в королівській битві: по {n} (з наступного раунду)")
            }
            _ => format!(
                "Загони в королівській битві: по {}. Використання: brsquad <1|2|4>",
                g.cfg.br.squad
            ),
        },
        "bots" | "addbot" | "kickbots" => {
            let n = match cmd.as_str() {
                "addbot" => {
                    g.bot_fill()
                        + args
                            .next()
                            .and_then(|v| v.parse::<usize>().ok())
                            .unwrap_or(1)
                }
                "kickbots" => 0,
                _ => match args.next().and_then(|v| v.parse::<usize>().ok()) {
                    Some(n) => n,
                    None => {
                        return format!(
                            "Ботів: заповнення до {} гравців. Використання: bots <n>",
                            g.bot_fill()
                        )
                    }
                },
            };
            // `bots` is the team modes' setting; adding or kicking acts on what is played
            let (bots, max) = if cmd == "bots" {
                (&mut g.cfg.bots, g.cfg.max_players)
            } else {
                let (b, m) = g.limits_mut();
                let m = *m;
                (b, m)
            };
            *bots = n.min(max);
            if n == 0 {
                for id in g.ids() {
                    if g.p(id).map(|p| p.is_bot()).unwrap_or(false) {
                        g.remove_player(id, None);
                    }
                }
            }
            format!(
                "Сервер заповнюватиметься ботами до {} гравців (зараз грається «{}»)",
                g.bot_fill(),
                g.mode.name()
            )
        }
        "givestreak" => {
            let (Some(who), Some(k)) = (args.next(), args.next()) else {
                return "Використання: givestreak <id|ім'я> <radar|airstrike|artillery|heli|fpv|bomber|nrk>".into();
            };
            let streak = match k.to_lowercase().as_str() {
                "uav" | "radar" => toon_shared::weapons::Killstreak::Uav,
                "airstrike" | "air" => toon_shared::weapons::Killstreak::Airstrike,
                "artillery" | "art" => toon_shared::weapons::Killstreak::Artillery,
                "heli" | "helicopter" => toon_shared::weapons::Killstreak::Helicopter,
                "fpv" => toon_shared::weapons::Killstreak::Fpv,
                "bomber" | "drone" => toon_shared::weapons::Killstreak::Bomber,
                "nrk" | "robot" => toon_shared::weapons::Killstreak::Nrk,
                _ => {
                    return "Кілстрік: radar | airstrike | artillery | heli | fpv | bomber | nrk"
                        .into()
                }
            };
            let Some(id) = find_player(g, who) else {
                return format!("Гравця «{who}» не знайдено");
            };
            if let Some(p) = g.pm(id) {
                p.rewards.retain(|r| *r != streak);
                p.rewards.push(streak);
            }
            g.send(id, S2C::StreakReady(streak));
            format!("Видано: {}", streak.name())
        }
        "boom" | "blast" => {
            // a blast where the admin says (to try how things break)
            let words: Vec<&str> = args.collect();
            // or in front of a player: boom <id|ім'я> [відстань] [радіус]
            let at_player = words.first().and_then(|w| {
                w.parse::<f32>()
                    .is_err()
                    .then(|| find_player(g, w))
                    .flatten()
            });
            let v: Vec<f32> = if let Some(id) = at_player {
                let Some(p) = g.p(id) else {
                    return "Гравця немає".into();
                };
                let n: Vec<f32> = words[1..].iter().filter_map(|x| x.parse().ok()).collect();
                let d = n.first().copied().unwrap_or(6.0);
                let f = toon_shared::look_dir(p.yaw, 0.0);
                let at = p.body.pos + f * d;
                let y = g
                    .world
                    .floor_below(at + glam::vec3(0.0, 3.0, 0.0), 30.0)
                    .unwrap_or(at.y);
                vec![at.x, y + 0.5, at.z, n.get(1).copied().unwrap_or(6.5)]
            } else {
                words.iter().filter_map(|x| x.parse().ok()).collect()
            };
            if v.len() < 3 {
                return "Використання: boom <x> <y> <z> [радіус] або boom <id|ім'я> [відстань] [радіус]".into();
            }
            let r = v.get(3).copied().unwrap_or(6.5).clamp(1.0, 30.0);
            g.explode(
                glam::vec3(v[0], v[1], v[2]),
                r,
                0.0,
                None,
                toon_shared::weapons::Cause::Grenade,
                r > 6.6,
            );
            format!(
                "Вибух у ({:.0}, {:.0}, {:.0}), радіус {r:.1} м",
                v[0], v[1], v[2]
            )
        }
        "givebomb" => {
            let Some(who) = args.next() else {
                return "Використання: givebomb <id|ім'я>".into();
            };
            if g.mode != Mode::Sab {
                return "Бомба є лише в режимі Саботаж".into();
            }
            if g.sab.planted_at.is_some() {
                return "Бомбу вже закладено".into();
            }
            let Some(id) = find_player(g, who) else {
                return format!("Гравця «{who}» не знайдено");
            };
            let Some((team, alive, pos)) = g.p(id).map(|p| (p.team, p.alive, p.body.pos)) else {
                return format!("Гравця «{who}» не знайдено");
            };
            if !alive || !team.is_playing() {
                return "Гравець має бути живим і в команді".into();
            }
            g.sab.carrier = Some(id);
            g.sab.owner = Some(team);
            g.sab.pos = pos;
            "Бомбу видано".into()
        }
        "tune" => tune(g, rest),
        "set" => {
            let (Some(key), Some(_)) = (args.next(), rest.split_once(char::is_whitespace)) else {
                return "Використання: set <ключ> <значення>".into();
            };
            let value = rest
                .split_once(char::is_whitespace)
                .map(|x| x.1.trim())
                .unwrap_or("");
            set_var(g, &key.to_lowercase(), value)
        }
        "save" => match &g.cfg_path {
            Some(p) => match g.cfg.save(p) {
                Ok(()) => format!("Збережено у {}", p.display()),
                Err(e) => format!("Помилка: {e}"),
            },
            None => "Сервер запущено без файлу конфігурації".into(),
        },
        _ => format!("Невідома команда «{cmd}». Напиши help"),
    }
}

fn set_var(g: &mut Game, key: &str, v: &str) -> String {
    let num = v.parse::<f32>();
    let bad = || format!("Невірне значення «{v}» для {key}");
    match key {
        "scorelimit" => match num {
            Ok(n) if n >= 1.0 => g.cfg.tdm.score_limit = n as i32,
            _ => return bad(),
        },
        "timelimit" => match num {
            Ok(n) if n >= 0.5 => g.cfg.tdm.time_limit = n,
            _ => return bad(),
        },
        "siegelives" => match num {
            Ok(n) if (0.0..=9.0).contains(&n) => g.cfg.siege.lives = n as u8,
            _ => return bad(),
        },
        "siegefoes" => match num {
            Ok(0.0) => g.siege_foes = None,
            Ok(n) if (2.0..=crate::siege::FOES_TRIED as f32).contains(&n) => {
                g.siege_foes = Some(n as usize)
            }
            _ => return bad(),
        },
        "sabtime" => match num {
            Ok(n) if n >= 0.5 => g.cfg.sab.time_limit = n,
            _ => return bad(),
        },
        "rounds" => match num {
            Ok(n) if n >= 1.0 => g.cfg.sab.rounds_to_win = n as u8,
            _ => return bad(),
        },
        "bombtimer" => match num {
            Ok(n) if n >= 5.0 => g.cfg.sab.bomb_timer = n,
            _ => return bad(),
        },
        "planttime" => match num {
            Ok(n) if n >= 0.5 => g.cfg.sab.plant_time = n,
            _ => return bad(),
        },
        "defusetime" => match num {
            Ok(n) if n >= 0.5 => g.cfg.sab.defuse_time = n,
            _ => return bad(),
        },
        "botskill" => match crate::bots::parse_skill(v) {
            Some(n) => g.cfg.bot_skill = n,
            None => return "botskill: число 0..1 або easy | normal | hard | veteran".to_string(),
        },
        "postmatch" => match num {
            Ok(n) if (5.0..=90.0).contains(&n) => g.cfg.postmatch_time = n,
            _ => return bad(),
        },
        "spawnprotect" | "spawnprotection" => match num {
            Ok(n) if (0.0..=30.0).contains(&n) => g.cfg.spawn_protection = n,
            _ => return bad(),
        },
        "maxplayers" => match num {
            Ok(n) if n >= 2.0 => {
                g.cfg.max_players = (n as usize).min(toon_shared::consts::MAX_PLAYERS_ARENA);
                g.cfg.bots = g.cfg.bots.min(g.cfg.max_players);
            }
            _ => return bad(),
        },
        "brmaxplayers" => match num {
            Ok(n) if n >= 2.0 => {
                g.cfg.br.max_players = (n as usize).min(toon_shared::consts::MAX_PLAYERS);
                g.cfg.br.bots = g.cfg.br.bots.min(g.cfg.br.max_players);
            }
            _ => return bad(),
        },
        "bleedtime" => match num {
            Ok(n) if (5.0..=600.0).contains(&n) => g.cfg.br.bleed_time = n,
            _ => return bad(),
        },
        "revivetime" => match num {
            Ok(n) if (0.5..=60.0).contains(&n) => g.cfg.br.revive_time = n,
            _ => return bad(),
        },
        "revivehp" => match num {
            Ok(n) if (1.0..=toon_shared::consts::MAX_HEALTH).contains(&n) => g.cfg.br.revive_hp = n,
            _ => return bad(),
        },
        "ff" | "friendlyfire" => match parse_bool(v) {
            Some(b) => g.cfg.friendly_fire = b,
            None => return bad(),
        },
        "autobalance" => match parse_bool(v) {
            Some(b) => g.cfg.auto_balance = b,
            None => return bad(),
        },
        "password" => g.cfg.password = v.to_string(),
        "name" => g.cfg.name = v.to_string(),
        "motd" => g.cfg.motd = v.to_string(),
        _ => return format!("Невідомий ключ «{key}»"),
    }
    let settings = g.settings();
    g.broadcast(S2C::Settings(settings));
    if key != "password" {
        g.center_all(
            || {
                tr!(
                    "Налаштування змінено: {key} = {v}",
                    "Setting changed: {key} = {v}"
                )
            },
            3.0,
        );
    }
    format!("{key} = {v}")
}

fn fmt_val(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Number(n) => {
            let f = n.as_f64().unwrap_or(0.0);
            if f.fract() == 0.0 {
                format!("{f:.0}")
            } else {
                format!("{f:.3}").trim_end_matches('0').to_string()
            }
        }
        other => other.to_string(),
    }
}

fn list_fields(obj: &serde_json::Value, fields: &[FieldInfo], prefix: &str) -> String {
    let mut out = String::new();
    for (k, label, lo, hi) in fields {
        let v = obj.get(*k).map(fmt_val).unwrap_or_default();
        out.push_str(&format!(
            "  {prefix}{k:<18} = {v:<8} {label}  [{lo}..{hi}]\n"
        ));
    }
    out
}

/// `tune` admin command: inspect and change movement / weapon tuning live.
/// `tune bots.spread`: each bot's own difference from the server's skill, ±.
const BOT_SPREAD: &[FieldInfo] = &[(
    "spread",
    "Розкид окремого бота від рівня сервера, ±",
    0.0,
    0.3,
)];

/// `tune br` (show), `tune br.<what> <n>` or `tune br.<list>.<place> <n>`.
fn tune_br(g: &mut Game, path: &str, value: Option<&str>) -> String {
    let mut t = g.tuning.clone();
    let b = &mut t.br;
    let parts: Vec<&str> = path.split('.').skip(1).collect();
    let Some(value) = value else {
        let list = |v: &[u16]| {
            v.iter()
                .map(|x| x.to_string())
                .collect::<Vec<_>>()
                .join(" / ")
        };
        let cells: Vec<u16> = b.cells.iter().map(|c| *c as u16).collect();
        return format!(
            "Рюкзак у королівській битві (tune br.<ключ> <n>, tune br.<список>.<місце> <n>):\n\
             cells — клітинок (без рюкзака, I, II, III): {}\n\
             vest_cells — ще з бронежилетом: {}\n\
             ammo — набоїв у стосі (пістолет, ПП, гвинтівка, дріб, снайпер, кулемет, ракета, болт): {}\n\
             у стосі: medkit {}, bandage {}, drink {}, frag {}, molotov {}, smoke {}, flash {} (приціл чи обвіс — 1)",
            list(&cells),
            b.vest_cells,
            list(&b.ammo),
            b.medkit,
            b.bandage,
            b.drink,
            b.frag,
            b.molotov,
            b.smoke,
            b.flash,
        );
    };
    let Ok(v) = value.parse::<u16>() else {
        return format!("Очікується ціле число: «{value}»");
    };
    let byte = v.min(u8::MAX as u16) as u8;
    let ok = match parts.as_slice() {
        ["vest_cells"] => {
            b.vest_cells = byte;
            true
        }
        ["cells", i] => i
            .parse::<usize>()
            .ok()
            .and_then(|i| b.cells.get_mut(i))
            .map(|c| *c = byte)
            .is_some(),
        ["ammo", i] => i
            .parse::<usize>()
            .ok()
            .and_then(|i| b.ammo.get_mut(i))
            .map(|c| *c = v)
            .is_some(),
        [f] => {
            let slot = match *f {
                "medkit" => Some(&mut b.medkit),
                "bandage" => Some(&mut b.bandage),
                "drink" => Some(&mut b.drink),
                "frag" => Some(&mut b.frag),
                "molotov" => Some(&mut b.molotov),
                "smoke" => Some(&mut b.smoke),
                "flash" => Some(&mut b.flash),
                _ => None,
            };
            slot.map(|s| *s = v).is_some()
        }
        _ => false,
    };
    if !ok {
        return format!("Невірний шлях «{path}». Список: tune br");
    }
    t.finalize();
    g.set_tuning(t);
    let msg = format!("{path} = {v}");
    g.logf(format!("Тюнінг: {msg}"));
    msg
}

pub fn tune(g: &mut Game, rest: &str) -> String {
    let mut args = rest.split_whitespace();
    let Some(first) = args.next() else {
        return "Тонке налаштування:\n  tune movement — параметри руху\n  tune grenade — гранати (дальність кидка тощо)\n  tune streaks — кілстріки (пороги вбивств, урон, тривалість…)\n  tune bots — боти за складністю (реакція, цілення…)\n  tune br — клітинки рюкзака й стоси в королівській битві\n  tune weapons — список зброї\n  tune <зброя> — параметри зброї (напр. tune negev)\n  tune <шлях> <значення> — tune movement.sprint_speed 8, tune negev.weight 10\n  tune reset [movement|grenade|streaks|<зброя>|all]".into();
    };
    let json = serde_json::to_value(&g.tuning).unwrap_or_default();
    let first_l = first.to_lowercase();
    if first_l == "reset" {
        let what = args.next().unwrap_or("all").to_lowercase();
        let def = Tuning::default();
        let mut t = g.tuning.clone();
        match what.as_str() {
            "all" => t = def,
            "movement" | "move" => t.movement = def.movement,
            "grenade" | "grenades" => t.grenade = def.grenade,
            "streaks" | "streak" | "killstreaks" => t.streaks = def.streaks,
            "bots" => t.bots = def.bots,
            "br" => t.br = def.br,
            w => match WeaponId::from_key(w) {
                Some(id) => {
                    t.weapons.insert(id.key().into(), def.weapon(id).clone());
                }
                None => return format!("Невідомо, що скидати: «{w}»"),
            },
        }
        g.set_tuning(t);
        return format!("Скинуто до заводських: {what}");
    }
    // the battle royale's load: numbers, and lists by place (br.capacity.0 is without a
    // backpack)
    if first_l == "br" || first_l.starts_with("br.") {
        return tune_br(g, &first_l, args.next());
    }
    let Some(value) = args.next() else {
        // show
        return match first_l.as_str() {
            "movement" | "move" => format!("Рух (tune movement.<ключ> <значення>):\n{}", list_fields(&json["movement"], MoveTuning::FIELDS, "")),
            "grenade" | "grenades" => format!(
                "Гранати (tune grenade.<ключ> <значення>), макс. дальність кидка під 45° ≈ {:.0} м:\n{}",
                g.tuning.grenade.max_range(g.tuning.movement.gravity),
                list_fields(&json["grenade"], GrenadeTuning::FIELDS, "")
            ),
            "streaks" | "streak" | "killstreaks" => format!(
                "Кілстріки (tune streaks.<ключ> <значення>); нагороди йдуть по колу:\n{}",
                list_fields(&json["streaks"], StreakTuning::FIELDS, "")
            ),
            "bots" => {
                let mut out = format!(
                    "Боти за складністю (tune bots.<рівень>.<ключ> <значення>; рівні easy 0.1, normal 0.4, hard 0.7, veteran 1.0, між ними — пропорційно); bots.spread = {} — розкид окремого бота ±\n",
                    fmt_val(&json["bots"]["spread"])
                );
                for l in ["easy", "normal", "hard", "veteran"] {
                    out += &format!("{l}:\n{}", list_fields(&json["bots"][l], BotLevel::FIELDS, ""));
                }
                out
            }
            "weapons" => WeaponId::all()
                .map(|w| {
                    let s = g.tuning.weapon(w);
                    format!("  {:<7} {:<13} {:>5.1} кг  {:>4.0} постр./хв  рух ×{:.2}  ADS {:.2} с", w.key(), w.def().name(), s.weight, s.rpm, s.move_mult, s.ads_time)
                })
                .collect::<Vec<_>>()
                .join("\n"),
            k => match WeaponId::from_key(k) {
                Some(w) => format!("{} (tune {}.<ключ> <значення>):\n{}", w.def().name(), w.key(), list_fields(&json["weapons"][w.key()], WeaponStats::FIELDS, "")),
                None => format!("Невідома група «{k}». Напиши tune"),
            },
        };
    };
    // set: path forms movement.x | <weapon>.x | weapons.<weapon>.x | x (movement shorthand)
    let parts: Vec<&str> = first_l.split('.').collect();
    let (path, fields): (Vec<String>, &[FieldInfo]) = match parts.as_slice() {
        ["movement" | "move", f] => (vec!["movement".into(), f.to_string()], MoveTuning::FIELDS),
        ["grenade" | "grenades", f] => (vec!["grenade".into(), f.to_string()], GrenadeTuning::FIELDS),
        ["streaks" | "streak" | "killstreaks", f] => (vec!["streaks".into(), f.to_string()], StreakTuning::FIELDS),
        ["bots", l @ ("easy" | "normal" | "hard" | "veteran"), f] => (vec!["bots".into(), l.to_string(), f.to_string()], BotLevel::FIELDS),
        ["bots", "spread"] => (vec!["bots".into(), "spread".into()], BOT_SPREAD),
        ["weapons", w, f] | [w, f] if WeaponId::from_key(w).is_some() => {
            (vec!["weapons".into(), WeaponId::from_key(w).unwrap().key().into(), f.to_string()], WeaponStats::FIELDS)
        }
        [f] if MoveTuning::FIELDS.iter().any(|x| x.0 == *f) => (vec!["movement".into(), f.to_string()], MoveTuning::FIELDS),
        _ => return format!("Невірний шлях «{first}». Приклади: movement.sprint_speed, negev.rpm, grenade.throw_speed, streaks.heli_damage"),
    };
    let field = path.last().unwrap().clone();
    let Some(info) = fields.iter().find(|x| x.0 == field) else {
        return format!(
            "Невідомий параметр «{field}». Список: tune {}",
            if path[0] == "weapons" {
                &path[1]
            } else {
                &path[0]
            }
        );
    };
    let mut json = json;
    let slot = path.iter().fold(&mut json, |v, k| &mut v[k.as_str()]);
    let new = if slot.is_boolean() {
        match parse_bool(value) {
            Some(b) => serde_json::Value::Bool(b),
            None => return format!("Очікується true/false для {field}"),
        }
    } else {
        match value.replace(',', ".").parse::<f64>() {
            Ok(n) if n.is_finite() => {
                if slot.is_u64() {
                    serde_json::json!(n.max(0.0).round() as u64)
                } else {
                    serde_json::json!(n)
                }
            }
            _ => return format!("Очікується число для {field}"),
        }
    };
    *slot = new;
    let t: Tuning = match serde_json::from_value(json) {
        Ok(t) => t,
        Err(e) => return format!("Помилка: {e}"),
    };
    g.set_tuning(t);
    let after = serde_json::to_value(&g.tuning).unwrap_or_default();
    let applied = path.iter().fold(&after, |v, k| &v[k.as_str()]);
    let clamped = match (applied.as_f64(), value.replace(',', ".").parse::<f64>()) {
        (Some(a), Ok(v)) => (a - v).abs() > 1e-3 * v.abs().max(1.0),
        _ => false,
    };
    let note = if clamped {
        format!(" (обмежено діапазоном {}..{})", info.2, info.3)
    } else {
        String::new()
    };
    let msg = format!("{} = {}{note}", path.join("."), fmt_val(applied));
    g.logf(format!("Тюнінг: {msg}"));
    msg
}
