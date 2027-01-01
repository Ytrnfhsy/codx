# 🎯 Toon Warfare: the complete guide

[Українською](GUIDE.md) · The game in brief: [README](../README.md).

A multiplayer first-person shooter that plays like **Call of Duty 4: Modern Warfare**
(22 guns from a pistol to an RPG and a bow, killstreaks, aiming down sights, sprinting, crouching and lying prone, grenades,
the knife, health that comes back, a minimap with a radar), but with **cartoon** graphics: big
heads, black outlines and toon lighting.

Written in **Rust**: a native client on [macroquad](https://github.com/not-fl3/macroquad)
(OpenGL 2 / GLES 2, so it runs even on old integrated graphics) and an authoritative
**dedicated server** that anyone can run and administer.

Modes:

* **Siege**: your squad (up to 8 people, filled up to 3 with bots) against waves of bots. Before
  the first wave (15 s) and between waves (20 s) there is a break (shorter once everybody has picked):
  everyone comes back, is healed and resupplied, and takes **one card of three** with `1`, `2` or
  `3` (not picked: the first is taken). Cards last until the siege ends and add up: Iron health
  (+25), Heavy calibre (+15% damage), Plating, Quick hands (reloads), Field medic, Grenadier,
  Marauder; the rare Headhunter, Vampire, Adrenaline and Arsenal (a killstreak now); the epic
  Detonator (a killed enemy blows up among its own) and Reinforcement (+1 respawn). The enemies
  are bandits, quick runners, knights with a machine gun, elf snipers and goblin bombers (they
  blow up when killed), each told by its character. From the second wave on there may be **zombies**:
  they have no guns, walk straight at whoever is nearest and hit with their hands. The blow lands
  0.4 s after the swing: time for a step back. Their heads are big and easy to hit, so a headshot
  does only ×1.5, whatever the gun. Shot from in front, a zombie falls on its back if the ground
  behind it is level and free. From the fourth wave on there is now and then an **armed zombie**:
  slow, a poor shot in short bursts, and it does not claw. Every **fifth wave has a boss** (+1 respawn
  and a killstreak for everyone), and from the third on some waves are odd: a runner rush, a
  swarm, fireworks, a **zombie horde**, the iron guard, a golden one (score ×2). A death in a wave costs one **shared
  respawn** (3 to begin with, +1 for each other person); with no people standing and none left it
  is over. A wave lasts up to 4 minutes: after that the enemy falls back and the squad loses a
  respawn. The last three enemies show on the minimap. At most 10 attackers are on the field at
  once (+2 for each other person, 20 at the very most): a big wave is longer, not heavier on the
  computer.
* **Gun Game**: every kill gives the next gun of a ladder of 16; the last kill, the 17th, is with
  the **knife**. A knife kill also takes its victim one step down. There are no grenades, no guns
  to pick up and no killstreaks; a side's score is its best player's step.
* **Domination**: points A, B and C (where Sabotage has its bases and its bomb). Stand on one with
  no enemy there: 7 s for a neutral point, twice that for an enemy's (it becomes neutral first);
  two take it half as fast again, three twice as fast. Each point you hold gives 1 point every
  5 s; 120 points win, or being ahead when the time (12 min) is up. The points show at the top of
  the screen, in the world through walls, and on the minimap.
* **Two teams, two characters.** In team deathmatch, Sabotage, Gun Game and Domination all of a team are
  the same character and the other team is another one: now zombies against survivors, now cybers
  against electricians. The server draws the pair for every match (not the same twice in a row), and
  it stays to its end. The teams are called so too, and at the start of a round the screen says whom
  you are with and against. Both have the same hitboxes. The character picked in the lobby does not
  count here.
* **Team deathmatch (TDM)**: two teams; the first to reach the kill limit (75 by default), or
  the one with more kills when time runs out, wins.
* **Sabotage**: as in CoD4, one neutral bomb in the middle of the map. Either team picks it up
  and carries it to the **enemy** site (A is the first team's base, B the second's). Planting takes 5 s,
  the bomb timer is 30 s (the round clock stops meanwhile), and the defenders can defuse it
  (5 s), after which the bomb is theirs. A bomb on the ground (its carrier died) can be picked
  up by **either** team. When the round time runs out it goes to **overtime** (sudden death):
  no respawns, and the team that blows up its target, defuses the bomb or wipes out the other
  side wins. Ten seconds before overtime a big countdown "Respawns end in…" runs in the
  middle of the screen with a beep each second (the last three higher and red, the screen's
  edges flashing), and when it starts a siren sounds and an "OVERTIME — NO MORE RESPAWNS"
  banner shows. While the bomb is planted the clock stands and there is no countdown. Over a teammate carrying the bomb you see a bomb icon with "COVER" and the
  distance (even through walls), so the team knows whom to cover; an enemy carrier is not
  marked. The game goes on until a team has won N rounds (2 by default).
* **Battle royale (BR)**: every man for himself on the 2×2 km "Island" (hills, a river with
  bridges, a lake, woods and fields, 4 towns, 11 villages and 2 army bases with a fence,
  barracks, containers and towers on the corners; the zone scales with the map; the places
  are described below) or on the
  "Market". You jump from the plane (the haze thins out high up so you can see where to land;
  the minimap shows where the plane flies), open the parachute, loot, the zone closes in, and
  the last one alive wins. On the map (`M`) you can put a marker (a yellow pin): it shows on the
  minimap and over the ground with its distance, and goes away by itself once you are within
  15 m of it. In the plane you see how many players have not jumped
  yet. Through a sniper or any other magnifying scope the fog draws back (up to 2.5 times
  further), and the server sends the players in the scope's view up to 850 m away. On the scope cross's
  upright is a **yellow holdover mark**: it moves smoothly to where to hold the target for the
  range the rangefinder finds (to whatever the crosshair rests on, a player or a wall, up to
  2 km), worked out from the gun's real ballistics and the current zoom; put the mark on the
  target and the dropping bullet hits. The range is written small by it ("350 m"). Close by
  (up to 100 m) the mark is the centre; when the rangefinder finds nothing there is no mark, and
  "— m". An enemy's range is kept for 2 s (the mark is then thicker, with a lock by it), so
  lifting the barrel over him does not make it jump. The sniper rifles'
  optics are 8×, the Alligator's 8–12× (mouse wheel).
  **Squads** ("Create server" → "Squads": everyone on their own / duos / fours; on a server
  `brsquad <1|2|4>` or `br.squad` in the config). Before the match comes a **warm-up** on the
  island: everybody has a pistol, is back at once after a death, and nothing counts for the score
  or the records; at the top, how long until the plane (`br.warmup`, 60 s from the first player
  by default; no more than 10 s once the server is full). Before the plane takes off the island
  is as new: loot, damage, health and the warm-up's score are reset. Squads come together in the
  main lobby (see "Playing"): the server keeps places for the rest of a squad for 30 s and does
  not start the match before. Once out (or when the round is
  over), `P` or "Play again" in the `Esc` menu goes back to the main lobby and looks for a
  new match at once (a squad's leader looks, the others get ready). Players who picked no squad fill the incomplete ones in
  the order they joined, then bots. Squadmates do not hurt each other, see each other's
  markers, their marks on the map, the squad panel on the left with their health and
  each other on the minimap, and team chat (`Y`) reaches the squad only. A deadly hit while
  somebody in the squad is still on their feet only **knocks the player down**: they crawl,
  cannot shoot and bleed out (~40 s), but hold a **shield** up in front (it lets through only
  15% of the damage from the front, half from elsewhere); a squadmate holding `F` next to them for 5 s picks them
  up with 30 HP (all three numbers are settings: `br.bleed_time`, `br.revive_time`,
  `br.revive_hp`). Finishing off a downed player is a kill for whoever knocked them down. When
  nobody is left on their feet the squad is out; the last squad wins. Bots in squads land
  together, keep close to the leader (a real player) and pick up the downed.
  **Seeing your own.** Every squadmate has their own colour, the same everywhere: you are
  yellow, then blue, green, orange. Over a squadmate in sight there is a marker, an arrow in their
  colour, with the distance under it; the name shows only when they are near the crosshair. The
  marker is HUD, so it shows through walls too. Anyone off the screen gets an arrow on its edge
  with the distance. A knocked-down squadmate: a notice at the top, "<name> is down — 45 m",
  with its own sound (seen through a scope too), a red badge over them ringed in their colour
  with the time left before they bleed out going round it (green while being picked up), a red
  pulsing arrow on the screen's edge, their state and seconds on the minimap and the squad
  panel; then "Being picked up: <name>" or "<name> is lost". The settings have "Squadmates
  through walls (battle royale)": a squadmate's shape in their colour behind walls (off by
  default). None of this is in team deathmatch and Sabotage: there an ally has only their name
  over them in the team's colour, when they are really in sight (not through walls) and within
  60 m (the font follows the screen's height); no arrows, distances or silhouettes, allies are
  on the minimap only.
  Everybody lands with only a **knife** (left mouse button or `V`) and finds everything else.
  **Vehicles**: jeeps stand by every town and village and at the bases, boats on the lake and
  the river (`F`: get in / out). You take the seat by the door you stand at: by the driver's
  door the wheel, by a back door a passenger's; that one taken, the nearest free one (the hint
  says which: «F — at the wheel» / «F — as a passenger»). Inside, `6`/`7`/`8`/`9` move you to
  a free seat (the wheel / front / rear left / rear right). The driver steers (`W`/`S`:
  throttle and brake, `A`/`D`: steering, space: handbrake; the driver cannot shoot), up to
  three passengers can shoot. A jeep does up to ~85 km/h and does not go into deep water; a boat ~58 km/h, on water
  only. Vehicles run enemies over at speed, crash into walls and can be shot or blown up: then
  they explode with whoever is inside. Only a blow head-on hurts: touching something at a slant
  (a wall, a fence, a kerb at up to ~35°) the car slides along it, losing a little speed, and
  only the part of its speed that went across what it touched counts. The body leans with the
  ground under its four wheels (nose and side, smoothly), and so do those sitting in it and the
  camera over its roof (the driver's view also tips with the slope). The island's bridges are
  wooden, two lanes wide (9 m), with no railings; the canyon's highway bridge is stone (10 m):
  a jeep turns round on them.
  **Supply drops**: three times a round (first ~100 s after take-off, then every 2 minutes) a
  crate comes down on a parachute inside the next circle: everyone is told, it shows on the map
  and the minimap, and once it lands red smoke rises over it until it is opened: **hold the use key
  for 1.5 s** (a hit on whoever opens it breaks it off), and it becomes a box like a knocked-out
  player's that anyone may search. Inside are rare things: an 8×
  scope, two of three level III items (vest, helmet, backpack), three medkits and a heavy gun
  (Barrett, Alligator, Negev, RPG-7 or AWM) with ammo. Bots run for it too.
  **Attachments**: a suppressor (a shot is barely heard, bots hear it only close by, and no
  muzzle flash), a compensator (recoil −30 %), an extended magazine (×1.5 rounds) and a grip
  (spread −20 %, recoil −15 %). They go on the gun in your hand or the other one if there is a
  free place (muzzle, magazine, under the barrel; a pistol takes only a suppressor and a
  magazine, a shotgun nothing), otherwise into the backpack with the spare scopes. In the
  inventory (`I`): "On 1 / On 2", "Take attachments off", "Drop"; when you swap a gun, what fits
  moves to the new one.
  **Consumables**: bandages (`B`, 4 s, +15 HP, only up to 75), energy drinks (`N`, 3 s, a store
  of "boost" that slowly heals ~1 HP/s up to 40 HP: the yellow bar over the panel), Molotov
  cocktails (they burst on the first thing they touch and burn for 8 s in a ~3.5 m circle) and
  flashbangs (after 1.5 s they blind whoever sees the flash, the more the closer and the more
  straight they look; bots are blinded too). Hold `G` to pick which one goes into your hand (a
  ring of every grenade: see "Grenades in hand").
  **Red zone**: about every 1.5 minutes (while the circle is still big) an 80–110 m area inside
  it, but not where it is closing to, is marked in red on the map and the minimap, with a
  warning and a countdown. 8 s later shells fall on it for 20 s; roofs and walls protect (a
  blast does not reach behind cover). Bots run from it. The damage outside the zone grows with
  every phase (1 → 15 HP/s). Loot is picked up with the use key (`F`; a gun that
  would replace one in hand by holding `F` a quarter of a second, so you do not swap in passing:
  "Instant weapon swap" in the settings brings back the one-press swap, the time is `swap_hold` in
  settings.json): guns, ammo by calibre
  (pistol, SMG, rifle, buckshot, sniper, machine gun; you can carry it without the gun),
  medkits (they stack, `H` to use, 3 s, +60 HP; a shot or a hit interrupts), vests and helmets
  in three levels (they take 30/40/55 % and 30/45/60 % of the damage until worn out) and
  backpacks in three levels, sights (a
  red dot, 2×, variable 2–4× and 3–8×: the mouse wheel turns the magnification while aiming).
  They go on the gun in your hand, or on the other one if they do not fit this one: a pistol
  takes only a red dot, a shotgun a red dot or 2×, an SMG and a machine gun up to 2–4×, an
  assault rifle any, an RPG a red dot or 2×; sniper and marksman rifles and the crossbow have their own optic and take none, nor does the bow; what fits is shown in the inventory next to
  the gun's name. When you swap a gun, the sight moves to the new one if it fits. Bottom left
  is a panel with the number of medkits, the gear levels, the sight and the ammo. A sight that
  fits no gun in your hands (or is no better) goes into the backpack (if it weighs no more than the room left) and goes on a gun it fits by itself when you pick one up. **`I` is the inventory**:
  guns with their sights, spare sights (put on gun 1 / 2, take off, drop), vest, helmet,
  backpack, medkits and ammo; anything can be dropped in front of you (ammo a box at a time or
  all; medkits, bandages, grenades one at a time; any gun, even the last).
  **The backpack is a grid of cells.** A cell holds a stack of one kind: 6 cells with no
  backpack, 8/10/12 with one of level I/II/III, and 2 more with a vest. Stacks: rifle, SMG,
  pistol and machine gun rounds 60, sniper 20, buckshot 16, arrows and bolts 12, rockets 2,
  medkits 2, bandages 5, energy drinks 3, each kind of grenade 3, a spare sight or attachment
  1. Guns in hand, what is on them and what you wear take no cells. A pick-up tops up a stack
  first, then takes free cells; rounds come as many as fit ("took 25 of 60"), the rest stays on
  the ground, everything else only whole ("Rounds: took 25 of 60 — no room"). The inventory
  (`I`) shows the grid with a number in every cell, "Taken 7 / 10", and the ground near by with
  whether each thing fits; the HUD shows "7/10" by the ammo. Drag a cell onto another to change
  the order they are shown in (the game remembers it; "Tidy up" puts them back by type: rounds →
  medicine → grenades → attachments); drag it onto "The ground near by" to drop the whole cell,
  with `Shift` half of it. The right button on a cell: use (medkit, bandage, drink), put a sight
  or an attachment onto gun 1 / 2, drop 1 / half / all, "Drop N…" (pick how many, the mouse
  wheel too); on a gun: its sight or attachments off into the backpack, drop the gun; on the
  vest, the helmet, the backpack: drop it. **Double click** with the left button: on a backpack
  cell, drops the whole stack; on an attachment on a gun, takes it off into the backpack; on a
  thing in "The ground near by", picks it up. **Attachment cells:** under each gun there is a
  cell for every place it has (sight, muzzle, magazine, grip; what the gun does not take is not
  shown, an empty cell is an outline with the place's icon). Drag an attachment from the
  backpack or the ground onto a cell (green where it can go, red where it cannot), from a cell
  into the backpack (if there is room), onto "The ground near by", or onto the other gun's
  cell. A taken cell is a swap: the old attachment goes into the backpack, or onto the ground
  when there is no room, and you are told. The server checks fit, room and the reach to what
  lies on the ground. Things can be dropped during the warm-up too. When a vest breaks and you carry more than the cells hold, nothing falls
  out, but nothing more can be picked up until you drop some. The backpack does not come off
  while what you carry would not fit without it. Bots carry by the same rules and drop rounds
  for guns they do not have when they are short of cells. The numbers are in `tune br` (to
  change: `tune br.medkit 3`, `tune br.cells.0 8`). A player
  who is out leaves a **box** with everything they had (guns, ammo, gear, sights and
  attachments): `F` to search it, a click takes an item by the usual rules (what does not fit
  or is no better stays; a gun goes into an empty slot or is swapped for the one in your hand,
  which goes into the box; which gun is in your hand can be changed right in the box's window,
  with the slot buttons or `1`/`2`), "Take all" takes all the supplies. An empty box
  disappears; bots search boxes too. Boxes never stand in one another: when several players
  are knocked out on one spot, each next box goes beside the others (1.1 m from other boxes and
  supply crates, on the same floor and not behind a wall).
  Once out, you watch the round **through the eyes of those still in it**: first the one who
  knocked you out (or the nearest), left/right mouse button for the next/previous, `Space` for
  a free camera. While your squad is still in the game you can watch only your squadmates (no
  peeking at the enemy), and the round goes on as long as anyone in your squad still fights,
  even if only bots. Leaving the game in the middle of a round counts as being knocked out (a
  box with your things, a place, a kill for whoever downed you).
  Once you are out, **your report** comes up: "#7 of 64" (or "You are out — your squad plays
  on"), your kills, knocks, assists (a hit within 10 s before somebody else's kill), damage, the
  longest kill, how many times you picked squadmates up (and how many under fire: you or the
  one on the ground was hit while you did), time in the game, metres on foot and driving.
  `K` puts it away to watch on, `L` goes to the lobby, `P` plays again (also in the `Esc` menu;
  `Enter` is the chat's: while the chat is open no key acts on the screens under it). At the
  match's end everybody, those watching too, gets **the same results screen as TDM and
  Sabotage**: the winner at the top (the winners get a gold "WINNER!" banner) and your place;
  the **MVP** on the stand in their own character (kills, damage, pick-ups, squad place);
  **awards**: most kills, most damage, longest kill, best medic, lasted longest (from a minute),
  knocks, squad player, headshots, blasts; **best moments with replays**: the match's last shot
  (the main one), kills from 300+ m, squads wiped out, pick-ups under fire, streaks (3+ kills,
  each within 6 s of the one before). The server records these replays (it sees the whole
  island) and sends them during the final killcam and the results, the main one first; one
  that has not arrived is shown as a card. The battle royale's best player scores 100 a kill,
  40 a knock, 40 an assist, 0.3 a point of damage, 60 a pick-up (+40 under fire) and up to 200
  for the squad's place (all of it for the winners, nothing for the first squad out); the
  winner is not always the MVP. `Tab`: the table with the squad's place, kills, assists and
  damage. At the bottom of your report, the player's
  overall stats on this server (matches, wins, kills, best place). Theoverall stats on this server (matches, wins, kills, best place). The
  server keeps them in `br_stats.json` under the game installation's key, so somebody else's
  name does not give you somebody else's stats.
  Items are picked up from up to 2.3 m away: the one you look at (it is lit with a ring). Jeeps
  cross the river by the bridges. Doors open inwards, and outwards if somebody stands there.
  The battle royale has no teams: the menu only offers "Play" or "Just watch", and you can go
  back from watching to playing at any time through the menu (Esc).
  Every round has its own **weather and time of day**: a clear day, evening, overcast, rain,
  fog or a moonlit night; in rain and fog you (and the bots) see less far. The host picks the
  weather in the menu ("Weather": random or a given one), a dedicated server with `br.weather`
  in its config. In **deep water** (the lake, the sea) you swim: slowly and without shooting,
  and in the shallows you stand up again.
  **Sound has a direction**: shots, footsteps and explosions are heard from where they come.
  The kill feed shows the **distance** of the shot.
  Island houses have **doors**: shut at the start of a round, `F` next to one opens or shuts it
  (it does not shut on a person). Bullets go through wooden doors, and bots open the ones in
  their way.
  What `F` would take now (a gun or supplies on the ground, a box, a supply crate) has a **thin
  light outline**: it does not pulse, and shows only where the thing does, never through walls
  (with outlines turned off as well). Doors and cars are not outlined: the hint below names them.
  A **fall** from more than 6.5 m costs health (not into deep water, not under a parachute).
  In the rain you hear the rain (quieter under a roof), and sounds behind you are a little
  quieter than in front.

![Sabotage on the Market map](screenshot-sab.png)

## Contents

* [Quick start](#quick-start)
* [Controls](#controls)
* [Guns and killstreaks](#guns-and-killstreaks)
* [Gun physics and fine tuning](#gun-physics-and-fine-tuning)
* [Dedicated server](#dedicated-server)
* [Updates](#updates)
* [Administration](#administration)
* [Performance on weak PCs](#performance-on-weak-pcs)
* [Architecture](#architecture)
* [Development and tests](#development-and-tests)

## Quick start

### Ready-made builds

The repository's **Releases** page has archives for Windows, Linux and macOS (Apple Silicon):
`toon-warfare` (the game) and `toon-server` (the dedicated server). A release build finds and
installs updates by itself (see [Updates](#updates)). Builds of a release tag are also under
**Actions → build**.

### Building from source

1. Install Rust: <https://rustup.rs>
2. On Linux only, the system libraries:
   ```sh
   sudo apt install libasound2-dev libx11-dev libxi-dev libgl1-mesa-dev
   ```
3. Build:
   ```sh
   cargo build --release
   ```
   The binaries appear in `target/release/`: `toon-warfare` (`.exe` on Windows) and
   `toon-server`.

### Playing

* **The main lobby**: the game starts in the lobby. At the top the mode (battle royale, team
  deathmatch, sabotage), in the middle your character and squad on podiums (drag it round, the
  wheel brings it closer), on the right your name, character, "Servers by hand", "Host a
  server", settings. The character you pick is seen in the battle royale and in a siege (there the
  squad's people have a blue outline, so as not to be taken for the enemy). The **zombie**,
  the **survivor**, the **rogue** (who tosses a coin in the lobby now and then), the **cyber**
  (who lets a drone out) and the **electrician** (who joins two wires and gets a shock: with a crackle
  and a blue light the bones show twice for a moment) have bigger heads:
  easier to hit, but a headshot does only ×1.5, whatever the gun; lying down their heads show a
  little higher than the others'. Shots go through the rogue's cloak, the edges of the hood
  and the tools on the electrician's belt. On the left the **squad** (up to 4; it works through the public list):
  * who is in it: ★ the leader, "ready / not ready", "in a match", "no connection" (the game
    closed or the internet went: in 8 s the lead passes to the next one, in 2 minutes they drop
    out of the squad; back sooner, they are still in it) and their ping to the closest server;
  * the leader has ★ (make leader) and ✕ (put out of the squad) next to each; "+" adds a friend;
  * the **squad code** (`ABC-123`): tell it to a friend, they type it into "A friend's code" and
    press "Join" (no more than 5 tries a minute, so it cannot be guessed);
  * **"Fill with strangers"** (the leader decides): on, other players take the squad's empty
    places on the server; off, a **closed squad** plays with as many as it has;
  * the **"Friends"** tab (kept on this computer: who is in the lobby, in a match, offline) and
    **"In the lobby"** (everybody in the lobby now), with "Invite". Only somebody in the lobby
    can be asked; whoever went into a match before answering sees it when back. Invitations show
    as a bar at the top of any page of the menu: "Accept" / "No", for 60 s.

  Point at a name to see its tag (`Oleh #a3f9`; namesakes show theirs anyway), the same for an
  installation of the game: yours is on the right. The leader picks the mode, the others press
  **"READY"**. The leader's **"PLAY"**: the list looks for a server for the whole squad: that
  mode, the same version, no password, room for all, in the battle royale one still warming up;
  of several, the one whose worst ping in the squad is lowest, rather one with people on it.
  While it looks, everybody in the squad sees "Searching… 0:23": the leader can "Cancel", the
  others "Leave the squad". Somebody not ready yet: the search waits up to 30 s, and the leader
  sees for whom ("Waiting for Oleh to be ready"); given up, it says so. Alone, with no squad,
  nobody waits for anybody: the search starts at once. A server found: the squad goes there by
  itself and ends up together (one squad, in the team modes one team); the server keeps places
  for those on their way for 30 s. Nothing: "No server with room", why (no servers on the list;
  some, but of another version of the game; none plays this mode; only ones with a password;
  nowhere with room for the whole squad; every battle royale already under way) and "Play with
  bots on a server of your own". When waiting would not help (no servers, version or mode) the
  list says so at once; when it might (room is made, a new warm-up starts) it looks for up to
  30 s.
* A list of an older version (v0.23) does not look for servers itself: "PLAY" then asks the
  servers from the game and takes the whole squad there.
* **In a match**: `Esc`, "Leave the match" leads back to the lobby, the squad stays. Out of a
  battle royale or the round over: `P` or "Play again" (the squad looks for a new match at
  once) or `L` / "To the lobby" (with the mouse too on the results screen).
* Without the public list (none set, or down) "PLAY" asks the known servers itself and picks
  the closest; there is no squad then.
* An older version of the game sees "Update the game" from a newer list or server: the Update
  button in the menu.
* **Join by hand**: "Servers by hand", then enter a name and the server's address (`IP:port`, the default
  port is `27015`, a domain name works too) → "Connect". "Find servers" lists your favourites,
  the public server list, the local network and recent servers.
* **Host a server from the game**: "Create server" → set the mode, map, bots, RCON password →
  "Start". Friends join at your IP (the menu shows the local address). To play over the
  internet, open/forward the port (see below).
* **Favourite servers**: the star ☆ next to the address on the main screen adds the server to
  your favourites, and in "Find servers" favourites come first (even those not answering right
  now, so they can be removed). Servers can be added there by IP or domain name too. A domain
  stays a domain.
* **Text fields** (address, name, password, chat): `Ctrl+V` (or `Shift+Insert`) pastes from the
  clipboard, and a held `Backspace` keeps deleting.
* **Language**: Ukrainian or English: "Settings" → "Мова / Language" (or `--lang uk|en`). On the
  first start the system's language is used. The server talks to every player in their own
  language (messages, refusals, victories), so people with different languages can play on one
  server.
* No friends around? Servers have **bots**: they fill the teams up to the set number of players
  and leave by themselves when people join.

### Experience, medals and today's challenges

On the right of the lobby are your rank, three **challenges of the day** (new every day, the same
for everybody) and, on a screen taller than about 860 pixels, records and medals. Score in a match
is experience; so are medals (First blood, Revenge, Longshot from 35 m, Blade, On the edge, Boss
slayer…), a match played to its end (+100), a challenge (+250) and all three in a day (+500, more
for days in a row). It changes and unlocks nothing in the game: no server knows of it, it is all in
`progress.json` next to the settings.

**"Play with bots now"** in the lobby starts the chosen mode at once on a server of your own: no
side to pick, no "Ready" to wait for, another arena every time.

### Bots and difficulty

Difficulty is set from 0 to 1 or by name: `easy` (0.1), `normal` (0.4, the default), `hard`
(0.7), `veteran` (1.0). Each bot strays ±0.05 from the overall level, and a change in the admin
panel (`set botskill hard`) takes effect at once, without a restart. The scoreboard (`Tab`)
names the current level: "… · Bots: normal".

* **They only see in front of them** (a 100–130° field of view) and notice an enemy **not at
  once**: later if they are far away, at the edge of the view, crouching, lying or standing
  still; sooner if they shoot. An enemy behind their back is not seen. They **hear** shots and
  footsteps (but not the quiet shots of a bow or a crossbow) and turn towards the sound. **A
  threat close by is noticed whatever they are busy with** (racing for the bomb, running from
  the zone, looting): an enemy within 10 m moving or shooting, from any side, and whoever hit
  them, from anywhere they can be seen. One standing still and silent behind them can sneak up.
  Nobody shoots from the water: a swimming bot that sees an enemy makes for the nearest land.
* **They see a player as late as their network**: where the player was their ping and
  interpolation delay ago, as late as the player sees the bot. A bot's shot at a player counts
  in that same past (as a player's shot counts in the world their client showed). Bots among
  themselves: no delay.
* **They miss**: the first shots after noticing mostly go to a side, and both the aim and
  the pace (short bursts with long pauses at first) pick up; easy
  bots have a large error that never goes away (a shaking hand), a slow reaction, they lag
  behind a moving target and hold recoil worse. Recoil and the spread while moving work on bots
  just as on players.

Measured in tests (`bot_skill.rs`, `bot_ttk.rs`): a bot with an assault rifle, a player standing
20 m off, times from when the bot noticed them (a good network / Wi-Fi):

| | easy | normal | hard | veteran |
|---|---|---|---|---|
| first shot | 1.0 s | 0.5 s | 0.43 s | 0.4 s |
| kills (median) | 4-7 s, half not within 10 s | 1.9 / 1.9 s | 1.2 / 1.5 s | 0.9 / 1.1 s |
| fastest | 2.2 s | 1.5 s | 0.8 s | 0.6 s |
| hits of the first 5 shots / of all | 5-7% / 7% | 16% / 35% | 15% / 33% | 40% / 50% |

Every bot number is in the config's `tuning.bots` (`tune bots`): four levels, anything between
in proportion; `tune bots.normal.reaction 0.55` changes one number of one level, `bots.spread`
each bot's spread, `tune reset bots` brings the factory ones back.

### Where players appear

A round and a match start at the team bases. In the middle of the game a player comes back
anywhere at ground level (among ~50 random points and the base points): no closer than 12 m to
an enemy and out of their sight, away from where people died recently and from whoever just
appeared nearby. In team deathmatch closer to their own side, in Sabotage on their half of the
map.

### Spawn protection

After coming back a player is invulnerable for a few seconds (3 s by default,
`spawn_protection` in the config or `set spawnprotect 3`; `0` turns the protection off).

* **A protected player cannot attack**: no shooting, no grenade, no knife, no killstreak (the
  server checks it). Want to fight sooner? Press the **left mouse button**: the protection goes
  (without a shot), and a moment later you can shoot.
* The shield around a player is seen **by teammates only**. The server does not even send it to
  enemies, so a protected player cannot be spotted from afar.
* The player sees the protection countdown on the screen. Bots do not attack protected players
  and, like people, drop their own protection when they notice an enemy.

### Maps

| Key | Name | Inspired by | What it is like |
|---|---|---|---|
| `wreck` | Wreck | Crash | a 120×108 m hillside town on a cold clear morning: a crossroads in the valley with a square and a downed helicopter, 1.2 m terraces with houses and the Sabotage sites behind retaining walls, two 2.4 m hills: an old fort with a rooftop position and a house with a water tower; stairs between the levels, low walls and fences. The ground is the same for both teams (a test checks equal distances), the buildings differ |
| `site` | Building Site | Crossfire / Backlot | 130×110 m: in the middle an unfinished concrete frame (a drive-through ground floor with the bomb, a first floor with half walls, two roof quarters, stairs inside and scaffolding outside); tower cranes, a two-storey office, a garage block with a ladder to the roof, site cabins, an excavator, a dump truck, pipes, bricks, sand heaps, fences with gaps. The Sabotage sites are 130 m apart, each in its own materials yard with 4.6 m walls in a far corner: from the frame they **cannot be seen or shot into** (a test checks it) |
| `depot` | Depot | — | a 120×100 m railway depot: a line with wagons and an engine through the middle, a footbridge over the bomb (you see the whole yard, but everyone sees you; its plank railings do not stop bullets); each team has an engine shed you can fight through, a container yard with a ladder onto a stack, a filling station, a road with a level crossing, a two-storey office with a balcony and its Sabotage site behind it by the fuel tanks; a water tower |
| `market` | Market | Backlot | a 168×88 m quarter: a main street through a market square with stalls, carts, a fountain and a well; rows of shops and houses with alleys, back alleys with washing lines, warehouses, courtyards with the Sabotage sites; ladders onto the roofs. The sides are built differently (the east has shops under awnings and a bus station, the west a covered pavilion, garages, a café and a goods depot), but are tactically equal: the same three routes, heights, sites and distances to them (a test checks it) |
| `cargo` | Cargo | — | a 96×72 m container port: a ship along the east quay, a goods train along the west fence; a gantry crane over the middle (the bomb under it), rows of containers one, two and three high with ladders, a warehouse with gates on three sides and a ladder to the roof, a two-storey harbour office, fuel tanks by the sites, lorries, forklifts, cable reels, pallets |

Each map has its own atmosphere, the colour of the sky, haze and light: Market a golden
evening, Wreck a cold clear morning (grey stone, bluish plaster), Building Site a grey morning,
Depot a clear fresh morning, Cargo a sea port at dusk.

Building Site, Depot and Cargo: the **frame** is the same for both teams, only turned round and
painted differently (buildings, stairs, ladders, the bridge, the frame, the yards with the
sites), while the **cover** around is laid out differently. Every place for cover has a height
(waist, chest, over the head, a stack); the south half puts random props of that height there,
and the north half gets the very same props, but shuffled among the other places of the same
kind, each shifted and turned its own way. So both teams have the same cover of every height
(the area matches to a hundredth of a m²), while everything looks and stands differently. Tests
check that every place is filled on both halves, that the area of cover is the same and that the
routes from both spawns to the bomb and to both sites are equal (1–2 % apart). Stains, puddles
and planks on the ground are only decoration: they stop neither bullets nor players.

**Maps and modes.** The battle royale's maps, the Island and the Canyon, are for it only, and it
is played on them only: in the "Create server" menu, the admin panel, `server.json` and the
`map`/`mode` commands one brings the other (`--mode br` or `--map island` give both; `map cargo
br` is refused; `mode br` on an ordinary map leads to the Island). Ordinary maps take up to
**32** players, the battle royale's up to **64**.

**The Canyon** (`canyon`) is the battle royale's second map, a 2×2 km desert: mesas, the Red
Canyon with walls of 60–80° and three narrow slots, dry washes, dunes, a quarry, a reservoir
behind a dam, a highway with a bridge over the canyon, a railway, 13 places (the plan and the map:
[`docs/maps/canyon.md`](maps/canyon.md)). **The north and the middle are built** (step 2a):
- Copper Gulch: a street of two- and three-storey houses with stairs, the saloon, the office,
  the headframe. Two adits in the mesa's wall lead up onto its top.
- The airfield: hangars, the control tower, fuel tanks, a crop duster.
- Dry Spring station: the station house, the platform, the water tower, a depot over three
  tracks, rows of wagons.
- The observatory up on the great mesa. Besides the shelf road, a stair tower in a lift
  shaft's frame by the southern face (with a bridge onto the top) and a ladder in a cleft in
  the eastern face lead up.
- The plane wreck and the homesteads.
- Boulders, cacti and bushes in the valleys, blocks of rock along the canyon's rims.

Loot lies on the buildings' floors. The south (the dam, the motel, the quarry, the dwellings,
the fort, the oasis, the dig, the solar plant) is still grey blocks: that is step 2b. It is in
no rotation by default: only
when asked for, `"rotation": [ { "map": "canyon", "mode": "br" } ]`, `--map canyon` or the admin
command `map canyon`.

Bots can walk stairs and ladders, climb onto roofs and balconies and jump down.

* **Ladders**: moving towards the wall climbs, away from it goes down (whichever way you look:
  you can climb and shoot back), `Space` jumps off. At the top, moving towards the wall puts you
  on the roof; from a roof you can simply step onto the ladder. Walking past its foot does not
  grab you.
* **Shoot-through materials**: cloth (awnings, canopies, washing on lines) and thin wood (stalls,
  carts, plank fences) do not stop bullets. You cannot see through cloth, but a bullet goes
  through almost unchanged (×0.95 damage) and you can walk through it; planks hold players back
  and weaken a bullet (×0.7). Brick, concrete and metal stop bullets. You see splinters and
  shreds.
* **Destruction.** Explosions (grenades, airstrikes, artillery, drone bombs, a car blowing up,
  the Sabotage bomb, red-zone shelling) break what is around them:
  * they cut ragged holes in walls, floors, fences and stalls (wood and cloth break more easily
    than brick and metal);
  * whatever is left with nothing holding it up (a roof with no walls, a floor with no
    supports) falls and lies as a heap of rubble you can climb;
  * trees and posts snap at the foot and fall away from the blast, crown and all;
  * a tall thing on a narrow foot (a crane's mast, a tower, a chimney) whose support is cut
    falls over **whole**: it turns about the edge of its foot with everything hanging on it
    (the jib, the cab, the cable and its load), lands with the jib flat and rests on whatever
    it falls across;
  * the ground gets a crater: a pit with a scorched bottom on the small maps, a dent in the
    hills with the grass blown off on the Island.

  Chunks fly, dust rises, you hear the collapse and the wood cracking. Things lying on a floor
  that caved in drop onto whatever is under it. Anyone buried under rubble is pushed up on top
  of it. A new round (or map) and everything is whole again. Someone who joins mid-round sees
  the map already broken. The server sends only the blasts, and every client breaks its own
  copy of the map with the same code, so it costs the network next to nothing.
  Bots still walk their old routes: they do not use new gaps blown in walls yet.

### Places on the Island

Every town has a face of its own:

* **The old town** (in the middle, by the river): a church with a bell tower (a ladder up to the
  bell: the town's highest perch for a sniper), a park with a pond and a band stand, the
  founder's statue where the streets cross.
* **The market town** (in the west): a market square with a covered hall and stalls, a town hall
  with a clock and a roof you can hold.
* **The works town** (in the south-west): a works shed with a gallery inside, a brick chimney
  with a ladder to a ring at 16 m, silos with a walkway across to the shed's roof.
* **The port town** (in the south-east): a market by the sea and, next to it, the **harbour**:
  warehouses, a crane, piers with boats.

And between them:

* **ranches** (three): a house with a porch, a stable, a corral, a water tower with a windmill,
  a tractor;
* a **sawmill** in the woods: the saw under its roof, stacks of logs, a lorry loaded with them;
* a **mine** at the foot of the mountains: the pit-head tower with its wheel, wagons of ore,
  spoil heaps;
* a **radio station** on the peak: a mast with a platform at 14 m and the operators' hut;
* a **campsite** by the lake: tents round a campfire, cabins, canoes;
* **castle ruins** on a hill: walls with battlements and breaches, four towers, a keep with a
  roof;
* a **lighthouse** on the eastern cape, a **filling station** by the road, a **park** in the south.

Roads lead to every one of them, most have a jeep waiting, and the best things lie high up
and on the towers.

And a few **easter eggs** are hidden on the Island. We will not say where: go and look.

### Killcam, ragdolls, sound

* **Killcam**: 2.5 s after you die (so you can see what happened) a replay of the last ~4 s
  through the eyes of whoever killed you: their gun, their sight (through the scope for a sniper
  rifle), shots and hit markers. Left mouse button skips it and respawns you.
* **Final killcam**: at the end of a match (and of a Sabotage round) first ~3 s of the result,
  then everybody watches the last kill, slowing down at the moment of the shot; the results
  table comes after it.
* **Between matches** (20 s by default; `postmatch_time` in the config, `set postmatch 30` in
  the admin console or "Between matches" on the "Host a server" page, 5–90 s): after the final
  killcam comes the results screen. At the top the winner, the score, the next map and a
  countdown ring. On the left the **match MVP** (most points; the character in their side's
  uniform with their gun, kills, deaths, K/D, points) and up to 9 **awards**: most kills, the
  longest shot (with the gun), the longest streak, the most accurate (from 25 shots),
  headshots, blast kills, team player (assists), archer, knife, and the Sabotage planter and
  defuser. Nobody gets more than two while others also earned one; yours are marked "YOU".
  On the right the **best moments**: during the match the game picks out kills worth seeing
  again (several within 6 s, a long shot, headshots, a bow, a knife) and keeps them as ~8 s
  replays through the shooter's eyes; the best three take turns in the big window, the others
  wait in the small ones (with a still of the moment once it has been shown). `Space` skips
  to the next moment, `Tab` shows the scoreboard. Each player records the moments on their
  own computer: somebody who joined mid-match sees only what happened while they were there.
* **Ready check**: a match does not start until every player has pressed "Ready" (`F1` or the
  button in the pause menu next to "Continue"; `F1` again or the same button for "Not ready
  (break)"). It is turned off in the server's config: `"ready_check": false`.
* **Shooting through**: a bullet goes through a body into the next player, weaker each time: a
  sniper round keeps ~60 % of its force, a machine gun 50 %, a marksman rifle 55 %, a rifle 40 %, an SMG 20 %,
  the revolver 30 %, other pistols ~12 % (so it stays in), buckshot never; a vest (in the body)
  or a helmet (in the head) takes another 22 % per level. Below 15 % the bullet stops.
* **Multi kills**: kills less than 4 s apart: "Double", "Triple", "Quad", "Multi kill ×N" (+25
  points for each after the first; from a triple on, announced in the chat).
* The **killcam** shows the killer's gun as it was: the sight (at its magnification) and the
  attachments.
* **Ragdolls**: bodies fall from the hit, explosions throw them, the gun drops.
* **Picking up guns**: a dead player drops the gun in their hands. Walk up and press **F** to
  swap your current gun for it (yours goes in its place, with the ammo left). If you have the
  same gun, just walk past and the ammo is taken by itself. A gun lies there for 40 s.
* **Shadows and textures**: the sun casts shadows from houses, containers and scaffolding (the
  shadow map is rendered once when the map loads, so it costs almost nothing per frame), and
  surfaces have procedural textures: brick, roof tiles, planks, plaster, sand, asphalt,
  corrugated sheet. Both are turned off in the settings ("Shadows", "Textures") for very weak
  PCs.
* **Characters**: animated cartoon soldiers from the Quaternius pack (CC0): a big head in a
  helmet, walking, running and breathing in place, body and head follow the aim, the hands hold
  the gun (IK), the knees bend when crouching, the chest is raised when lying down. Skinning on
  the CPU with the toon light "baked" in, so even a weak GPU only draws coloured triangles. The
  teams differ by their characters (see "Modes"); the outline is dark for everybody and gets
  thicker with distance. Colours are left only in what is written: your side is always blue,
  the enemy always red, whichever side you play (name tags, the kill feed, the score, the
  table; spectators see the real colours of the sides). Ragdolls move the same model.
  The hitboxes fit the models (there is a test).
* **Guns**: each of the 22 has a recognisable outline (the Fort-221 and KSG bullpups, the KSG's
  twin tubes, the Bizon's helical magazine, the slanted Vector, the huge muzzle brakes of the
  Barrett and the Alligator, the rocket sticking out of the RPG, the bow with its string and
  arrow). All the models at once:
  `toon-warfare --model-gallery`.
* **Grenades in hand**. A tap of `G` takes your usual grenade into your hand (`G` again, or
  `1`/`2`, goes back to the gun); hold `G` and a ring of every grenade you carry opens, with
  their counts (those you have none of are grey): move the mouse to pick one, let go of `G` and
  it is in your hand and becomes the usual one. With a grenade in hand `LMB` throws it like a
  shot; held, `LMB` keeps it in your hand to aim: a frag's (3.5 s) or a flashbang's (1.5 s)
  fuse burns (a ring round the crosshair and the seconds under it), let go and it is thrown, hold
  it past its fuse and it goes off in your hand. A Molotov and a smoke have no fuse: they go off
  where they land (the smoke 1.6 s after the throw). The server keeps the fuse on its own clock
  from the moment the pin comes out: a throw's cook can be no longer than it saw (+0.15 s for the
  network), and a grenade held past its fuse it sets off in the hand itself.
* **Put the weapon away** (`Q`): empty hands, a sprint 10 % quicker (`tune
  movement.holster_sprint`), but no shooting, aiming or reloading. The left mouse button
  stabs with the knife, like `V`. Draw it with `Q` again or the mouse wheel (the gun that was in
  hand), or with `1`/`2` (that gun); it comes up in 0.4 s (`tune
  movement.draw_time`). The server takes no shots while it is put away nor for 0.25 s after it
  is drawn; its movement check allows the quicker sprint. The weapon panel shows a badge
  "Weapon put away · Q".
* **Fire mode** (`X`): assault rifles and SMGs switch between automatic and single shots (and a
  burst, where the gun has one: `tune <gun>.burst 3`). The mode is kept for each gun for the
  whole game, shows next to the gun's name ("AUTO [X]" / "SINGLE [X]"), and clicks as it
  switches. The server counts the pulls of the trigger: single shots (and any semi-automatic
  gun) are one per pull, a burst its shots.
* **Smoke grenade** (one per life in the team modes; thrown from the hand like the rest): after 1.6 s a
  cartoon cloud ~10 m across blooms and stays for 18 s. Nothing can be seen through it: no
  players, no enemy names, and the bots cannot either (they do not see through smoke, and the
  bomb carrier in Sabotage throws smoke before a site by itself). On the minimap the cloud is a
  grey circle.
* **Sound** is synthesised at start-up (no files, ~0.2 s), in stereo and in parallel on all
  cores (~0.3 s): each of the 22 guns sounds its own way (the bullet's supersonic crack, the
  muzzle blast through resonant filters, the thump in the chest, the click of the bolt), and the
  street answers: reverb by convolution with "velvet noise" (no metallic ringing) in which the
  high frequencies fade first. Far shots are a dull rumble with an echo, explosions a crack, a
  roar, a rumble and debris. Reloading, shell casings, footsteps, bullets whizzing past (left /
  right), the helicopter, an "ouch" when hit. Any sound can be replaced with a real recording:
  put an `.ogg`/`.wav` into `assets/sounds/` (the names are in `assets/sounds/README.md`); broken
  files are skipped.
* **Recorded gun sounds** (built into the game, ~1.3 MB of OGG): a few recorded "families" of
  shots (the files `gun_m4`, `gun_ak47`, `gun_mp5`, `gun_p90`, `gun_m249`, `gun_rpd`, `gun_r700`,
  `gun_m40`, `gun_m9`, `gun_usp`, `gun_deagle`), several takes each; every gun uses its family's
  (the UAR-15 and Fort-221 m4, the AK-12 and SCAR-H ak47, the SVD, Mk14, Barrett and Alligator
  m40, the AWM r700, the Negev m249, the PKM rpd, the revolver deagle and so on). Each gun can
  have its own reload (`mag_out_<family>`, `mag_in_<family>`, `bolt_<family>`); those without one
  borrow the mp5's. The RPG's shot
  (a dull thump and the rocket motor's roar) and the bow and crossbow strings are synthesised.
  The shotguns (`gun_aa12`, `gun_ksg`, the pump and shells), gunfire far away, hits, headshots,
  kills and being hurt are recorded too (Kenney and Freesound, CC0); other sounds are
  synthesised. Cutting them from the original recordings: `tools/cut_sounds.py`.
* **Positional sound** (best with headphones): every sound in the world (shots, footsteps,
  doors, explosions, the knife, the helicopter, drones and the engines of cars and boats) is
  heard from where it comes. At start-up (~0.5 s) each is prepared for 6 directions around you
  (±45°, ±90°, ±140°): the sound reaches the far ear a fraction of a millisecond later, quieter
  and duller (the head is in the way), and from behind it is a little muffled. Constant sounds
  (rotors, engines) glide smoothly between the directions. The volume falls with distance and
  **goes completely** beyond hearing range: walking is heard up to ~20 m, running up to ~32 m,
  a shot clearly up to 60 m, a far rumble up to ~260 m, an explosion up to 260 m, an engine up to
  70–90 m. An engine hums higher the faster the car goes; you hear the nearest one of those that
  are moving or have somebody inside.

## Controls

Every key can be rebound: **Settings → Keys** (in the main menu and in the pause menu). Each
action has two keys (main and extra), mouse buttons work too; click a key and press the new one,
`Esc` to cancel, `Backspace` to clear, "Reset all" for the factory keys. The hints in the game
show your keys. Below are the factory ones. A new action (such as "Put the weapon away" and "Fire
mode") gets its factory key for whoever saved their keys before only if that key is free;
otherwise it stays unbound, and at the start of the first game the chat says which action still
needs a key and whose key it is.

In text fields (address, name, password, chat) `Ctrl+V` (or `Shift+Insert`) pastes from the
clipboard, and a held `Backspace` keeps deleting.

| Action | Key |
|---|---|
| Move | `W A S D` |
| Sprint (from a crouch or lying down, `Shift` + a movement key first gets you up) / hold your breath in a sniper scope | `Shift` |
| Jump | `Space` |
| Crouch / lie down | `C` / `Ctrl` (or `Z`) |
| Fire / aim down sights (ADS) | `LMB` / `RMB` |
| Reload | `R` |
| Primary / secondary weapon | `1` / `2` / mouse wheel (the wheel only when not aiming: through a variable scope it turns the magnification, through any other sight it does nothing) |
| Grenade in hand (hold: pick from a ring); with a grenade in hand `LMB` throws (hold: the fuse burns) | `G` |
| Put the weapon away / draw it (sprint +10 %) | `Q` |
| Fire mode (auto / single / burst) | `X` |
| Knife (reaches about 2 m; an enemy a little further, up to ~2.7 m, gets a lunge) | `V` |
| Use: plant / defuse the bomb | hold `F` |
| Pick up a gun / loot | `F` |
| Change seats in a car (the wheel / front / rear left / rear right) | `6` / `7` / `8` / `9` |
| Medkit (battle royale) | `H` |
| Inventory (battle royale) | `I` |
| Bandage / energy drink (battle royale) | `B` / `N` |
| Map (battle royale): LMB puts a marker, RMB removes it | `M` |
| Ping what you look at; twice quickly: "enemy here" | middle mouse button |
| Ready for the match / break (before the match starts) | `F1` |
| Use a killstreak | `5` (or `4`) |
| Scoreboard | `Tab` |
| Chat: all / team (the squad in the battle royale) | `T` / `Y` |
| Loadout (guns) | `M` |
| Menu (loadout, team, settings, leave) | `Esc` |

**Pings.** The middle mouse button points out what the crosshair rests on, and your side (the
team, in the battle royale the squad) sees it: an **enemy**, a red diamond over them for a few
seconds; an **item** (a gun, a medkit, a vest, a helmet, a backpack, a sight, ammo), a death box,
a supply drop or a car, a little round tile with the thing's own picture in its colours (a red
medkit, a blue vest...), seen through walls until somebody takes it; just a **place**, a diamond
on a stem, "Over here". Twice quickly on the same place: "Enemy here!" (red). Ping your own ping
again to take it down. In a death box a single thing can be pinged: the little diamond at the
end of its row, or the middle button on it (the ping goes once the thing is taken). Rest the crosshair on a squadmate's ping of a thing and
press the middle button for «I need that»: everybody sees who takes it (again: no longer). A faint little cross always in the middle of the screen helps to aim. Pings are on the minimap and the big map too, a new one makes a sound and the chat
says who pinged what. A map marker (`M`) is a different thing: a yellow pin.

## Guns and killstreaks

**Guns** (damage falls with distance, headshots ×1.4, legs ×0.85): 22 of them, of 8 kinds:

| Kind | Guns |
|---|---|
| Assault rifles | UAR-15 · Fort-221 (bullpup) · AK-12 · SCAR-H (7.62 mm, goes a little through walls) |
| SMGs | Vector (very fast, a weak round) · MP7 · PP-19 Bizon (64 rounds) |
| Marksman rifles | SVD · Mk14 EBR (semi-automatic, scoped) |
| Machine guns | Negev (spins up: slower for the first ~0.8 s, then full rate) · PKM (7.62 mm, through thin walls) |
| Shotguns | AA-12 (automatic, drum) · KSG (pump, twin tubes) |
| Sniper rifles | AWM · Barrett M82 (.50) · Alligator (14.5 mm): both big calibres go through walls and knock pieces out of them |
| Pistols | Fort-17 · Glock 18 (full auto) · revolver |
| Special | RPG-7 · crossbow · bow |

* **Through walls.** The SCAR-H, PKM, Barrett and Alligator go through a thin enough wall (the
  SCAR-H only a plank up to ~15 cm, the PKM up to ~40 cm, the Barrett up to ~60 cm, the Alligator
  almost a metre) and fly on weaker: the thicker the wall, the more force is lost. Nothing goes
  through the ground. The Barrett and the Alligator also knock a piece out of the wall they hit.
* **RPG-7**: the rocket flies slowly (115 m/s, in an arc; you can see it and its smoke trail) and
  goes off on the first thing it meets: a person (a direct hit and the blast), a wall or the
  ground. The blast is a grenade's, only stronger (~5.5 m), and it breaks buildings. You can blow
  yourself up.
* The **crossbow** and the **bow** are quiet (no flash; enemies and bots hear them only close
  by), and the arrow flies slowly and drops a lot: you can see it fly (a 3D arrow with a faint
  streak, on the same arc as on the server), and one that hits a wall or the ground stays
  stuck there for half a minute. The bow is held like an archer's: the left arm out, the bow
  left of your eye, the right hand drawing the string back to the cheek, the string bending
  and the arrow coming back and pointing at the target; after a shot the right hand takes the
  next arrow. **The bow is drawn**: hold the fire button and
  a bar under the crosshair fills (a full draw takes 0.75 s, then it turns gold), let go and the
  arrow flies. While drawing, the bow comes up left of your eye and cants, the view closes in a
  little, the crosshair tightens (a full draw sends the arrow exactly where you look), and a ring
  with the distance glows where the arrow would come down. A full draw holds steady for ~2 s,
  then the arms start to shake. `R` lets the string down without a shot. A weak draw is a slower arrow that drops sooner and hits softer (down to 30 % of
  the damage). The server never allows more draw than the time since the last shot gave.
* Battle royale ammo: assault and marksman rifles take rifle rounds, machine guns MG rounds, the
  RPG rockets (2 a cell), the crossbow and the bow "arrows and bolts".

**Ballistics.** Bullets are not instant: every gun has its own muzzle velocity and range
(pistols 260–470 m/s and 120–180 m, SMGs 400–735 m/s and up to 350 m, shotguns 400 m/s and
~75 m, rifles and machine guns 715–915 m/s and 550–700 m, sniper rifles ~850 m/s and 1200 m). A
bullet flies in an arc under gravity: at 450 m a sniper round drops almost 1.4 m and flies for
over half a second, so you aim higher at a far target and lead one that runs. The damage counts
when the bullet arrives (with lag compensation, as before). Bots see and attack at the range of
their gun (a sniper up to ~400 m, a pistol ~45 m), lead and allow for the drop, "hold their
breath" before a long shot and switch to the gun that reaches the target.

**Loadout** (`M`, and every time you pick a team): every gun at once over the whole screen, on
a grid of 8 columns by kind. Each card shows the gun's silhouette, damage, rate of fire and range
(from the server's settings). A click on a main gun makes it your primary, on a pistol or a
launcher (RPG, crossbow, bow) your secondary. From the keyboard: a column's number (1–8), then
the gun's number in it; Enter to fight. Main guns sit on a warm ground, the secondary ones on a blue one. Under the secondary ones are
the **grenades**: the lethal one (two frags you can cook, or one molotov: fire where it
lands) and the tactical one (one smoke, or two flashbangs that blind whoever looks their
way), both on the `G` ring; `9` and `0` switch them from the keyboard. In the battle royale grenades come only from
loot. The loadout is remembered for next time. There are no perks in the game: the gun and your
hands decide everything.

**Killstreaks** (kills in a row without dying):

* **3**, radar: every enemy on the minimap for 30 s.
* **6**, airstrike: you pick a target on the map, three planes drop bombs.
* **9**, artillery: you pick a target on the map, 3 s later 14 shells land one after another in a
  ~9 m circle (a pulsing red circle on the minimap, you hear the whistle).
* **12**, helicopter: circles over the map for 50 s and attacks enemies; it can be shot down.
* **15**, FPV drone: takes off over your head and hovers, then you fly it first-person like a
  quadcopter: W/S forward (where you look)/back, A/D sideways, Space/Ctrl up/down, Shift for
  boost; with no keys it brakes to a hover. It blows up on LMB/E, on hitting something solid (a
  wall, the ground, a roof, from ~11 km/h already; just touching or sliding along a wall is
  harmless) or when an enemy is near; crashing before the charge is armed just breaks the drone
  without a blast; 30 s of battery, the charge is not armed for the first 0.7 s. The video link
  gets worse with distance and behind massive buildings between the drone and your soldier:
  snow, torn lines, a grey veil, a signal meter.
* **18**, bomber drone: 45 s at 19 m up, a top-down view, a red circle shows where the bomb will
  land; 6 bombs (LMB/Space), E to leave.
* **21**, ground robot (an unmanned ground vehicle with a machine gun, 60 s): once called in,
  choose **"Drive it myself"** (third-person, WASD + LMB/Space) or **"Autonomous"**: it drives
  round the map on its own, looks for enemies and shoots (it cannot see through smoke).

While you control a vehicle your soldier stands still and defenceless; if they are killed, the
vehicle is gone (an autonomous robot fights on). Vehicles can be shot down and blown up. Your
own killstreaks do not hurt you. The rewards go round: after the robot (21) the streak goes on,
and at 24 kills you get the radar again, at 27 the airstrike and so on.

As in CoD4: a shot without a suppressor shows you as a red dot on the enemy's radar.

## Gun physics and fine tuning

Each gun behaves its own way, and the server's admin can tune all of it:

* **Weight (kg)** gives inertia: with a machine gun (8 kg) the character speeds up and slows
  down more slowly than with an SMG (2.7 kg) or a pistol. On top of that there are lower
  **walking and sprinting speeds** (`move_mult`, `sprint_mult`), slower **aiming** (`ads_time`)
  and **drawing** (`swap_time`), and after a sprint the gun takes longer to come up before you
  can shoot (`sprint_out_time`).
* **Recoil** builds up during a long burst (`recoil_ramp`, `recoil_max_ramp`) and gradually
  settles after it (`recoil_recover`). A machine gun is steadier lying down, as on a bipod
  (`prone_recoil`), and crouching (`crouch_recoil`). The spread grows with every shot and
  recovers at its own pace.
* **Sway** (`sway`): stronger with heavy and sniper guns, weaker crouching and lying down. A
  sniper can hold their breath (`Shift`): the sight glides back to the crosshair and almost
  freezes, and when you let go the sway comes back just as smoothly.
* **Character movement:** separate walking, sprinting, crouching and prone speeds. Moving
  backwards and sideways is slower. Acceleration, braking, acceleration into a sprint, air
  control, gravity, the jump, the sprint's length and recovery and the view bob are all set
  separately.
* **Strafe jumping, as in CoD4:** in a jump hold `A` or `D` and move the mouse smoothly the same
  way: the speed grows a little (up to ×1.12 of a sprint, within the server's movement checks).
  Just holding the key or moving the mouse the wrong way gives almost nothing; nothing slows you
  in the air, so the speed is kept until you land. Settings: `movement.air_strafe_accel`,
  `movement.strafe_jump`.
* **The jump** is longer and smoother: 1.36 m up and 0.8 s in the air (gravity 17 m/s², jump
  speed 6.8 m/s), with better control in the air (`movement.air_accel` 8): easier to dodge
  bullets.
* **Kicking off walls:** jump at a wall and press `Space` again while it is next to you: the
  player springs off it sideways and a little up (the speed along the wall is kept). Up to twice
  per jump; to kick off again you have to land. Settings: `movement.wall_jump_kick` (the
  sideways force, 0 turns it off), `movement.wall_jump_up` (the lift, a share of the jump),
  `movement.wall_jumps` (how many times). The server works out the jump height from these
  settings: in the air nobody rises higher than a jump (and by a wall, a jump with its kicks)
  plus 1.1 m, and landing from the height of your own jump does not hurt. A kick breaks a fall:
  jump off a roof, kick off a wall on the way down, and the damage counts from where you kicked,
  not from the roof.

The server sends these settings to every player, so the client's movement prediction matches
the server's, with no jerks or being "pulled back". Changes take effect **at once, without a
restart**.

How to tune:

* **Web panel** → "Fine tuning: movement and guns": pick "Character movement" or a gun and change
  the numbers. Each field has a description and its allowed range. Then "Apply", and to keep the
  changes after a restart, "Save to file".
* **Console** or `/rcon` in the game:
  ```text
  tune movement                    # all movement settings with explanations and ranges
  tune weapons                     # all guns: weight, rate, mobility, aiming time
  tune negev                        # all the machine gun's settings
  tune movement.sprint_speed 8.2   # a faster sprint for everyone
  tune negev.weight 11              # an even heavier machine gun (slower to speed up)
  tune negev.rpm 850                # rate of fire
  tune mp7.ads_time 0.15           # faster aiming with the MP7
  tune grenade                     # grenades: range, fuse, radius, damage, bounce
  tune grenade.throw_speed 22      # grenades fly further (range ≈ speed² / gravity)
  tune streaks                     # killstreaks: kills needed, damage, duration, speeds
  tune streaks.heli_kills 10       # the helicopter already at 10 kills
  tune streaks.fpv_blast_damage 300
  tune ksg.auto true               # an automatic KSG
  tune reset m249                  # back to the factory values (or movement / grenade / streaks / all)
  save                             # write into server.json
  ```
* **`server.json`**, the `tuning` section: the server writes every value there, and they can be
  edited directly. It is enough to give only what you change; the rest comes from the factory
  values:
  ```json
  "tuning": {
    "movement": { "sprint_speed": 8.0, "ground_accel": 45 },
    "weapons": { "negev": { "weight": 10, "move_mult": 0.75 } }
  }
  ```

Gun keys: `uar15 fort221 ak12 scarh vector mp7 bizon svd mk14 negev pkm aa12 ksg awm barrett alligator fort17 glock18 revolver rpg7 crossbow bow`.

**Grenades** (`tune grenade`, the "Grenades" section of the web panel, `tuning.grenade` in the
config):

| Key | What it does | Default |
|---|---|---|
| `throw_speed` | throwing speed: **the main setting for range** | 17 m/s |
| `throw_arc` | extra upward angle of the throw, ° | 10 |
| `inherit_velocity` | how much of the running speed goes into the grenade | 0.5 |
| `fuse` | fuse, s | 3.5 |
| `radius` / `damage` | blast radius (m) / damage at the centre | 6.5 / 150 |
| `bounce` | how springy the bounce is (0: the grenade "sticks") | 0.4 |

**Killstreaks** (`tune streaks`, the "Killstreaks" section of the web panel, `tuning.streaks` in
the config): for each reward, how many kills in a row it costs (`uav_kills`, `airstrike_kills`,
…, `nrk_kills`; the rewards go round up to the largest of them, then start over) and its power:
radar `uav_time`; airstrike `airstrike_bombs/_radius/_damage/_delay`; artillery
`artillery_shells/_radius/_damage/_spread/_delay/_interval`; helicopter `heli_time/_health/
_damage/_fire_interval/_spread`; FPV `fpv_time/_health/_speed/_boost/_blast_radius/
_blast_damage/_crash_speed/_arm_time`; bomber `bomber_time/_health/_speed/_bombs/_cooldown/
_drop_radius/_drop_damage`; ground robot `nrk_time/_health/_speed/_damage/_fire_interval/_spread`.
The full list with explanations and ranges: `tune streaks`.

Measured in a test (a throw along a flat road): a grenade stops after 5 m with `throw_speed 9`,
11.5 m with 17 (the default) and 21 m with 26. Bots work out the arc for the current throwing
speed. Wrong values are clamped to the allowed range by themselves.

## Dedicated server

```sh
./toon-server                       # creates server.json with the default settings
./toon-server --config my.json --port 27015 --rcon MyPassword --bots 6
./toon-server --map cargo --mode sab
```

The Linux server in the releases is built **statically** (musl): one file with no dependencies
that runs on any distribution. If you build it yourself on a newer system than the server's and
see `version 'GLIBC_2.xx' not found`, build it the same way:

```sh
sudo apt install musl-tools && rustup target add x86_64-unknown-linux-musl
cargo build --release -p toon_server --target x86_64-unknown-linux-musl
# the file: target/x86_64-unknown-linux-musl/release/toon-server
```

The server uses **one port number**: **UDP** for the game and **TCP** for the web panel
(`http://<server>:27015/` is the public status page, `/admin` the admin panel). To play over
the internet, open/forward **UDP and TCP 27015** on the router (TCP is only needed for the web
admin). The Linux firewall:

```sh
sudo ufw allow 27015/udp
sudo ufw allow 27015/tcp
```

### `server.json`

An example: [`server.example.json`](../server.example.json). The main fields:

| Field | Description |
|---|---|
| `name`, `motd` | the server's name and greeting |
| `bind`, `port` | address and port (UDP game + TCP web) |
| `max_players` | most players (up to 32) |
| `password` | password to join (empty: an open server) |
| `rcon_password` | the admin password, 16 characters or more (empty: the web admin and `/rcon` are off) |
| `rotation` | a list of `{ "map": "wreck|site|depot|market|cargo|island|canyon", "mode": "tdm|sab|siege|gun|dom|br" }` |
| `tdm.score_limit`, `tdm.time_limit` | the kill limit and the time (min) for team deathmatch |
| `br.max_players`, `br.bots` | the battle royale: most players and how many places to fill with bots |
| `br.squad` | players per squad: 1 (everyone on their own), 2 or 4 |
| `br.bleed_time`, `br.revive_time`, `br.revive_hp` | the downed in squads: how many seconds they take to bleed out (40), how many seconds to hold `F` to pick them up (5), the health they get up with (30); also `set bleedtime/revivetime/revivehp` and the admin panel |
| `br.weather` | the round's weather: `random` or `clear`, `evening`, `overcast`, `rain`, `fog`, `night` |
| `sab.time_limit`, `sab.rounds_to_win`, `sab.bomb_timer`, `sab.plant_time`, `sab.defuse_time`, `sab.overtime_limit` | Sabotage settings |
| `siege.squad`, `siege.foes`, `siege.lives`, `siege.break_time`, `siege.respawn_delay` | Siege: how many bots fill the squad up to (3), attackers at once with one person (10; 2–20), respawns to begin with (3), the break and the respawn (s) |
| `gun.time_limit`, `gun.respawn_delay` | Gun Game: the time (min) and the respawn (s) |
| `dom.score_limit`, `dom.time_limit`, `dom.respawn_delay` | Domination: the score limit (120), the time (min) and the respawn (s) |
| `friendly_fire`, `auto_balance` | friendly fire, team auto-balance |
| `bots`, `bot_skill` | fill with bots up to N players; difficulty 0..1 (0.1 easy, 0.4 normal, 0.7 hard, 1 veteran) |
| `spawn_protection` | seconds of invulnerability after respawning (0 = off) |
| `max_rewind` | how many seconds lag compensation rewinds hits at most (0.4 by default; 0-1). A trade-off: more, and players with a high ping need not lead a moving target, but those they shoot die "behind cover already" more often; less, the other way round. 0.4 s covers a ping of ~250 ms and ~150 ms of interpolation |
| `reconnect` | how many seconds to keep the place of a player whose connection dropped (not one who left): `{"br": 60, "team": 120}` (0-600; 0: keep nothing). In TDM and Sabotage the player leaves the field while their team, scoreboard row and score wait for them (they drop the bomb); in a battle royale, only while the round runs and they are alive, they stand where they were and can be shot. Back with the same player key (see "What records are kept under"), they go on as they were; not in time, in a team mode they are removed, in a battle royale they are out. A new connection with the same key takes the place at once: the old game (crashed, or in another window or on another computer) is told "you joined this game from another window or computer" |
| `postmatch_time` | seconds between matches: the final killcam, the results and the best moments (5–90, 20 by default) |
| `bot_stats`, `bot_stats_humans` | bots in the statistics at a match's end: `"show"`, `"hide"`, or `"auto"` (the default): hidden once `bot_stats_humans` people play (8 by default). Hidden bots are left out of the tables at the end, the MVP and the awards, the best moments, and the battle royale's report (bot squadmates' rows and their moments). Your own moments (bots you killed too) and your place in a battle royale stay; the `Tab` table during the match shows everybody. For TDM, Sabotage and the battle royale. A player can hide bots for themselves too: "Hide bots in the statistics" in the settings |
| `min_players` | how many players a match needs to start (until then, warm-up) |
| `ready_check`, `ready_timeout` | wait for everybody's "Ready", but not for ever: once somebody is ready the rest get `ready_timeout` seconds (30), and with nobody ready twice as long (0: wait for everyone); the battle royale asks for no "Ready": it has the `br.warmup` warm-up, and with `ready_check: false` it starts at once |
| `br.warmup` | seconds of warm-up on the island before the plane (60); no more than 10 on a full server |
| `http_enabled` | turns on the web page and the admin panel |
| `public` | show the server on the game's public list (`null`: not asked yet) |
| `master` | the public list's address (`https://master.pagani.com.ua`) |
| `public_addr` | the address the list shows the server at (an IP or `IP:port`) when it would see another — the list and the server on one machine or one network; empty: the one the server announces from |
| `geoip` | the country by IP on the "Players" page (asked of ip-api.com: the players' addresses go to that service; `false` turns it off) |
| `threads` | how many threads the enemy visibility check may use (1, the default, keeps it on one core; 0 takes one per core). In a battle royale with dozens of people it is the costliest part of the tick; more threads give the same answer sooner |
| `require_same_version` | let in only players with the same game version as the server (`true`; see [Updates](#updates)) |
| `data_dir` | where to keep `bans.json`, `br_stats.json` and `players.json` |
| `tuning` | movement and every gun's settings (see [Gun physics](#gun-physics-and-fine-tuning)) |

### A battle royale only server

In `server.json` leave one entry in the rotation and set up `br`:

```json
"rotation": [ { "map": "island", "mode": "br" } ],
"br": { "max_players": 50, "bots": 30, "squad": 1, "weather": "random" },
"min_players": 1
```

A round starts once there is at least one player on the server who chose to play (not watch);
bots fill the rest. To try it without editing the file: `./toon-server --map island --mode br
--bots 30` (after the first round the server goes on along `rotation`). To change it on the fly:
the admin command `map island br`.

### Player leaderboards

The server keeps every player's records in all modes (`br_stats.json` in `data_dir`): kills,
deaths, wins, matches, the longest kill, and in the battle royale damage and the best place.
The leaderboards (top 10: kills, wins, longest kill, K/D after 5 matches, damage, matches) are
shown in the game (Esc → "Leaderboards", with your own place) and on the server's public page
(`http://<server>:<port>/`, JSON at `/api/top`). A new longest-kill record and a new leader are
announced in the chat with a ★.

**What records are kept under.** Each installation of the game makes itself a secret once,
128 random bits from the system's secure source (`player_secret` in `settings.json`), and sends
it to the server on joining. The server keeps and shows it nowhere: the records,
`players.json`, the admin panel and the log see only `@` and the start of its SHA-256, which the
secret cannot be got back from. Older installations still send their old 64-bit number: the
server moves what it kept under it to the new identity once. **The secret goes in the join
message as plain text over UDP**: on somebody else's network (an open Wi-Fi) it could in
principle be overheard and used to join under your records. So do not use it anywhere but the
game and do not post your `settings.json`; to get a new one, delete the `player_secret` line (the
records on servers stay under the old one).

**If the connection drops.** The game tries to connect again by itself, 1, 2, 4, 8, 8... s
apart, and says how much longer the server keeps your place (the half minute it waits for a
silent connection plus `reconnect` from its settings). Back in time, you go on as you were: the
same team and score, in a battle royale the same spot and gear. If the game closed (crashed, a
power cut), the main menu has a **Back to the match** button while the place is kept. A server
of your own (Host a server) closes with the game, so there is nothing to go back to. When a game ends not by your choice, the menu says why (the connection was lost, an admin
kicked you, with the reason, banned you or shut the server down) and, where it makes sense,
offers to join again.

**Network quality.** Under the scoreboard (Tab): your network over the last 5 s: ping, the share
of packets lost from the server (↓) and to it (↑, counted by the server and told with its
ping), jitter (how unevenly snapshots come) and how far behind other players are shown. When
something is past its mark (a ping over 150 ms, over 3% lost either way, or jitter over 30 ms),
a red "Bad network" sign at the top says what is worst.

**Position corrections.** The server checks you could have got where you say (walls, a jump's height,
the parachute, and speed: no further than the fastest run goes in the time between your inputs
by the game's clock, a clock that may not run faster than the server's; standing still saves up
nothing for a dash) and puts you back if not; the view glides to
the corrected place in a tenth of a second. If it happened, a line under the network figures in
Tab says "The server put you back: N times (why) · at most X m". An honest game is not put back,
even after the network or the server stalling for up to a second. The admin sees each correction
over 0.5 m in the server's log with its reason (`[move] …`), and, when a player leaves, how far
they moved and how often they were put back.

### Docker

```sh
docker build -t toon-server .
docker run -d --name toon -p 27015:27015/udp -p 27015:27015/tcp \
  -v $PWD/server-data:/data toon-server
# config: server-data/server.json (created automatically)
```

### systemd

An example unit: [`deploy/toon-server.service`](../deploy/toon-server.service).

### The public server list

In the game, "Find servers" shows, besides favourites, recent servers and the local network, the
**public list**: every server whose owner agreed to be on it.

* **The main lobby** lives on the list too: players not on a server yet see each other, invite
  each other into squads, and the leader passes on through it which server to go to (`POST
  /party`, every 1.5 s from each), or asks the list to find a server for the whole squad.
  Whoever is silent for 8 s is shown as offline (the lead then passes to the next one), after 2
  minutes they drop out of the squad. A player is known there by a secret key the game made up
  itself (`party_token` in the settings; game servers never see it); everything done with a
  squad takes it. A squad's code (6 characters, `XXX-XXX`) lets anybody in while there is room;
  no more than 5 tries at a code a minute from a player and 10 from one IP, invitations no more
  often than every 2 s and 20 a minute. Nobody in a match is sent an invitation; one sent
  before waits until they are back. Friends are kept in the game only (up to 50): the list just
  says where they are. The game always says its protocol version; an older one is told "Update
  the game".
* **For a server's owner.** On its first start in a console the server asks "Add to the list?
  [Y/n]" and keeps the answer in `server.json` (`"public": true/false`). Started as a service
  (no console) it asks nothing and stays off the list until you set `"public": true`, start it
  once with `--public yes` or give the command `public on` (and `save`). To get on the list the
  server must be reachable from the internet: the list checks it over UDP itself and, if it
  cannot reach it, the server says in its console that the port needs opening. A server that
  goes silent drops off in 3 minutes. A server reports to the list every 10 s and as soon as its
  mode, map, players or match state change: the list picks servers for squads from that (the
  UDP check runs once a minute).
* **The list** is the same `toon-server`, started as `toon-server --master [port]` (TCP, 27900 by
  default; an example service: [`deploy/toon-master.service`](../deploy/toon-master.service)).
  On a machine with game servers keep **a copy of the file of its own** for the list,
  `/opt/toon/master/toon-server` (service `toon-master`), and the game servers in `/opt/toon/`.
  `--update` replaces the very file it runs from, so updating a game server leaves the list
  alone, and the list is updated apart, when you choose (see "Updating"). Its address `https://master.pagani.com.ua` is built into the game and the server as the
  default (`host:port` works too, as plain HTTP); change it with `master` in `server.json` and in
  the game's settings (`settings.json`, empty: no list). Behind a proxy or a Cloudflare Tunnel on
  the same machine the list takes the server's address from `CF-Connecting-IP` / `X-Real-IP` /
  `X-Forwarded-For`. At most 8 servers per IP; only servers with the same protocol version get
  into the game.
* **Internet addresses only.** A server at an address of the list's own machine or of a local
  network (127.x, 10.x, 172.16–31.x, 192.168.x, 100.64–127.x, IPv6 `fc00::/7`, `fe80::`) is not
  listed: nobody on the internet could reach it. The server then says in its console that the
  list sees no internet address. That happens when the list and the server are on one machine or
  one network: put the server's public IP in `server.json` — `"public_addr": "203.0.113.9"` (or
  `"IP:port"` when the port outside is another); the list takes it if the server answers over
  UDP there. A list for one local network: `toon-server --master --allow-private`.
* **Playing from the server's own network.** The list shows the server's public IP, and a game
  on a computer in the same network goes there. Whether the packets arrive is the router's
  business: it needs *NAT loopback* (*hairpin NAT*, "NAT reflection"). Without it the server is
  on the list but cannot be joined from the home network: join it through "Servers by hand" at
  its local address (`192.168.x.x:27015`), or turn NAT loopback on in the router. Players on the
  internet are not affected.

## Updates

**Releasing a new version.** Tag a commit and push the tag:

```sh
git tag v0.2.0
git push origin v0.2.0
```

CI builds the game and the server for Windows, Linux and macOS and publishes a **GitHub
Release** `v0.2.0`: archives for people and separate `toon-warfare-<system>` /
`toon-server-<system>` files for the built-in updater. The version number comes from the tag and
is built into the binaries. (Ordinary pushes only run the tests; a build of every platform
without a release can be started by hand under Actions → build → "Run workflow".)

**Updating the server.**

```sh
./toon-server --check-update   # is there a newer version?
./toon-server --update         # download it in place of this file
sudo systemctl restart toon-server
```

**Updating the list**, apart from the game servers, with its own copy of the file (the list
keeps nothing on disk: squads and the server list gather again within seconds):

```sh
sudo -u toon cp /opt/toon/master/toon-server /opt/toon/master/toon-server.bak   # to go back
sudo -u toon /opt/toon/master/toon-server --update
sudo systemctl restart toon-master
sudo -u toon /opt/toon/master/toon-server --version
```

Update the list with the game servers or before them: a new game plays with an older list too,
but works best with a list of its own version.

A release server also says in its console when a new version is out. A Docker image is updated
by rebuilding it (`docker build`).

**Players update automatically.** A release game asks GitHub for the latest release when it
starts. If it is newer, "Update available vX" appears in the top right of the menu with an
**"Update"** button: the game downloads the new version, replaces its file and restarts with the
same arguments. The server lets in only players with the same game version
(`require_same_version`), so after a server update a player with the old version sees "The game
version does not match…" and the same button: one click and they are in.

* `--no-update` turns the check off. Builds from source do not look for updates at start-up, but
  offer the button when a server asks them to update.
* A build from source has the version of the highest `v*` tag in the current commit's history
  (`git fetch --tags` to have them locally). So a server built with `cargo build --release` after
  `git pull` on a commit tagged `v0.2.1` also counts itself as 0.2.1. If it is the server that is
  older, the player sees "The server is older than your game…": then the server needs updating.
* If the game's file is in a folder you cannot write to (such as `Program Files`), the update says
  so: then download the archive by hand.
* `TOON_UPDATE_URL`: another address serving the same JSON as
  `api.github.com/.../releases/latest` (a mirror or a test).
* The protocol number (`PROTOCOL_VERSION`) is still worth raising when the network messages
  change: then even a server with `require_same_version: false` does not let an incompatible
  client in.

## Administration

Three ways, all with the same commands:

1. **The server's console**: just type commands in the `toon-server` window.
2. **Web panel**: `http://<server>:<port>/admin`, log in with `rcon_password`: the player list
   (kick, ban, move to a team, kill), changing the map/mode, the next map, a restart, settings
   (limits, bots, friendly fire, auto-balance), a message to everyone, a console, bans, the log.
   The **"Players"** page (`/admin/players`, linked at the top of the panel and as "Profile" next to
   a player): everybody who ever played on the server: their names (and earlier ones), when they
   came and left, how long they stayed, their IP addresses with the country, everything they wrote
   in the chat, their stats (kills, deaths, headshots, the longest kill, streaks, multi kills,
   knife / grenade / killstreak kills, what they killed with and what killed them, matches and
   wins, battle royale records), "Kick" and "Ban by IP" buttons. Kept in `data/players.json`.
3. **From the game**: in the chat, `/rcon login <password>`, then `/rcon <command>`; or on one
   line, `/rcon login test; bots passive on; give gun awm`: the login first, the other commands
   once logged in (so a password cannot hold a `;`). The password
   is not sent over the network: each command is signed with it (HMAC-SHA256 with the connection's
   one-time number and a counter), so an intercepted command can be neither replayed nor changed.
   A short password can still be guessed from an intercepted command: use 16 characters or more
   (the server warns at start when it is shorter).

| Command | What it does |
|---|---|
| `status` | the server's state, the players with their IP and ping |
| `say <text>` | a message to everyone |
| `kick <id\|name> [reason]` | kick a player |
| `public on\|off` | show the server on the public list |
| `ban <id\|name> [reason]` / `banip <ip> [reason]` / `unban <ip>` / `banlist` | bans by IP (kept in `data/bans.json`); `banip` also for those not playing right now |
| `map <map> [mode]` / `mode <tdm\|sab\|siege\|gun\|dom\|br>` / `nextmap` / `rotation` | maps and modes |
| `wave <1..99> [zombies]` | (Siege) straight to that wave; before the siege begins, begin from it; `zombies`: that wave is a zombie horde |
| `brsquad <1\|2\|4>` | squad size in the battle royale |
| `restart` / `endround` | restart / end the match |
| `team <id\|name> <allies\|axis\|spec>` / `kill <id\|name>` | control a player |
| `bots <n>` / `addbot` / `kickbots` | bots |
| `tune …` | fine tuning of movement and every gun (see the section above) |
| `givestreak <id\|name> <radar\|airstrike\|artillery\|heli\|fpv\|bomber\|nrk>` | give a killstreak |
| `givebomb <id\|name>` | give the bomb to a living player (Sabotage) |
| `give bomb [here\|<id\|name>]` | the same; `here` (or nothing) is whoever typed it in the game |
| `drop [here\|<id\|name>]` | a supply crate lands 5 m in front of the player (battle royale) |
| `boom [metres\|<x> <z>]` | an explosion N m (8 by default) in front of whoever typed it, or at a point of the map (to try destruction) |
| `down <id\|name> [here\|<id\|name>]` | knock a player (a bot) of your own squad down, lying 1.5 m in front of you |
| `bring <id\|name> [metres]` | put a player N m (3 by default) in front of you |
| `bots passive on\|off` | bots walk about but never shoot or throw |
| `bots parade on\|off` | the enemy's bots march in rows before you and harm nobody: the same picture every time, to measure the FPS |
| `zone next` | battle royale: the zone shrinks now, over 15 s (repeat it to get to the final quickly) |
| `give car [jeep\|boat]` | battle royale: a jeep (or a boat, if there is water ahead) 6 m in front of the player, nose the same way: to try the lean on a hillside, a bridge, a crash |
| `give loot <what> [how many]`, `give take …` | battle royale: put loot at your feet (`rifle`, `medkit`, `frag`, `backpack2`, `vest1`, `sight3`, `grip`…) or pick it up at once by the usual rules |
| `plant here` | the bomb is planted on the site nearest you (Sabotage), to try defusing |
| `give gun <gun>` / `give sight <0..4>` | a gun in your hand (in a battle royale: the free hand, if there is one) / a sight on it (battle royale) |
| `land` | onto dry ground below you (straight out of the plane) |
| `goto <x> <z>` | onto the ground at a point of the map (to try something out there) |
| `bring mate [metres]`, `down mate` | `mate` is your first squadmate; negative metres: behind |

Several commands at once, with `;`: `/rcon bots passive on; land; give gun scarh; give sight 3`;
the login can come first on the same line: `/rcon login test; bots passive on; give gun awm`.
| `boom <x> <y> <z> [radius]` or `boom <player> [distance] [radius]` | an explosion at a point or in front of a player, to try how things break |
| `set <key> <value>` | `scorelimit`, `timelimit`, `siegelives`, `siegefoes` (2–30 attackers at once, to measure the FPS; `0`: as always; not saved to the config), `sabtime`, `rounds`, `bombtimer`, `planttime`, `defusetime`, `ff`, `autobalance`, `maxplayers`, `brmaxplayers`, `password`, `name`, `motd`, `botskill`, `spawnprotect`, `postmatch`, `bleedtime`, `revivetime`, `revivehp` |
| `save` | save the current settings into the config |

**Trying the interactions by hand** (supply crates, reviving, the bomb) on your own host:

```sh
toon-warfare --host --map island --mode br --bots 7 --squad 2 --rcon test   # squads of 2: a bot is your mate
toon-warfare --host --map depot --mode sab --bots 5 --rcon test             # Sabotage
```

In the game: `T` (chat) → `/rcon login test`, then `/rcon drop here`, `/rcon down <mate's name>`
(the name is in the squad list or `/rcon status`), `/rcon give bomb`. Without `--rcon`, in-game
administration is off.

**Getting to a battle royale's end quickly** (your report, the results screen, the MVP, the
awards, the moments' replays):

```sh
toon-warfare --host --map island --mode br --bots 15 --squad 2 --rcon test
```

1. Jump, and let the bots fight for 2–3 minutes (that is where moments come from: kills from
   afar, squads wiped out, streaks). `T` → `/rcon login test; set postmatch 40` for a longer
   results screen.
2. `/rcon zone next`: the zone shrinks now, over 15 s; repeat every ~20 s.
3. **Your report:** die (or `/rcon kill <your name>`) while your squadmate lives: "You are out —
   your squad plays on"; `K` to watch on.
4. **The end:** when one squad is left (or every person is out), the results screen as in
   Sabotage; `Tab` for the table, `Space` for the next moment.
5. **Winning:** `/rcon status` (the squad is in the "team" column), then `/rcon kill <id>` for
   everybody not in your squad: the gold "WINNER!" banner.

How long the replays took and how much they weighed is in the server log: "Повтори моментів:
… має всі 6 за 4.8 с, 65.6 КБ".

> ⚠️ The web panel works over plain HTTP. To manage it over the internet, put an HTTPS proxy
> (nginx/Caddy, or a Cloudflare Tunnel) in front of it or open the TCP port only to your own IPs.
> After 5 failed logins the IP is locked out for a minute.

## Performance on weak PCs

The picture: cartoon lighting with cool shadows and a warm sun, a sun with a halo and slowly
drifting clouds, water with ripples, glints towards the sun and foam by the shore (lighter in the
shallows), leaves swaying in the wind, haze that thins out with height. The finished frame gets a
light **colour grade** (contrast, saturation, darker corners; turned off in "Video"): all of it is
done in the passes that are there anyway and barely touches the FPS. On big maps **grass** grows
around the player (in "Video": none / sparse / dense; off at low quality), in the rain drops
splash on the ground and roofs, and a round may fall on a **moonlit night** with stars. Bullets
leave marks on walls and the ground, hits in the ground and in a wall look different, smoke
trails from the muzzle after a shot, and the view leans a little in a strafe. The costlier effects
are switched on separately in "Video": **FXAA anti-aliasing** (a quick stand-in for multisampling)
and **bloom** (the sun, fire, flashes).

* Rendering: OpenGL 2 / GLES 2, lighting "baked" into the vertices (no complex shaders), map
  geometry from simple boxes, hundreds of triangles per character.
* **Settings → Video** (in the main menu and in the pause menu) has everything that affects speed:
  * **quality presets** "Low / Medium / High / Max" in one click (the options below can then be
    tweaked, and the quality becomes "custom"). The first launch starts on High, and in the first
    match the game watches how smooth live play is (not the plane before the jump, a menu, a
    killcam or a minimised window; the first 10 s do not count): if the slowest 1% of frames fall
    under 45 FPS, it steps the preset down and watches again. A message says so in the middle of
    the screen; **F10** within 12 s brings the preset back. The video page then shows "(picked
    automatically)". Options you changed yourself are left alone; the check happens once;
  * **render scale**: 3D is drawn at a lower resolution and scaled up (the HUD stays sharp).
    50–70% helps old integrated graphics a lot;
  * **view distance** (50–100%): on big maps nearer fog, less ground and fewer houses in view;
  * **shadows** and their **quality** (a 1024 / 2048 / 4096 shadow map), **textures**, **cartoon
    outlines** (off: half the triangles), **edge smoothing** (off / 2× / 4×, a click goes
    round; High takes 2×, Ultra 4×);
  * **effects** (smoke, dust, sparks: few / normal / many);
  * **fullscreen**, **vertical sync** and **FPS limit**.
* **FPS stuck at 60?** That is vertical sync (vsync): frames are tied to the monitor's refresh
  rate. Turn off "Vertical sync" in the video settings and restart the game. Then "FPS limit"
  appears (60 / 120 / 144 / 165 / 240 / unlimited). On a 60 Hz monitor you will not see more than
  60 frames, but the input lag gets lower (frames may tear). One run without vsync:
  `toon-warfare --no-vsync`. The real FPS and the longest frame per second in the console:
  `--log-fps`.
* **Smooth aiming**: "Mouse smoothing" (on by default) averages the mouse movement over two frames
  when the mouse's polling rate (125–1000 Hz) does not match the FPS and the view would otherwise
  move in small steps. For the smoothest movement you need an even FPS: vsync or an FPS limit a
  little below what the PC holds steadily, and on weak PCs a lower "Render scale".
* The view glides smoothly over stairs, stance changes and small position corrections from the
  server, so there are no jerks even at 60 FPS.
* The server is very light: a ~2 MB binary, a few MB of memory, 30 ticks a second.

## Architecture

```text
crates/
  shared/   shared logic: constants, tuning.rs (movement and gun settings), guns and loadouts,
            maps (generated from boxes), movement physics (AABB + a grid), raycasts and
            hitboxes, the protocol, the reliable UDP channel
  server/   the dedicated server (a library + the toon-server binary):
            game/ (the Game state; player, connect, teams, spawn, handle — client messages,
            movement — position checks, match_flow, tick, visibility, snapshot),
            combat.rs (shooting, lag compensation, grenades, the knife, killstreaks, the
            helicopter), sab.rs (Sabotage), br/ (battle royale: round, plane, zone,
            airdrop, loot, inventory, downed, spectate, bot_goal), bots.rs + nav.rs (bots,
            step by step: perception, target, aim, shooting, movement; A*), admin.rs
            (commands, bans), registry.rs (player history), master.rs (the public list),
            http.rs + web/ (the admin panel), netserver.rs (the UDP loop)
  client/   the game toon-warfare: main.rs (the main loop and the screens: menu, connecting,
            game), args.rs (the command line), clock.rs (the clock; --fixed-clock for
            screenshots), game/ (net, snapshot — interpolation, input — the frame step by
            step, weapons, interact, ping, replay, spectate, modes), render.rs, models.rs,
            mesh.rs (toon shading), hud/ (scope, minimap, killfeed, scoreboard, markers,
            br_*, weapon_panel, chat, icons, overlay), menu.rs, audio/ (sfx, synth, spatial,
            bank, mixer), effects.rs, ruins.rs (pieces falling)
```

* **Behaviour snapshots** guard refactors: `crates/server/tests/golden.rs` plays a team
  deathmatch and a battle royale with bots on a fixed seed and compares a hash of everything
  that happened with `tests/golden/` (only where the system maths gives the same last bits as when the snapshot was taken: on another processor the comparison is skipped, and says so); `synthesis_is_unchanged` does the same for every
  synthesised sound; `tools/screens.sh` shoots the menu, the HUD, the scope, the Esc menu and
  the battle royale inventory on a fixed clock, and `tools/screens-diff.sh` compares two sets
  pixel by pixel. The code style is in [`STYLE.md`](STYLE.md) (in Ukrainian).

* **Destruction** — `shared/destruct.rs`: a blast cuts cubes out of the map's boxes, pieces
  left unsupported fall into a heap, posts and trees topple, tall narrow things (cranes,
  towers) fall over whole, the terrain gets a crater. The
  code is deterministic, so the server sends only the list of blasts and the clients and the
  server end up with the same map (checked by `crates/server/tests/wreck.rs`).

* **Using things** is one system (`shared/interact.rs`, the server's `server/src/interact.rs`):
  a `Kind` (gun, loot, box, supply crate, door, seat, revive, bomb, site), each with its reach
  and how it is measured, tap or hold, its weight in the choice, its cone and its hint
  (`lang::prompt`). `interact::choose` picks the target the same way for the client (the
  hint), the server (the check: reach with `LAG_SLACK`, rays "not through a wall") and the
  bots. On the wire, one `C2S::Interact { kind, id, action }` and one answer
  `S2C::InteractResult` (or why not); holds are counted by the server (`Player::hold`) and
  broken off by moving away, losing sight, attacking, being hurt. To try it by hand: the
  `drop`, `down` and `give bomb` commands (see administration).

  **Adding a new thing to use** (say, a light switch, `Kind::Switch`):
  1. `shared/interact.rs`: the `Switch` variant and its line in each `match` of the table
     (`reach`, `measure`, `held`, `bias`, `cone`, `lift`, `prompt`; the verb in
     `lang::prompt`); the compiler points at every place a line is missing.
  2. `server/src/interact.rs`: where it is (`thing_pos`) and what a tap does (`try_interact`:
     one `Kind::Switch => …` arm). The state, reach and wall checks are shared already.
  3. `client/src/game/interact.rs`: add the switches to `usable_things` (where, and the name
     for the hint). The hint, the feedback, refusals and the bots (through `choose`) work as
     they are.
  The protocol changes (a new `Kind` variant): bump `PROTOCOL_VERSION` and rewrite
  `protocol.lock` (the test says how).

* **The server is authoritative** over health, hits, ammo, the score, the bomb and killstreaks.
* Movement: **client-side prediction** with the same physics (`shared/physics.rs`) + server checks
  of speed and walls with position corrections.
* Hits: **server-side hitscan with lag compensation**: a shot carries the moment the client
  showed (in ticks), and players' positions are rewound to it, within ±50 ms of what the
  client's ping and interpolation delay explain (the lag's spread), and `max_rewind` at most
  (0.4 s by default; a 30-tick-a-second history). A stamp moved further back, to reach a target
  that has run into cover since, is moved back into that window. A shot whose datagram was
  lost and went again (+120 ms) also carries the client's clock: if the server did miss a
  datagram of the player's then, the window moves by that lateness (0.3 s at most, and
  within `max_rewind`). With no datagram missing the lateness is not believed, so a stamp
  cannot be moved back that way. Picking up a knocked-down player
  is measured the same way, to where the client shows them.
* Network: UDP, its own light reliable channel (ack + resend) for events and unreliable snapshots
  at 30 Hz; other players are interpolated with a delay that follows the network: as long as
  the last few seconds had to wait for a new snapshot, and 10 ms more (50-250 ms; about 60 ms on
  a good connection). The client tells the server in every input. Each shot's effect goes in
  two snapshots in a row (numbered), so one lost or late snapshot does not lose it. Messages are encoded compactly
  (variable-length numbers); guns, supplies and boxes on the ground are not in every snapshot: the
  client gets only the changes nearby. **A snapshot goes as changes only** against the one the
  client acknowledged (it sends the newest it put together in every input; the server keeps the
  last 32). No acknowledgement, a stale or nonsensical one: a whole one goes. Other players'
  positions go in steps of 1.6 cm and their angles in 1/65536 of a turn; your own are exact.
  Datagrams from the server are squeezed with LZ4 when that makes them smaller. In a battle
  royale of 64 that is ~9 KB/s down per player (whole snapshots were ~32 KB/s). Whatever does not
  fit in a datagram (1100 bytes) is cut into pieces by the game itself, not by the network. The server checks clients' movement: speed, walls and height (you
  cannot rise higher than a jump above where you last stood).
* **Against wallhacks.** Enemies a player cannot see are not sent to them at all: ten times a
  second, for every living player, the server casts lines from their eyes (and from where the eyes
  will be a moment later) to an enemy's head, body, feet, sides and where the enemy is heading;
  walls, floors, cloth and the ground block the view. Whoever goes out of sight stays in the data
  for another 0.6 s (no popping out at a corner). Always sent: teammates, the squad, enemies on the
  radar (UAV, gunfire), in the air, in a vehicle and those walking or running close by (they can
  be heard anyway: ~22 m walking, ~34 m running; not when crouching, lying or with Dead Silence).
  So a cheat that draws players through walls simply has nobody to show.

## Development and tests

```sh
cargo test --release
```

* `shared`: physics (walking, walls, stairs, the jump, stances, spawns on every map),
  raycasts/hitboxes, damage falloff, the reliable channel with packet loss, map dressing (both
  halves get the same cover, every passage can be walked).
* `server`: A* reachability on every map; bot simulations of matches (TDM and Sabotage: kills,
  planting the bomb, winning a round); the battle royale; admin commands; hostile clients
  (fuzzing); visibility (enemies behind walls are not sent); an end-to-end test over real UDP
  (connecting, team/class, movement without corrections, a shot).
* `client`: synthesis of every sound (no NaNs, no clipping).

For automatic screenshots the client has `--auto --team allies|axis|spec`,
`--screenshot file.png`, `--screenshot-after seconds`, `--screenshot-frames N` (N frames in a
row, `file_0.png`…: what shows in one frame and is gone in the next), `--screenshot-killcam
seconds` (a shot in the middle of the killcam) and `--score-limit N` (a short match on a local
server).

**A bad network on demand.** The client and the server take `--net-lag MS` (each datagram's
lag one way), `--net-jitter MS` (± spread; datagrams can overtake each other), `--net-loss %`
(the share lost) and `--net-seed N`. On the client this spoils both ways of its connection, on
the server both ways of every player's (turn it on at one end). The client writes what exactly
got lost (inputs, snapshots, shot effects, melee swings…), how long reliable messages took and
how many frames had nothing new to interpolate towards into its `--profile` report (the
"Network" section); the server into its log every 30 s. `--auto-play` makes the client play by
itself (run, jump, crouch, aim, fire bursts, tap the use key). `tools/net-sim.sh DIR` runs it
all on the profiles "good", "Wi-Fi" (ping 60 ± 20 ms, 1%) and "bad" (150 ± 50 ms, 5%).

The plan and the task list: [PLAN.md](../PLAN.md).

License: GNU GPL 3.0 or later ([LICENSE](../LICENSE)); third-party models, fonts and sounds keep
their own licenses ([THIRD_PARTY.md](../THIRD_PARTY.md)).
