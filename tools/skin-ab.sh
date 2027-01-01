#!/usr/bin/env bash
# What a crowd of one character costs against another, in one go on this computer: twenty
# of them before the camera with empty hands, every preset, taking turns (A B B A), so that
# a computer that warms up or is busy for a moment does not favour either.
#   tools/skin-ab.sh [OUT_DIR] [SECS]           about 4 minutes with 15 s a run
#   A=9 B=10 tools/skin-ab.sh                    the characters (`skins.rs`): the survivor, the electrician
#   PRESETS="low high" FOES=30 tools/skin-ab.sh
# The game must be closed; nothing else should run. Your saved settings are not changed.
set -u
OUT=${1:-skins}
SECS=${2:-15}
BIN=${BIN:-target/release/toon-warfare}
FOES=${FOES:-20}
A=${A:-9}
B=${B:-10}
mkdir -p "$OUT"
run() { # preset skin number
    local name=$1-skin$2-$3
    echo "== $name"
    "$BIN" --no-sound --no-update --no-vsync --profile "$SECS" --video "$1" --dress "$2" \
        --profile-out "$OUT/$name.md" --host --seed 7 --auto --map depot --mode siege \
        --rcon t --exec "bots parade on; set siegefoes $FOES; wave 12 zombies" \
        --gun uar15 >"$OUT/$name.log" 2>&1 || echo "   failed: $OUT/$name.log"
}
for v in ${PRESETS:-low medium high}; do
    run "$v" "$A" 1
    run "$v" "$B" 1
    run "$v" "$B" 2
    run "$v" "$A" 2
done
{
    echo "| run | FPS | 1% low | world (processor) | gpu: world | hud |"
    echo "|---|---:|---:|---:|---:|---:|"
    for f in "$OUT"/*-[12].md; do
        # (the hud is the same for both: where it differs, the computer did)
        awk -F'|' -v n="$(basename "$f" .md)" '
            /FPS on average/ { match($0, /[0-9.]+ FPS on/); fps = substr($0, RSTART, RLENGTH - 7)
                               match($0, /low [0-9.]+/); low = substr($0, RSTART + 4, RLENGTH - 4) }
            /^\| world/ { w = $3 } /^\| gpu: world/ { g = $3 } /^\| hud/ { h = $3 }
            END { print "| " n " | " fps " | " low " |" w "|" g "|" h "|" }' "$f"
    done
} | tee "$OUT/summary.md"
