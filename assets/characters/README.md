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

`zombie.bin` is the zombie of the siege mode: the same format (`TWC1`), but a skeleton of its
own (21 bones, named as the soldiers') with the clips `Idle`, `Walk` and `Run`. The owner of the
project supplied it, and it is kept exactly as given.

`zombie_extra.bin` is generated from it and from the same zombie's `.glb` and texture (these two
are not in the repository):

```
python3 -I tools/build_zombie.py zombie.bin zombie.glb zombie_diffuse.png \
    assets/characters/zombie_extra.bin
```

It adds what `zombie.bin` has not: the clips `Attack` and `Hit`, `ZombieFar` (1000 triangles, for
those further away) and `ZombieFine` (13 700 triangles, coloured by the texture, for the lobby).
Clips are found by name and those in `zombie.bin` come first, so an `Attack` or `Hit` drawn by
hand only has to be put in there (30 fps, no movement of the root; the blow lands at 0.4 s of
`Attack`).

The files keep the colours as they came; the client makes them livelier when it loads them
(`vivid` in `crates/client/src/character.rs`). A zombie's arms are lifted in code too
(`ARMS_OUT` in `soldier.rs`), on top of `Idle`, `Walk` and `Run`.
