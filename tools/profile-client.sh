#!/usr/bin/env bash
# Measures the client on this computer: every scene with the Low and the High preset,
# SECS seconds each (after a 5 s warm-up), one Markdown report per run in OUT_DIR.
#   tools/profile-client.sh [OUT_DIR] [SECS]
#   ONLY='canyon|br-field' tools/profile-client.sh OUT_DIR   (only the scenes it matches)
# The game must be closed. Your saved settings are not changed (--video is for one run).
set -u
OUT=${1:-profile}
SECS=${2:-30}
BIN=${BIN:-target/release/toon-warfare}
mkdir -p "$OUT"
COMMON="--no-sound --no-update --no-vsync --profile $SECS"
GAME="--host --seed 7 --auto"
scene() { # name args...
    local name=$1
    shift
    [[ -z "${ONLY:-}" || "$name" =~ $ONLY ]] || return 0
    for v in low medium high; do
        echo "== $name ($v)"
        "$BIN" $COMMON --video $v --profile-out "$OUT/$name-$v.md" "$@"
    done
}
scene menu
scene tdm $GAME --map depot --mode tdm --bots 9 --gun uar15
# a siege's twelfth wave: up to eleven attackers and a squad of three
scene siege $GAME --map depot --mode siege --rcon t --exec "set siegelives 9; wave 12" --gun uar15
# the same wave, all zombies
scene zombies $GAME --map depot --mode siege --rcon t --exec "set siegelives 9; wave 12 zombies" --gun uar15
# that many of them in rows before the camera all the time, always seen from the same place
# (as many as the game sends at one person, at a full squad, and more than it ever does)
for n in 10 20 30; do
    scene parade$n $GAME --map depot --mode siege --rcon t --exec "bots parade on; set siegefoes $n; wave 12 zombies" --gun uar15
done
scene br-town $GAME --map island --mode br --bots 31 --team spec \
    --spec-at -180,9.6,-80 --look-at -60,9,-80
scene br-field $GAME --map island --mode br --bots 31 --team spec \
    --spec-at 60,11.2,-700 --look-at -120,9,-80
scene br-drop $GAME --map island --mode br --bots 31 --br-jump
scene scope8x $GAME --map site --mode tdm --bots 9 --gun awm --ads
# the canyon (greybox): the view from the great mesa over the valleys, the open Valley of
# Winds, the canyon's floor between its walls
scene canyon-plateau $GAME --map canyon --mode br --bots 31 --team spec \
    --spec-at 386,100.8,-498 --look-at 100,34,-200
scene canyon-valley $GAME --map canyon --mode br --bots 31 --team spec \
    --spec-at 130,33.8,60 --look-at -200,34,-300
scene canyon-floor $GAME --map canyon --mode br --bots 31 --team spec \
    --spec-at -300,20.8,125 --look-at -100,19,165
# (step 2a) down Copper Gulch's main street, over the station's wagons and depot
scene canyon-town $GAME --map canyon --mode br --bots 31 --team spec \
    --spec-at -200,47,-640 --look-at -60,47,-640
scene canyon-station $GAME --map canyon --mode br --bots 31 --team spec \
    --spec-at 250,58,-130 --look-at 280,35,-200
# (the sample: Copper Gulch rebuilt with the style kit, the north valley with relief and
# cover) along the valley between the town and the station
scene canyon-north $GAME --map canyon --mode br --bots 31 --team spec \
    --spec-at -100,43.2,-480 --look-at 100,40,-420
echo "Reports: $OUT/"
