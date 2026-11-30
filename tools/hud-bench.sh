#!/usr/bin/env bash
# The HUD's cost on Low, before and after a change:
#   tools/hud-bench.sh OUT_DIR [BIN]
# Two scenes, 20 s each: a battle royale squad of four (names, downed badges, arrows) and a
# full team deathmatch team (six allies: names, marks, silhouettes). Prints hud / world /
# frame from each report (docs/PERF.md keeps the numbers).
set -u
OUT=${1:?usage: tools/hud-bench.sh OUT_DIR [BIN]}
BIN=${2:-target/release/toon-warfare}
mkdir -p "$OUT"
C="--no-sound --no-update --no-vsync --profile 20 --video low"
"$BIN" $C --profile-out "$OUT/br.md" --host --seed 7 --auto --map island --mode br --bots 15 --squad 4 --br-jump
"$BIN" $C --profile-out "$OUT/tdm.md" --host --seed 7 --auto --map depot --mode tdm --bots 11 --gun uar15
for f in br tdm; do
    echo "== $f"
    grep -E "frames:|^\| (hud|world|gpu: world|gpu: hud|frame) " "$OUT/$f.md"
done
