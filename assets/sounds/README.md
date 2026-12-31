# Sounds

Every sound in the game is synthesized at start-up, so the game needs no audio files.
Any of them can be replaced with a real recording: put a `.ogg` or `.wav` file (mono or
stereo, any sample rate) with the right name into this folder, next to the game
(`<game folder>/assets/sounds/`) or in the folder the game is started from. Extra
variants that are picked at random go into `<name>_2.ogg`, `<name>_3.ogg`, … (up to 8).

Only use recordings you are allowed to ship with the game, for example CC0 packs.

Built in (compiled into the game; files with the same names placed next to the game
replace them): recorded shots for every gun but the RPG, the crossbow and the bow (several
guns share a family's takes, see the table), the reload sounds listed below, the shotguns'
pump and shells, gunfire far away, hits, headshots, kills, bullets hitting a body, being
hurt, footsteps on hard floors and on soft ground (6 takes each), the explosion, doors
opening and shutting (3 takes each), the rain and the helicopter. Every other sound is
synthesized. `tools/cut_sounds.py` rebuilds most gun files from the original pack (free
recordings from Pixabay and QuickSounds.com); `tools/cut_cc0_sounds.py` and
`tools/cut_combat_sounds.py` the rest from the CC0 recordings credited at the end of this file.

Reload sounds can be given per weapon: `mag_out_<gun>`, `mag_in_<gun>`, `bolt_<gun>` (the
gun names as in the `gun_*` files). A weapon without its own falls back to `mag_out`,
`mag_in`, `bolt` (built in: the MP5's). Built in: `ak47` (magazine in, charging handle), `mp5`
(all three, two magazine-in takes), `p90` (all three), `m249` and `rpd` (all three, two bolt
takes), `usp` (slide).

| File | Sound |
|---|---|
| `gun_m4` | UAR-15 and Fort-221 shot (close) |
| `gun_ak47` | AK-12 and SCAR-H shot |
| `gun_p90` | Vector and MP7 shot |
| `gun_mp5` | Bizon shot |
| `gun_m40` | SVD, Mk 14, Barrett and Alligator shot |
| `gun_r700` | AWM shot |
| `gun_m249` | Negev shot |
| `gun_rpd` | PKM shot |
| `gun_m9` | Fort-17 shot |
| `gun_usp` | Glock 18 shot |
| `gun_deagle` | revolver shot |
| `gun_aa12`, `gun_ksg` | the shotguns' shots |
| `gun_rpg7`, `gun_crossbow`, `gun_bow` | RPG-7, crossbow, bow |
| `heli_gun` | helicopter door gun |
| `far` | any gunfire far away (muffled, mostly echo) |
| `explosion` | grenade / airstrike / bomb |
| `smoke` | smoke grenade popping and hissing |
| `hit` | hitmarker tick |
| `hit_head` | headshot ding |
| `kill` | kill confirmation |
| `step` | footstep on a hard floor |
| `step_soft` | footstep on earth, grass or sand (big maps); `step` without it |
| `land` | landing after a jump |
| `mag_out` | magazine out |
| `mag_in` | magazine in |
| `bolt` | charging handle / bolt |
| `pump` | shotgun pump |
| `shell_in` | shotgun shell loaded |
| `shell` | brass casing on the floor |
| `raise` | weapon raised |
| `empty` | dry fire click |
| `knife` | knife swing |
| `knife_hit` | knife hit |
| `flesh` | bullet hitting a body |
| `whiz` | bullet flying past |
| `beep` | bomb beep |
| `jet` | jet flying over |
| `click` | menu click |
| `streak` | killstreak ready |
| `hurt` | taking damage |
| `bomb` | bomb planted / defused jingle |
| `heli` | helicopter rotor (looped: must loop seamlessly) |
| `drone` | drone rotors (looped) |
| `rain` | rain all around (looped) |
| `engineidle`, `enginerun` | a car or boat engine ticking over, pulling (looped) |
| `whistle` | a shell coming down |
| `crumble`, `treefall` | a wall coming down, a tree |
| `tick`, `tickhigh`, `siren` | the countdown, the overtime's alarm |
| `ping`, `matedown` | a squadmate's ping, a squadmate knocked down |
| `door`, `door_shut` | a door opening, shutting; a click without them |

`cargo test -p toon_client dump_sounds` with `TW_SOUND_DUMP=<folder>` writes the
synthesized versions as WAV files, handy for comparing.

## Credits

Recordings from [OpenGameArt](https://opengameart.org), all released as **CC0** (public
domain) on their pages; cut and levelled by `tools/cut_cc0_sounds.py`:

| Sounds | Source page |
|---|---|
| `step*`, `step_soft*` | `/content/fantozzis-footsteps-grasssand-stone` (Fantozzi's Footsteps, by qubodup) |
| `door*`, `door_shut*` | `/content/door-open-door-close-set` (by qubodup) |
| `explosion` | `/content/chunky-explosion` |
| `rain` | `/content/amb-rain-loop-1` |
| `heli` | `/content/helicopter-sfx` |

From [Kenney](https://kenney.nl) (CC0, the packs "Impact Sounds" and "Interface Sounds"): `hit*`,
`hit_head*`, `kill`, `flesh*`. From [Freesound](https://freesound.org), picked there under its
**CC0** filter; cut and levelled by `tools/cut_combat_sounds.py`:

| Sound | Author | Page |
|---|---|---|
| `hurt` | unfa | https://freesound.org/s/719053/ |
| `hurt` | mrfossy | https://freesound.org/s/547209/ |
| `hurt` | vmgraw | https://freesound.org/s/257709/ |
| `gun_aa12` | db465 | https://freesound.org/s/865986/ |
| `gun_aa12` | lemudcrab | https://freesound.org/s/163455/ |
| `gun_aa12` | coolguy244e | https://freesound.org/s/266977/ |
| `gun_ksg` | hyperix6 | https://freesound.org/s/660299/ |
| `gun_ksg` | pgi | https://freesound.org/s/257963/ |
| `gun_ksg` | michorvath | https://freesound.org/s/427595/ |
| `pump` | dasbutcher84 | https://freesound.org/s/449614/ |
| `pump` | krovi | https://freesound.org/s/613801/ |
| `shell_in` | maximbomba | https://freesound.org/s/432141/ |
| `far` | resaural | https://freesound.org/s/541164/ |
| `far` | signaturesoundsorg | https://freesound.org/s/876006/ |
