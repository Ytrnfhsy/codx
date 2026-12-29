# CLAUDE.md — Toon Warfare

Мультиплеєрний FPS на Rust: клієнт на macroquad, авторитарний виділений сервер, UDP.
Мова розмови й документів — українська; повідомлення комітів і коментарі в коді — англійською.

## Де що лежить

Workspace з трьох крейтів (`Cargo.toml`), бінарники `toon-warfare` і `toon-server`:

- `crates/shared` (`toon_shared`) — те, що мусить бути однаковим на клієнті й сервері: фізика,
  зброя, карти, рейкасти, інвентар, протокол (`protocol.rs`, `net.rs`), `consts.rs`
  (`PROTOCOL_VERSION`), `protocol.lock`.
- `crates/server` (`toon_server`) — гра на сервері (`game/`, `br/`, боти, лут, адмінка
  `admin.rs`, майстер `master.rs`, самооновлення `update.rs`), `examples/bench.rs`, тести в
  `tests/` (золоті числа в `tests/golden/`).
- `crates/client` (`toon_client`) — рендер, HUD (`hud/`), меню, мережа клієнта, оновлювач.
- `vendor/macroquad` — macroquad 0.4.16 з нашими правками; усі правки перелічено у
  `vendor/PATCHES.md`, підключено через `[patch.crates-io]`.
- `tools/` — скрипти перевірок і замірів, `deploy/` — systemd-служби, `assets/`, `.config/nextest.toml`.

Читати перед роботою: `docs/STYLE.md` (стиль, іменування, тести, мережа й детермінізм),
`docs/PERF.md` (як міряти й що виміряно), `PLAN.md` (план і стан задач), `vendor/PATCHES.md`,
посібник `docs/GUIDE.md` (укр.) і `docs/GUIDE.en.md` (англ.) — змінюєш поведінку, оновлюй обидва.
Задум «Каньйону» — `docs/maps/canyon.md`.

## Команди перевірок

Системні бібліотеки для збірки на Linux: `libasound2-dev libx11-dev libxi-dev libgl1-mesa-dev`.

```sh
cargo fmt
cargo build --release
cargo clippy --workspace --all-targets -- -D warnings   # так само, як у CI
cargo test --release                                    # усе
cargo nextest run --cargo-profile ci --profile pr       # швидкі, як на PR
cargo nextest run --cargo-profile ci                    # усі, як job `full`
```

- Тести — **завжди release** (або профіль `ci`): числа, таймінги й golden — це release. У debug
  `golden::battle_royale_plays_the_same` падає й на чистому `main` (інша плаваюча кома) — це не
  регресія, але й не привід не дивитись на нього в release.
- Git-хук: `ln -sf ../../tools/pre-commit .git/hooks/pre-commit` (один раз). Перевіряє fmt,
  clippy `-D warnings` і тест `protocol_lock`. `--no-verify` лише коли справді треба.
- Скриншоти клієнта: `tools/screens.sh OUT_DIR` (сам піднімає Xvfb, якщо немає `DISPLAY`),
  порівняння до/після — `tools/screens-diff.sh BEFORE AFTER [DIFF]`.
- Заміри клієнта: `tools/profile-client.sh [OUT_DIR] [SECS]` (`ONLY='canyon|br-field'` — лише
  сцени за маскою), `tools/hud-bench.sh OUT_DIR`, `tools/option-costs.sh [OUT_DIR] [SECS]`,
  мережа — `tools/net-sim.sh OUT_DIR`. Гру перед цим закрити.
- Бенч сервера: `cargo run --release -p toon_server --example bench [-- br64|tdm12]`.
- Golden: `cargo test --release -p toon_server --test golden`;
  перезапис — `GOLDEN_UPDATE=1 cargo test --release -p toon_server --test golden`.

## Наш процес

1. **План → моє «ок» → робота.** Спершу короткий план, чекаєш мого «ок», потім пишеш код.
2. **Окремі логічні коміти** (один крок — один коміт), далі **PR** (лише коли я прошу).
   Оптимізація — окремий коміт із цифрами «після» в `docs/PERF.md`.
3. **Golden переписується окремим комітом** із доказом: хеш ігрового стану до й після
   (перший рядок `crates/server/tests/golden/*.txt`) і пояснення, чому гра змінилась свідомо.
   Рефактор, що нічого не міняє, залишає числа як є.
4. **Зміна протоколу** (`shared/protocol.rs`, `shared/net.rs`): підняти `PROTOCOL_VERSION` у
   `shared/consts.rs` і оновити `protocol.lock`
   (`UPDATE_PROTOCOL_LOCK=1 cargo test -p toon_shared --test protocol_lock`), оновити
   `fuzz`/`net_e2e`.
5. **Тег релізу ставлю я.** Ти не тегаєш і не публікуєш реліз; CI збирає його з тега `v*`.
6. **Майстер** — окремий файл `/opt/toon/master/toon-server` (служба `toon-master`), ігрові
   сервери лежать у `/opt/toon/`; оновлюються окремо (див. GUIDE).
7. **«Каньйон»** (`MapId::Canyon`) не в типовій ротації, доки не зроблено крок 3 плану
   (`docs/maps/canyon.md`, розділ 6); на нього потрапляють лише явно (`--map canyon`, `map canyon`).
8. **Перед замірами FPS на ноутбуці** — попередити мене: «не чіпай ноутбук» (на час заміру
   жодних інших навантажень). Порівнювати «до» і «після» лише на одній машині.
9. **Падіння тесту не списувати на нестабільність без розбору.** Перезапуск — не діагноз:
   знайти причину, показати її. Якщо тест справді нестабільний — окреме виправлення тесту.

## Обмеження, які не обговорюються

- **Детермінізм фізики** (`shared/physics.rs`, `destruct.rs`) — однаковий результат на сервері й
  кожному клієнті: без випадковості без спільного зерна, без порядку ітерації `HashMap` у
  результатах, без залежності від часу кадру.
- **Без алокацій у гарячих циклах** (тік сервера, рендер кадру, снапшоти): буфери
  перевикористовувати, `Vec::new()` у циклі — ні.
- **Слабкі ПК — ціль.** Нова функція має мати дешевий пресет «Низькі» і заміри до/після.
- **Антиволхак:** клієнтові надсилається лише те, що йому дозволено знати
  (`server/src/game/visibility.rs`); не додавай у снапшот чуже розташування «про всяк випадок».
- Сервер авторитетний: клієнт показує відгук, рішення (влучання, підбір, двері, обвіси) за
  сервером, який перевіряє сумісність, місце й відстань.
- `unsafe` заборонено (`deny`), єдиний виняток — `mesh::quad_gl` у клієнті. Новий `allow` лише
  з коментарем навіщо. `vendor/macroquad` міняти в крайньому разі й з описом у `PATCHES.md`.
