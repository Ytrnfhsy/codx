#!/usr/bin/env bash
# Characters bent by the processor (`--bones cpu`) against the graphics card, in one go on this computer:
# twenty zombies before the camera, every preset, the two ways taking turns (A B B A), so
# that a computer that warms up or is busy for a moment does not favour either.
#   tools/bones-ab.sh [OUT_DIR] [SECS]          about 5 minutes with 15 s a run
#   OLD=path/to/older/toon-warfare tools/bones-ab.sh   (also an older build, on High)
#   PRESETS="low high" FOES=30 tools/bones-ab.sh
# The game must be closed; nothing else should run. Your saved settings are not changed.
set -u
OUT=${1:-bones}
SECS=${2:-15}
BIN=${BIN:-target/release/toon-warfare}
FOES=${FOES:-20}
mkdir -p "$OUT"
run() { # name preset binary args...
    local name=$1 v=$2 bin=$3
    shift 3
    echo "== $v: $name"
    "$bin" --no-sound --no-update --no-vsync --profile "$SECS" --video "$v" \
        --profile-out "$OUT/$v-$name.md" --host --seed 7 --auto --map depot --mode siege \
        --rcon t --exec "bots parade on; set siegefoes $FOES; wave 12 zombies" \
        --gun uar15 "$@" >"$OUT/$v-$name.log" 2>&1 || echo "   failed: $OUT/$v-$name.log"
}
for v in ${PRESETS:-low medium high}; do
    run cpu-1 "$v" "$BIN" --bones cpu
    run gpu-1 "$v" "$BIN" --bones gpu
    [[ -n "${OLD:-}" && $v == high ]] && run old-1 "$v" "$OLD"
    [[ -n "${OLD:-}" && $v == high ]] && run old-2 "$v" "$OLD"
    run gpu-2 "$v" "$BIN" --bones gpu
    run cpu-2 "$v" "$BIN" --bones cpu
done
{
    echo "| run | FPS | 1% low | world (processor) | gpu: world | hud |"
    echo "|---|---:|---:|---:|---:|---:|"
    for f in "$OUT"/*-[12].md; do
        # (the hud is the same both ways: where it differs, the computer did)
        awk -F'|' -v n="$(basename "$f" .md)" '
            /FPS on average/ { match($0, /[0-9.]+ FPS on/); fps = substr($0, RSTART, RLENGTH - 7)
                               match($0, /low [0-9.]+/); low = substr($0, RSTART + 4, RLENGTH - 4) }
            /^\| world/ { w = $3 } /^\| gpu: world/ { g = $3 } /^\| hud/ { h = $3 }
            END { print "| " n " | " fps " | " low " |" w "|" g "|" h "|" }' "$f"
    done
} | tee "$OUT/summary.md"
