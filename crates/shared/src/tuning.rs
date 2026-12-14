//! Server-tunable gameplay numbers: movement feel and per-weapon behaviour.
//!
//! The server owns a [`Tuning`] (from `server.json`, editable live by admins) and sends it to
//! every client, so client-side movement prediction and weapon handling use exactly the same
//! numbers as the authoritative simulation.

use crate::weapons::{WeaponClass, WeaponDef, WeaponId, WEAPONS};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

trait ClampVal: Sized {
    fn clamp_to(self, lo: f32, hi: f32) -> Self;
}
impl ClampVal for f32 {
    fn clamp_to(self, lo: f32, hi: f32) -> f32 {
        if self.is_finite() {
            self.clamp(lo, hi)
        } else {
            lo
        }
    }
}
impl ClampVal for u16 {
    fn clamp_to(self, lo: f32, hi: f32) -> u16 {
        self.clamp(lo as u16, hi as u16)
    }
}
impl ClampVal for u8 {
    fn clamp_to(self, lo: f32, hi: f32) -> u8 {
        self.clamp(lo as u8, hi as u8)
    }
}
impl ClampVal for bool {
    fn clamp_to(self, _: f32, _: f32) -> bool {
        self
    }
}

/// Field metadata: (key, Ukrainian label, min, max). Used for validation, help and the web panel.
pub type FieldInfo = (&'static str, &'static str, f32, f32);

macro_rules! tuned {
    ($(#[$m:meta])* pub struct $name:ident { $( $field:ident : $ty:ty = $def:expr, [$min:expr, $max:expr], $label:expr; )* }) => {
        $(#[$m])*
        pub struct $name { $( pub $field: $ty, )* }
        impl Default for $name {
            fn default() -> Self { $name { $( $field: $def, )* } }
        }
        impl $name {
            pub const FIELDS: &'static [FieldInfo] = &[ $( (stringify!($field), $label, $min as f32, $max as f32), )* ];
            /// Clamps every field into its allowed range.
            pub fn clamp_all(&mut self) { $( self.$field = ClampVal::clamp_to(self.$field, $min as f32, $max as f32); )* }
        }
    };
}

tuned! {
    /// Movement feel.
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    pub struct MoveTuning {
        walk_speed: f32 = 5.2, [0.5, 20.0], "Швидкість ходьби, м/с";
        sprint_speed: f32 = 7.6, [0.5, 25.0], "Швидкість спринту, м/с";
        crouch_speed: f32 = 2.7, [0.2, 15.0], "Швидкість у присіді, м/с";
        prone_speed: f32 = 1.1, [0.1, 10.0], "Швидкість лежачи, м/с";
        ads_speed_mult: f32 = 0.6, [0.1, 1.5], "Множник швидкості під час прицілювання";
        backpedal_mult: f32 = 0.8, [0.1, 1.5], "Множник швидкості руху назад";
        strafe_mult: f32 = 0.9, [0.1, 1.5], "Множник швидкості вбік";
        ground_accel: f32 = 38.0, [1.0, 200.0], "Розгін на землі, м/с²";
        ground_decel: f32 = 32.0, [1.0, 200.0], "Гальмування на землі, м/с²";
        sprint_accel: f32 = 12.0, [1.0, 200.0], "Розгін від ходьби до спринту, м/с²";
        air_accel: f32 = 8.0, [0.0, 100.0], "Керування в повітрі, м/с²";
        air_strafe_accel: f32 = 40.0, [0.0, 200.0], "Стрейф-джамп: сила поштовху вбік, м/с²";
        strafe_jump: f32 = 1.12, [1.0, 1.2], "Стрейф-джамп: найбільша швидкість у повітрі (× спринт)";
        weight_inertia: f32 = 0.05, [0.0, 1.0], "Інерція від ваги зброї (на кг)";
        gravity: f32 = 17.0, [1.0, 60.0], "Гравітація, м/с²";
        jump_speed: f32 = 6.8, [0.0, 20.0], "Сила стрибка, м/с";
        wall_jump_kick: f32 = 6.5, [0.0, 20.0], "Відштовхування від стіни: сила вбік, м/с (0 — вимкнено)";
        wall_jump_up: f32 = 0.8, [0.0, 1.5], "Відштовхування від стіни: підйом (× стрибок)";
        wall_jumps: f32 = 2.0, [0.0, 5.0], "Відштовхувань від стін за один стрибок";
        sprint_time: f32 = 4.0, [0.5, 60.0], "Тривалість спринту, с";
        sprint_recover: f32 = 0.6, [0.05, 10.0], "Відновлення витривалості, с за с";
        view_bob: f32 = 1.0, [0.0, 3.0], "Розгойдування камери/зброї при ходьбі";
    }
}

tuned! {
    /// Per-weapon behaviour.
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    pub struct WeaponStats {
        damage_max: f32 = 30.0, [1.0, 500.0], "Урон зблизька";
        damage_min: f32 = 20.0, [1.0, 500.0], "Урон здалеку";
        range_near: f32 = 30.0, [0.0, 1000.0], "Дистанція без спаду урону, м";
        range_far: f32 = 60.0, [1.0, 1000.0], "Дистанція мінімального урону, м";
        head_mult: f32 = 1.4, [0.5, 5.0], "Множник урону в голову";
        rpm: f32 = 750.0, [10.0, 2000.0], "Темп стрільби, постр./хв";
        auto: bool = true, [0.0, 1.0], "Автоматичний вогонь (true/false)";
        pellets: u8 = 1, [1.0, 20.0], "Дробин за постріл";
        mag: u16 = 30, [1.0, 500.0], "Набоїв у магазині";
        reserve: u16 = 120, [0.0, 2000.0], "Запасні набої";
        reload_time: f32 = 2.2, [0.2, 15.0], "Перезарядка, с";
        swap_time: f32 = 0.55, [0.1, 3.0], "Час діставання зброї, с";
        hip_spread: f32 = 3.0, [0.0, 20.0], "Розкид від стегна, °";
        ads_spread: f32 = 0.15, [0.0, 10.0], "Розкид у прицілі, °";
        move_spread: f32 = 2.0, [0.0, 20.0], "Додатковий розкид у русі, °";
        shot_spread: f32 = 0.35, [0.0, 5.0], "Розкид за кожен постріл, °";
        spread_recover: f32 = 8.0, [0.5, 50.0], "Відновлення розкиду, °/с";
        ads_time: f32 = 0.22, [0.05, 2.0], "Час прицілювання (ADS), с";
        ads_zoom: f32 = 1.35, [1.0, 10.0], "Збільшення в прицілі";
        sway: f32 = 1.0, [0.0, 5.0], "Коливання прицілу";
        recoil_v: f32 = 0.7, [0.0, 15.0], "Віддача вгору, °";
        recoil_h: f32 = 0.35, [0.0, 10.0], "Віддача вбік, °";
        first_shot_mult: f32 = 1.0, [0.0, 3.0], "Віддача першого пострілу (множник)";
        recoil_ramp: f32 = 0.03, [0.0, 0.5], "Наростання віддачі за постріл у черзі";
        recoil_max_ramp: f32 = 1.6, [1.0, 5.0], "Максимальне наростання віддачі";
        recoil_recover: f32 = 3.0, [0.0, 30.0], "Повернення прицілу після черги, 1/с";
        crouch_recoil: f32 = 0.8, [0.1, 1.0], "Множник віддачі в присіді";
        prone_recoil: f32 = 0.6, [0.1, 1.0], "Множник віддачі лежачи (сошки)";
        weight: f32 = 3.5, [0.0, 30.0], "Вага, кг (інерція руху)";
        move_mult: f32 = 0.94, [0.3, 1.5], "Множник швидкості руху";
        sprint_mult: f32 = 0.97, [0.3, 1.5], "Множник швидкості спринту";
        sprint_out_time: f32 = 0.25, [0.0, 2.0], "Затримка пострілу після спринту, с";
    }
}

tuned! {
    /// Frag grenades.
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    pub struct GrenadeTuning {
        throw_speed: f32 = 17.0, [3.0, 60.0], "Швидкість кидка, м/с (більше = далі)";
        throw_arc: f32 = 10.0, [-10.0, 45.0], "Додатковий кут кидка вгору, °";
        inherit_velocity: f32 = 0.5, [0.0, 1.0], "Частка швидкості бігу, що передається гранаті";
        fuse: f32 = 3.5, [0.5, 10.0], "Запал, с";
        radius: f32 = 6.5, [1.0, 30.0], "Радіус вибуху, м";
        damage: f32 = 150.0, [1.0, 1000.0], "Урон в епіцентрі";
        bounce: f32 = 0.4, [0.0, 0.95], "Пружність відскоку (0 — прилипає)";
    }
}

tuned! {
    /// What one difficulty of bots is like (`BotTuning` holds four, the skill in between
    /// goes from one to the next in a straight line). Angles in radians.
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    pub struct BotLevel {
        reaction: f32 = 0.5, [0.05, 3.0], "Від того, як помітив, до першого пострілу, с";
        notice_base: f32 = 0.55, [0.02, 3.0], "Помітити ціль просто перед собою, с";
        notice_per_m: f32 = 0.027, [0.0, 0.2], "…і ще на кожен метр, с";
        fov_deg: f32 = 61.0, [20.0, 90.0], "Половина поля зору, градуси";
        max_sight: f32 = 67.0, [10.0, 400.0], "Бачить не далі, м";
        hearing: f32 = 25.0, [0.0, 150.0], "Чує постріли в радіусі, м";
        footsteps: f32 = 5.7, [0.0, 40.0], "Чує кроки в радіусі, м";
        aim_initial: f32 = 0.21, [0.0, 1.0], "Похибка прицілу, коли щойно взяв ціль";
        aim_settle: f32 = 1.5, [0.05, 20.0], "Як швидко похибка сходить, 1/с";
        aim_wobble: f32 = 0.049, [0.0, 0.5], "Тремтіння рук, що лишається завжди";
        track_lag: f32 = 0.164, [0.0, 1.0], "Ціль, що рухається, бачить там, де вона була стільки с тому";
        fire_tolerance: f32 = 0.137, [0.005, 0.5], "Стріляє, коли приціл ближче до цілі за цей кут";
        turn_speed: f32 = 5.15, [0.5, 30.0], "Швидкість повороту, рад/с";
        ads_distance: f32 = 20.0, [0.0, 200.0], "Цілиться в приціл далі, м";
        head_bias: f32 = 0.07, [0.0, 1.0], "Куди цілиться: 0 — груди, 1 — голова";
        memory: f32 = 2.85, [0.1, 20.0], "Пам'ятає ціль, що зникла, с";
        recoil_control: f32 = 0.44, [0.0, 1.0], "Як тримає віддачу (0..1)";
        burst: f32 = 0.8, [0.05, 3.0], "Довжина черги з автомата, с";
        burst_pause: f32 = 0.27, [0.05, 3.0], "Пауза між чергами, с";
        fire_ramp: f32 = 1.2, [0.0, 5.0], "За скільки с від першого пострілу темп черг сягає повного";
        read_lag: f32 = 0.4, [0.02, 2.0], "Як довго читає, куди змінила рух ціль, с";
        lead: f32 = 0.64, [0.0, 1.5], "Наскільки повно бере упередження (0..1)";
    }
}

/// Bots by difficulty: four levels (skill 0.1, 0.4, 0.7, 1.0), anything between taken
/// from the two around it in a straight line (below the first: as the first).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BotTuning {
    pub easy: BotLevel,
    pub normal: BotLevel,
    pub hard: BotLevel,
    pub veteran: BotLevel,
    /// Each bot's own difference from the server's skill, ± this.
    pub spread: f32,
}

/// The skill each of `BotTuning`'s levels stands for.
pub const BOT_LEVELS: [f32; 4] = [0.1, 0.4, 0.7, 1.0];

impl Default for BotTuning {
    fn default() -> Self {
        let normal = BotLevel::default();
        BotTuning {
            easy: BotLevel {
                reaction: 0.85,
                notice_base: 0.8,
                notice_per_m: 0.04,
                fov_deg: 54.0,
                max_sight: 52.0,
                hearing: 17.0,
                footsteps: 4.0,
                aim_initial: 0.35,
                aim_settle: 0.9,
                aim_wobble: 0.15,
                track_lag: 0.19,
                fire_tolerance: 0.19,
                turn_speed: 3.0,
                ads_distance: 27.0,
                head_bias: 0.0,
                memory: 1.9,
                recoil_control: 0.2,
                burst: 1.0,
                burst_pause: 0.22,
                fire_ramp: 1.2,
                read_lag: 0.5,
                lead: 0.55,
            },
            hard: BotLevel {
                reaction: 0.45,
                notice_base: 0.5,
                notice_per_m: 0.025,
                fov_deg: 63.0,
                max_sight: 70.0,
                hearing: 26.0,
                footsteps: 6.0,
                aim_initial: 0.19,
                aim_settle: 2.2,
                aim_wobble: 0.036,
                track_lag: 0.16,
                fire_tolerance: 0.128,
                turn_speed: 5.5,
                ads_distance: 19.0,
                head_bias: 0.09,
                memory: 3.0,
                recoil_control: 0.48,
                burst: 0.77,
                burst_pause: 0.27,
                fire_ramp: 0.0,
                read_lag: 0.38,
                lead: 0.66,
            },
            veteran: BotLevel {
                reaction: 0.4,
                notice_base: 0.45,
                notice_per_m: 0.022,
                fov_deg: 64.5,
                max_sight: 74.0,
                hearing: 28.0,
                footsteps: 6.5,
                aim_initial: 0.13,
                aim_settle: 2.8,
                aim_wobble: 0.036,
                track_lag: 0.154,
                fire_tolerance: 0.12,
                turn_speed: 6.0,
                ads_distance: 17.0,
                head_bias: 0.12,
                memory: 3.2,
                recoil_control: 0.54,
                burst: 0.6,
                burst_pause: 0.29,
                fire_ramp: 0.0,
                read_lag: 0.36,
                lead: 0.69,
            },
            normal,
            spread: 0.05,
        }
    }
}

impl BotTuning {
    pub fn clamp_all(&mut self) {
        for l in [
            &mut self.easy,
            &mut self.normal,
            &mut self.hard,
            &mut self.veteran,
        ] {
            l.clamp_all();
        }
        self.spread = ClampVal::clamp_to(self.spread, 0.0, 0.3);
    }

    /// The level for a skill 0..1, in between taken in a straight line.
    pub fn at(&self, skill: f32) -> BotLevel {
        let levels = [&self.easy, &self.normal, &self.hard, &self.veteran];
        let s = if skill.is_finite() { skill } else { 0.4 };
        let i = BOT_LEVELS
            .windows(2)
            .position(|w| s < w[1])
            .unwrap_or(BOT_LEVELS.len() - 2);
        let k = ((s - BOT_LEVELS[i]) / (BOT_LEVELS[i + 1] - BOT_LEVELS[i])).clamp(0.0, 1.0);
        levels[i].mix(levels[i + 1], k)
    }
}

impl BotLevel {
    /// This level `k` of the way (0..1) to `o`.
    fn mix(&self, o: &BotLevel, k: f32) -> BotLevel {
        let m = |a: f32, b: f32| a + (b - a) * k;
        BotLevel {
            reaction: m(self.reaction, o.reaction),
            notice_base: m(self.notice_base, o.notice_base),
            notice_per_m: m(self.notice_per_m, o.notice_per_m),
            fov_deg: m(self.fov_deg, o.fov_deg),
            max_sight: m(self.max_sight, o.max_sight),
            hearing: m(self.hearing, o.hearing),
            footsteps: m(self.footsteps, o.footsteps),
            aim_initial: m(self.aim_initial, o.aim_initial),
            aim_settle: m(self.aim_settle, o.aim_settle),
            aim_wobble: m(self.aim_wobble, o.aim_wobble),
            track_lag: m(self.track_lag, o.track_lag),
            fire_tolerance: m(self.fire_tolerance, o.fire_tolerance),
            turn_speed: m(self.turn_speed, o.turn_speed),
            ads_distance: m(self.ads_distance, o.ads_distance),
            head_bias: m(self.head_bias, o.head_bias),
            memory: m(self.memory, o.memory),
            recoil_control: m(self.recoil_control, o.recoil_control),
            burst: m(self.burst, o.burst),
            burst_pause: m(self.burst_pause, o.burst_pause),
            fire_ramp: m(self.fire_ramp, o.fire_ramp),
            read_lag: m(self.read_lag, o.read_lag),
            lead: m(self.lead, o.lead),
        }
    }
}

tuned! {
    /// Killstreaks: how many kills each takes and how strong it is.
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    #[serde(default)]
    pub struct StreakTuning {
        uav_kills: u16 = 3, [1.0, 100.0], "Радар: вбивств поспіль, щоб отримати";
        airstrike_kills: u16 = 6, [1.0, 100.0], "Авіаудар: вбивств поспіль";
        artillery_kills: u16 = 9, [1.0, 100.0], "Артилерія: вбивств поспіль";
        heli_kills: u16 = 12, [1.0, 100.0], "Гелікоптер: вбивств поспіль";
        fpv_kills: u16 = 15, [1.0, 100.0], "FPV-дрон: вбивств поспіль";
        bomber_kills: u16 = 18, [1.0, 100.0], "Дрон-бомбер: вбивств поспіль";
        nrk_kills: u16 = 21, [1.0, 100.0], "НРК: вбивств поспіль";

        uav_time: f32 = 30.0, [3.0, 300.0], "Радар: тривалість, с";

        airstrike_bombs: u8 = 9, [1.0, 40.0], "Авіаудар: кількість бомб";
        airstrike_radius: f32 = 7.0, [1.0, 30.0], "Авіаудар: радіус вибуху бомби, м";
        airstrike_damage: f32 = 190.0, [1.0, 1000.0], "Авіаудар: урон бомби в епіцентрі";
        airstrike_delay: f32 = 2.6, [0.0, 15.0], "Авіаудар: затримка до першої бомби, с";

        artillery_shells: u8 = 14, [1.0, 60.0], "Артилерія: кількість снарядів";
        artillery_radius: f32 = 5.5, [1.0, 30.0], "Артилерія: радіус вибуху снаряда, м";
        artillery_damage: f32 = 150.0, [1.0, 1000.0], "Артилерія: урон снаряда в епіцентрі";
        artillery_spread: f32 = 9.0, [1.0, 50.0], "Артилерія: розкид по площі, м";
        artillery_delay: f32 = 3.0, [0.0, 15.0], "Артилерія: затримка до першого снаряда, с";
        artillery_interval: f32 = 0.32, [0.02, 3.0], "Артилерія: інтервал між снарядами, с";

        heli_time: f32 = 50.0, [5.0, 300.0], "Гелікоптер: тривалість, с";
        heli_health: f32 = 1500.0, [1.0, 20000.0], "Гелікоптер: здоров'я";
        heli_damage: f32 = 22.0, [1.0, 500.0], "Гелікоптер: урон кулі";
        heli_fire_interval: f32 = 0.11, [0.02, 3.0], "Гелікоптер: інтервал між пострілами, с";
        heli_spread: f32 = 0.045, [0.0, 0.5], "Гелікоптер: розкид куль (радіани)";

        fpv_time: f32 = 30.0, [3.0, 300.0], "FPV-дрон: батарея, с";
        fpv_health: f32 = 40.0, [1.0, 5000.0], "FPV-дрон: здоров'я";
        fpv_speed: f32 = 20.0, [2.0, 80.0], "FPV-дрон: крейсерська швидкість (W), м/с";
        fpv_boost: f32 = 32.0, [2.0, 100.0], "FPV-дрон: швидкість з газом (Shift), м/с";
        fpv_blast_radius: f32 = 6.5, [1.0, 30.0], "FPV-дрон: радіус вибуху, м";
        fpv_blast_damage: f32 = 230.0, [1.0, 2000.0], "FPV-дрон: урон вибуху в епіцентрі";
        fpv_crash_speed: f32 = 3.0, [0.5, 50.0], "FPV-дрон: швидкість удару, від якої він вибухає, м/с";
        fpv_arm_time: f32 = 0.7, [0.0, 10.0], "FPV-дрон: зведення заряду після злету, с";

        bomber_time: f32 = 45.0, [5.0, 300.0], "Дрон-бомбер: тривалість, с";
        bomber_health: f32 = 220.0, [1.0, 10000.0], "Дрон-бомбер: здоров'я";
        bomber_speed: f32 = 11.0, [1.0, 60.0], "Дрон-бомбер: швидкість, м/с";
        bomber_bombs: u8 = 6, [1.0, 40.0], "Дрон-бомбер: кількість бомб";
        bomber_cooldown: f32 = 0.9, [0.05, 10.0], "Дрон-бомбер: пауза між скидами, с";
        bomber_drop_radius: f32 = 5.0, [1.0, 30.0], "Дрон-бомбер: радіус вибуху бомби, м";
        bomber_drop_damage: f32 = 175.0, [1.0, 2000.0], "Дрон-бомбер: урон бомби в епіцентрі";

        nrk_time: f32 = 60.0, [5.0, 600.0], "НРК: тривалість, с";
        nrk_health: f32 = 700.0, [1.0, 20000.0], "НРК: здоров'я";
        nrk_speed: f32 = 5.0, [0.5, 20.0], "НРК: швидкість, м/с";
        nrk_damage: f32 = 20.0, [1.0, 500.0], "НРК: урон кулі";
        nrk_fire_interval: f32 = 0.1, [0.02, 3.0], "НРК: інтервал між пострілами, с";
        nrk_spread: f32 = 0.022, [0.0, 0.5], "НРК: розкид куль (радіани)";
    }
}

impl GrenadeTuning {
    /// Approximate max throw distance on flat ground (45°), metres.
    pub fn max_range(&self, gravity: f32) -> f32 {
        self.throw_speed * self.throw_speed / gravity.max(0.1)
    }
}

impl WeaponStats {
    pub fn fire_interval(&self) -> f32 {
        60.0 / self.rpm.max(1.0)
    }

    pub fn damage_at(&self, dist: f32) -> f32 {
        if dist <= self.range_near {
            self.damage_max
        } else if dist >= self.range_far {
            self.damage_min
        } else {
            let t = (dist - self.range_near) / (self.range_far - self.range_near).max(0.01);
            self.damage_max + (self.damage_min - self.damage_max) * t
        }
    }

    /// Factory defaults: the base table plus class-specific handling ("heavy LMG", "snappy pistol").
    pub fn from_def(d: &WeaponDef) -> WeaponStats {
        // (weight kg, sprint mult, sprint-out s, swap s, ramp, max ramp, recover, first shot, sway, crouch, prone, spread recover)
        let (
            weight,
            sprint,
            sprint_out,
            swap,
            ramp,
            max_ramp,
            recover,
            first,
            sway,
            crouch,
            prone,
            srec,
        ) = match d.class {
            WeaponClass::Rifle => (
                3.6, 0.96, 0.25, 0.55, 0.03, 1.5, 3.0, 1.0, 1.0, 0.8, 0.6, 8.0,
            ),
            WeaponClass::Smg => (
                2.7, 1.0, 0.15, 0.45, 0.02, 1.4, 4.0, 1.0, 0.8, 0.85, 0.7, 10.0,
            ),
            // heavy: slow to move and aim, recoil builds over a long burst, steady on a bipod
            WeaponClass::Lmg => (
                8.0, 0.84, 0.5, 0.95, 0.04, 1.8, 1.5, 0.7, 1.5, 0.65, 0.35, 5.0,
            ),
            WeaponClass::Shotgun => (
                3.6, 0.96, 0.3, 0.6, 0.0, 1.0, 5.0, 1.0, 1.0, 0.85, 0.7, 12.0,
            ),
            WeaponClass::Sniper => (6.0, 0.9, 0.5, 0.8, 0.0, 1.0, 2.0, 1.0, 1.6, 0.75, 0.5, 6.0),
            WeaponClass::Pistol => (
                1.0, 1.05, 0.1, 0.35, 0.05, 1.5, 6.0, 1.0, 0.7, 0.9, 0.8, 12.0,
            ),
            WeaponClass::Marksman => (
                4.8, 0.93, 0.35, 0.65, 0.0, 1.0, 3.0, 1.0, 1.2, 0.75, 0.55, 7.0,
            ),
            // a tube on the shoulder: slow to bring up, steadier lying down
            WeaponClass::Launcher => (5.0, 0.92, 0.4, 0.85, 0.0, 1.0, 2.0, 1.0, 1.1, 0.8, 0.6, 8.0),
        };
        // the heavy ones are heavier still
        let weight = match d.id {
            WeaponId::Barrett => 11.0,
            WeaponId::Alligator => 14.0,
            WeaponId::Crossbow => 3.0,
            _ => weight,
        };
        WeaponStats {
            damage_max: d.damage_max,
            damage_min: d.damage_min,
            range_near: d.range_near,
            range_far: d.range_far,
            head_mult: d.head_mult,
            rpm: d.rpm,
            auto: d.auto,
            pellets: d.pellets,
            mag: d.mag,
            reserve: d.reserve,
            reload_time: d.reload_time,
            swap_time: swap,
            hip_spread: d.hip_spread,
            ads_spread: d.ads_spread,
            move_spread: d.move_spread,
            shot_spread: d.shot_spread,
            spread_recover: srec,
            ads_time: d.ads_time,
            ads_zoom: d.ads_zoom,
            sway,
            recoil_v: d.recoil_v,
            recoil_h: d.recoil_h,
            first_shot_mult: first,
            recoil_ramp: ramp,
            recoil_max_ramp: max_ramp,
            recoil_recover: recover,
            crouch_recoil: crouch,
            prone_recoil: prone,
            weight,
            move_mult: d.move_mult,
            sprint_mult: sprint,
            sprint_out_time: sprint_out,
        }
    }

    /// Recoil multiplier for the `n`-th consecutive shot (0 = first).
    pub fn recoil_scale(&self, n: u32) -> f32 {
        if n == 0 {
            self.first_shot_mult
        } else {
            (1.0 + self.recoil_ramp * n as f32).min(self.recoil_max_ramp)
        }
    }
}

/// The battle royale's load: how much a player carries, and what each thing weighs (in
/// the same units: a round of rifle ammo 0.5, a medkit 10).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrTuning {
    /// With no backpack, and with one of level 1, 2, 3.
    pub capacity: [f32; 4],
    /// More while a vest is worn.
    pub vest_bonus: f32,
    /// A round of each kind of ammunition (`AmmoType` order: pistol, SMG, rifle, shotgun,
    /// sniper, machine gun, rocket, bolt).
    pub ammo: [f32; 8],
    pub medkit: f32,
    pub bandage: f32,
    pub drink: f32,
    pub frag: f32,
    pub molotov: f32,
    pub smoke: f32,
    pub flash: f32,
    /// A spare sight of level 1..4 (red dot, 2×, 4×, 8×), and a spare attachment by kind
    /// (suppressor, compensator, extended magazine, grip). On a gun they weigh nothing.
    pub sights: [f32; 4],
    pub mods: [f32; 4],
}

impl Default for BrTuning {
    fn default() -> Self {
        BrTuning {
            capacity: [50.0, 150.0, 200.0, 250.0],
            vest_bonus: 50.0,
            ammo: [0.35, 0.4, 0.5, 1.2, 1.0, 0.5, 15.0, 1.5],
            medkit: 10.0,
            bandage: 2.0,
            drink: 4.0,
            frag: 10.0,
            molotov: 10.0,
            smoke: 8.0,
            flash: 6.0,
            sights: [2.0, 3.0, 4.0, 5.0],
            mods: [3.0, 2.0, 3.0, 2.0],
        }
    }
}

impl BrTuning {
    fn clamp_all(&mut self) {
        for c in &mut self.capacity {
            *c = c.clamp(1.0, 10_000.0);
        }
        self.vest_bonus = self.vest_bonus.clamp(0.0, 10_000.0);
        for v in self
            .ammo
            .iter_mut()
            .chain(self.sights.iter_mut())
            .chain(self.mods.iter_mut())
            .chain([
                &mut self.medkit,
                &mut self.bandage,
                &mut self.drink,
                &mut self.frag,
                &mut self.molotov,
                &mut self.smoke,
                &mut self.flash,
            ])
        {
            *v = v.clamp(0.0, 1000.0);
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Tuning {
    pub movement: MoveTuning,
    pub grenade: GrenadeTuning,
    pub streaks: StreakTuning,
    /// How bots play at each difficulty.
    pub bots: BotTuning,
    /// The battle royale's load.
    pub br: BrTuning,
    /// Keyed by [`WeaponId::key`] for readable configs.
    pub weapons: BTreeMap<String, WeaponStats>,
    /// Fast lookup by weapon id, rebuilt by [`Tuning::finalize`].
    #[serde(skip)]
    cache: Vec<WeaponStats>,
}

fn default_weapons() -> &'static Vec<WeaponStats> {
    static D: OnceLock<Vec<WeaponStats>> = OnceLock::new();
    D.get_or_init(|| WEAPONS.iter().map(WeaponStats::from_def).collect())
}

impl Default for Tuning {
    fn default() -> Self {
        let weapons = WEAPONS
            .iter()
            .map(|d| (d.id.key().to_string(), WeaponStats::from_def(d)))
            .collect();
        let mut t = Tuning {
            movement: MoveTuning::default(),
            grenade: GrenadeTuning::default(),
            streaks: StreakTuning::default(),
            bots: BotTuning::default(),
            br: BrTuning::default(),
            weapons,
            cache: Vec::new(),
        };
        t.finalize();
        t
    }
}

impl Tuning {
    /// Validates everything (ranges, missing/unknown weapons) and rebuilds the lookup cache.
    /// Must be called after deserializing.
    pub fn finalize(&mut self) {
        self.movement.clamp_all();
        self.grenade.clamp_all();
        self.streaks.clamp_all();
        self.bots.clamp_all();
        self.br.clamp_all();
        self.weapons.retain(|k, _| WeaponId::from_key(k).is_some());
        for d in WEAPONS.iter() {
            self.weapons
                .entry(d.id.key().to_string())
                .or_insert_with(|| WeaponStats::from_def(d));
        }
        for w in self.weapons.values_mut() {
            w.clamp_all();
            if w.range_far < w.range_near {
                w.range_far = w.range_near;
            }
        }
        self.cache = WeaponId::all()
            .map(|id| self.weapons[id.key()].clone())
            .collect();
    }

    pub fn weapon(&self, id: WeaponId) -> &WeaponStats {
        if self.cache.len() == WEAPONS.len() {
            &self.cache[id as usize]
        } else {
            &default_weapons()[id as usize]
        }
    }

    /// How high a jump lifts the feet with the tuned jump and gravity (1.36 m by default).
    pub fn jump_height(&self) -> f32 {
        let m = &self.movement;
        m.jump_speed * m.jump_speed / (2.0 * m.gravity.max(0.1))
    }

    /// The most a jump and the kicks off walls that may follow it can lift the feet.
    pub fn air_rise(&self) -> f32 {
        let m = &self.movement;
        let kicks = if m.wall_jump_kick > 0.0 {
            m.wall_jumps.floor().max(0.0)
        } else {
            0.0
        };
        self.jump_height() * (1.0 + kicks * m.wall_jump_up * m.wall_jump_up)
    }

    /// Movement speed multiplier for a weapon (and the max sprint speed it allows).
    pub fn max_sprint_speed(&self) -> f32 {
        let best = self
            .cache
            .iter()
            .map(|w| w.move_mult * w.sprint_mult)
            .fold(1.0f32, f32::max);
        self.movement.sprint_speed * best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_cover_all_weapons() {
        let t = Tuning::default();
        for id in WeaponId::all() {
            assert_eq!(t.weapon(id).mag, id.def().mag);
        }
        // the LMG is heavier and slower than an SMG
        let lmg = t.weapon(WeaponId::Negev);
        let smg = t.weapon(WeaponId::Mp7);
        assert!(
            lmg.weight > smg.weight && lmg.move_mult < smg.move_mult && lmg.ads_time > smg.ads_time
        );
    }

    #[test]
    fn finalize_clamps_and_repairs() {
        let mut t = Tuning::default();
        t.movement.walk_speed = -5.0;
        t.weapons.get_mut("uar15").unwrap().rpm = f32::NAN;
        t.weapons.remove("ak12");
        t.weapons.insert("laser".into(), WeaponStats::default());
        t.finalize();
        assert_eq!(t.movement.walk_speed, 0.5);
        assert_eq!(t.weapon(WeaponId::Uar15).rpm, 10.0);
        assert_eq!(t.weapon(WeaponId::Ak12).mag, 30);
        assert!(!t.weapons.contains_key("laser"));
    }

    #[test]
    fn bincode_roundtrip() {
        let t = Tuning::default();
        let bytes = bincode::serialize(&t).unwrap();
        let mut back: Tuning = bincode::deserialize(&bytes).unwrap();
        back.finalize();
        assert_eq!(back.weapon(WeaponId::Pkm), t.weapon(WeaponId::Pkm));
    }

    #[test]
    fn recoil_ramps_up_for_lmg() {
        let t = Tuning::default();
        let l = t.weapon(WeaponId::Negev);
        assert!(l.recoil_scale(20) > l.recoil_scale(1));
        assert!(l.recoil_scale(1000) <= l.recoil_max_ramp);
    }
}
