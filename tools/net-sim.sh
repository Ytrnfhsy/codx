#!/usr/bin/env bash
# What a bad network costs the game: hosts a match, plays it by itself (--auto-play) over
# a network made bad on purpose, and prints what got lost, by kind (inputs, snapshots,
# shot effects…), how long reliable messages took and how often the game had nothing new
# to show players with.
#   tools/net-sim.sh OUT_DIR [BIN]
# Profiles (ping is the round trip: each way gets half of it and half the jitter; the
# loss is each way's):
#   good  — as it is
#   wifi  — ping 60 ± 20 ms, 1% lost
#   bad   — ping 150 ± 50 ms, 5% lost
# SCENES="tdm br" (default both), SECS=30, PROFILES="good wifi bad"; HITCH=80 makes one
# frame a second 80 ms longer (a slow machine), to see that is not taken for the network.
set -u
OUT=${1:?usage: tools/net-sim.sh OUT_DIR [BIN]}
BIN=${2:-target/release/toon-warfare}
SECS=${SECS:-30}
mkdir -p "$OUT"
if [ -z "${DISPLAY:-}" ]; then
    Xvfb :96 -screen 0 1280x720x24 >/dev/null 2>&1 &
    XPID=$!
    export DISPLAY=:96
    sleep 1
fi
profile() { # name → switches
    case $1 in
        good) echo "" ;;
        wifi) echo "--net-lag 30 --net-jitter 10 --net-loss 1" ;;
        bad) echo "--net-lag 75 --net-jitter 25 --net-loss 5" ;;
    esac
}
scene() { # name → switches
    case $1 in
        tdm) echo "--map depot --mode tdm --bots 11 --gun uar15" ;;
        br) echo "--map island --mode br --bots 23 --br-jump" ;;
    esac
}
for sc in ${SCENES:-tdm br}; do
    for pr in ${PROFILES:-good wifi bad}; do
        f="$OUT/$sc-$pr.md"
        # shellcheck disable=SC2046
        "$BIN" --no-sound --no-update --no-vsync --video low --profile "$SECS" \
            --profile-out "$f" --host --seed 7 --net-seed 7 --auto --auto-play \
            $(scene "$sc") $(profile "$pr") ${HITCH:+--frame-hitch "$HITCH"} \
            >"$OUT/$sc-$pr.log" 2>&1
        echo "=== $sc, $pr"
        sed -n '/^## Network/,$p' "$f" | tail -n +3
    done
done
[ -n "${XPID:-}" ] && kill "$XPID"
