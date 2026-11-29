#!/usr/bin/env bash
# What each option of the High preset costs on this computer: every scene with High, then
# with one option lowered at a time; SECS seconds each (after a 5 s warm-up). The reports go
# to OUT_DIR and a summary table (frame time against plain High) to OUT_DIR/summary.md.
#   tools/option-costs.sh [OUT_DIR] [SECS]
# The game must be closed. Your saved settings are not changed.
set -u
OUT=${1:-option-costs}
SECS=${2:-20}
BIN=${BIN:-target/release/toon-warfare}
mkdir -p "$OUT"
COMMON="--no-sound --no-update --no-vsync --profile $SECS --video high"
GAME="--host --seed 7 --auto"
VARIANTS=(
    "high:"
    "msaa-4:msaa=4"
    "no-msaa:msaa=0"
    "fxaa:msaa=0 fxaa=true"
    "no-shadows:shadows=false"
    "shadows-1:shadow_quality=1"
    "no-outlines:outlines=false"
    "no-bloom:bloom=false"
    "no-grass:grass=0"
    "scale-0.8:render_scale=0.8"
    "view-0.8:view_distance=0.8"
    "no-textures:textures=false"
)
run() { # scene variant args...
    local scene=$1 variant=$2
    shift 2
    local name=${variant%%:*} set=() kv
    for kv in ${variant#*:}; do set+=(--set "$kv"); done
    echo "== $scene / $name"
    "$BIN" $COMMON "${set[@]}" --profile-out "$OUT/$scene-$name.md" "$@"
}
for v in "${VARIANTS[@]}"; do run tdm "$v" $GAME --map depot --mode tdm --bots 9 --gun uar15; done
for v in "${VARIANTS[@]}"; do run br-town "$v" $GAME --map island --mode br --bots 31 --team spec \
    --spec-at -180,9.6,-80 --look-at -60,9,-80; done
for v in "${VARIANTS[@]}"; do run scope8x "$v" $GAME --map site --mode tdm --bots 9 --gun awm --ads; done

# the summary: mean frame, its difference from plain High, p99, 1% low
{
    echo "| scene | variant | frame ms | vs High | p99 ms | 1% low FPS |"
    echo "|---|---|---:|---:|---:|---:|"
    for scene in tdm br-town scope8x; do
        num() { sed -n "s/.*$1\([0-9.]*\) $2.*/\1/p"; }
        base=$(grep -o '\*\*.*\*\*' "$OUT/$scene-high.md" 2>/dev/null | num 'on average (' ms)
        for v in "${VARIANTS[@]}"; do
            f="$OUT/$scene-${v%%:*}.md"
            [ -f "$f" ] || continue
            line=$(grep -o '\*\*.*\*\*' "$f")
            ms=$(echo "$line" | num 'on average (' ms)
            p99=$(echo "$line" | num 'p99 ' ms)
            low=$(echo "$line" | num '1% low ' FPS)
            d=$(awk -v a="$ms" -v b="$base" 'BEGIN { if (b > 0) printf "%+.2f", a - b }')
            echo "| $scene | ${v%%:*} | $ms | $d | $p99 | $low |"
        done
    done
} > "$OUT/summary.md"
cat "$OUT/summary.md"
