# Characters

`characters.bin` holds the soldier models and their walk/run/idle animations from the
**Ultimate Animated Character Pack** by [Quaternius](https://quaternius.com), released under
CC0 1.0 (public domain) — thank you, Quaternius!

The file is generated from the pack's glTF files:

```
python3 -I tools/convert_characters.py <pack>/glTF assets/characters/characters.bin
```

The script keeps the models and clips listed at its top, welds duplicate vertices and gives
the bare feet a boot material. The game loads it in `crates/client/src/character.rs`.

## The zombie

`zombie.twc` is the zombie of the siege mode: a skeleton, clips and texture of its own. The owner
of the project supplied it as two `.glb` files (not in the repository): `zombie_low.glb` for the
battle and `zombie.glb` for the lobby. The game's file is generated from them:

```
python3 -I tools/build_character.py assets/characters/zombie.twc \
    --near zombie_low.glb --fine zombie.glb --far 1000 --texture 512 \
    --grade 1.4,1.1 --no-ink '#e2d8bd,#45443c,#ece3cf'
```

It holds three models: `Near` (3705 triangles, texture 512x512), `Fine` (14 737 triangles, texture
1024x1024, the lobby only) and `Far` (1000 triangles made from `Near`, coloured by its vertices).
Eyes, teeth and nose (`--no-ink`: parts of these colours) get no outline.

## The survivor

`survivor.twc` was made the same way from the owner's `survivor2_low.glb` and `survivor2.glb`:

```
python3 -I tools/build_character.py assets/characters/survivor.twc \
    --near survivor2_low.glb --fine survivor2.glb --far 1000 --texture 512 \
    --grade 1.3,1.1 --keep-hue --no-ink '#3a3836'
```

`Near` has 4490 triangles, `Fine` 15 440, `Far` 999. It has no clip `Attack` (only a siege's zombies
claw), and two bones more: `Backpack` and `Goggles`.

## The rogue

`rogue.twc`, from the owner's `rogue_low.glb` and `rogue.glb`:

```
python3 -I tools/build_character.py assets/characters/rogue.twc \
    --near rogue_low.glb --fine rogue.glb --far 1000 --texture 512 \
    --grade 1.3,1.1 --keep-hue --no-ink '#4a3a2e' --prop Coin
```

`Near` has 4252 triangles, `Fine` 15 453, `Far` 999. `Coin` (160) is drawn only in the lobby,
while the clip `IdleSpecial` tosses it. Five bones of its own: `Cape.1` to `Cape.3`, `HoodTip` and `Coin`.
27 bones are the most there may be (`character::MAX_BONES`, the shader's array).

## The cyber

`cyber.twc`, from the owner's `cyber_low.glb` and `cyber.glb`:

```
python3 -I tools/build_character.py assets/characters/cyber.twc \
    --near cyber_low.glb --fine cyber.glb --far 1000 --texture 512 \
    --grade 1.3,1.1 --keep-hue --no-ink '#342d2a' --prop Drone
```

`Near` has 4141 triangles, `Fine` 16 169, `Far` 1000. `Drone` (1319) is on a bone of its own,
`Drone`. The eyes are `#2c2a2a`: the colour given is a little off it, away from the nearly as dark hair.

## The electrician

`electro.twc`, from the owner's `electro_low.glb` and `electro.glb`:

```
python3 -I tools/build_character.py assets/characters/electro.twc \
    --near electro_low.glb --fine electro.glb --far 1000 --texture 512 \
    --grade 1.3,1.1 --keep-hue --no-ink '#26261a' --light Spark
```

`Near` has 4493 triangles, `Fine` 17 463, `Far` 997. `Skeleton` (7000), `Wires` (360) and `Arcs` (968, they
glow) are seen only in `Emote`, when the `.glb` says; the body but for the helmet is hidden meanwhile.
27 bones: `Helmet`, `Hammer`, `Meter`, `Wire.L`, `Wire.R` and `Spark` are its own. `Spark` carries nothing:
the blue light of the discharge comes from there. Its crackle is synthesized (`Sfx::Zap`).

## Another character with a skeleton of its own

The same script takes any `.glb` with one skeleton and one texture, of however many meshes.
`crates/client/src/character.rs` (`parse_own`) finds bones by their names. These must be there:
`Body`, `Hips`, `Abdomen`, `Torso`, `Neck` and, with `.L` and `.R`, `UpperArm`, `LowerArm`, `Fist`,
`UpperLeg`, `LowerLeg`, `Foot`. Any others (`Jaw`, `Backpack`, `Goggles`, `Cape.1`) are moved by the clips.
The clips `Idle`, `Walk`, `Run`, `Hit`, `Death`, `IdleSpecial`, `Emote` and `Victory` must be there too.
What is seen when is the `.glb`'s to say, in `extras`: `only_in_clips` (a list of clips) of a mesh's node, and
`visibility` of an animation, `{mesh: {"shown" or "hidden": [[from, to], ...]}}` in seconds. For a file that
does not say so, a `--prop` is drawn in the clips where its bone goes somewhere, and in no other. A mesh
without a texture glows. Outside those clips nothing of this is drawn or bent, and a clip cut short has
the usual body back in the same frame: nothing is remembered from one frame to the next.

In the code: a line in `character::KINDS` (the file, the colours of the first-person arms, how it lies) and
the character's name in `crates/shared/src/skins.rs`, with its number in `own_body`.
