#!/usr/bin/env bash
# Screenshots of the client for comparing before and after a refactor:
#   tools/screens.sh OUT_DIR
# Every scene runs on a fixed clock (--fixed-clock) and a hosted server with a fixed seed,
# with its own empty settings, under a virtual X display if there is none. Compare two
# runs with tools/screens-diff.sh.
set -u
OUT=${1:?usage: tools/screens.sh OUT_DIR}
BIN=${BIN:-target/release/toon-warfare}
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
WORK=$(mktemp -d)
if [ -z "${DISPLAY:-}" ]; then
    Xvfb :97 -screen 0 1280x720x24 >/dev/null 2>&1 &
    XPID=$!
    export DISPLAY=:97
    sleep 1
fi
shot() { # name after_seconds args...
    local name=$1 after=$2
    shift 2
    local home="$WORK/$name"
    mkdir -p "$home/.config/toon-warfare"
    # the same player, no FPS counter, no master server to ask
    cat >"$home/.config/toon-warfare/settings.json" <<JSON
{"name":"Tester","player_key":1,"party_token":"00000000000000000000000000000000",
 "show_fps":false,"master":"http://127.0.0.1:9"}
JSON
    HOME="$home" timeout 120 "$BIN" --no-sound --no-update --fixed-clock --lang uk \
        --screenshot "$OUT/$name.png" --screenshot-after "$after" "$@" \
        >"$WORK/$name.log" 2>&1 || echo "$name: exit $?" >&2
    [ -f "$OUT/$name.png" ] || [ -f "$OUT/${name}_0.png" ] ||
        { echo "$name: no screenshot (see $WORK/$name.log)" >&2; }
}
shot menu 3
shot tdm_hud 8 --host --map depot --mode tdm --bots 0 --seed 7 --auto --gun uar15
shot sniper_scope 9 --host --map depot --mode tdm --bots 0 --seed 7 --auto --gun awm --ads
shot tdm_fire 9 --host --map depot --mode tdm --bots 0 --seed 7 --auto --gun uar15 --hold-fire --pitch 0.2
# from above the yard: paint on the ground under the sleepers, the props and the outlines
shot depot_above 12 --host --map depot --mode tdm --bots 0 --seed 7 --no-hud --team spec --spec-at 0,30,-45 --look-at 0,0,0
shot look_scoreboard 8 --host --map depot --mode tdm --bots 5 --seed 7 --auto --open-scoreboard
shot esc_menu 8 --host --map depot --mode tdm --bots 0 --seed 7 --auto --open-menu
shot br_inventory 8 --host --map island --mode br --bots 0 --seed 7 --auto --open-inventory
# two guns with attachment cells under them, a backpack and what lies on the ground near by
shot br_inventory_ports 12 --host --map island --mode br --bots 0 --seed 7 --auto --br-jump --open-inventory --rcon t --exec "bots passive on; land; give gun scarh; give take backpack2; give take vest2; give take sight3; give take compensator; give take extmag; give take sight4; give take grip; give take medkit 3; give take frag 2; give take suppressor; give loot sight1; give loot suppressor"
# allies and scopes (players move in real time: look at these, screens-diff skips look_*)
R="--rcon t"
shot look_team_view 5 --host --map market --mode sab --bots 5 --seed 7 --auto
shot look_team_wall 8 --host --map depot --mode tdm --bots 5 --seed 7 --auto $R --exec "bots passive on; bring mate 12"
shot look_mate_view 9 --host --map island --mode br --bots 3 --squad 2 --seed 7 --auto --br-jump $R --exec "bots passive on; land; bring mate 25"
shot look_mate_wall 9 --host --map island --mode br --bots 3 --squad 2 --seed 7 --auto --br-jump --set xray_squad=true $R --exec "bots passive on; land; bring mate 25"
shot look_mate_down_behind 16 --host --map island --mode br --bots 3 --squad 2 --seed 7 --auto --br-jump $R --exec "bots passive on; land; down mate; bring mate -6"
shot look_mate_down_front 16 --host --map island --mode br --bots 3 --squad 2 --seed 7 --auto --br-jump --pitch -0.9 $R --exec "bots passive on; land; down mate; bring mate 4"
shot look_sight_held 9 --host --map depot --mode tdm --bots 0 --seed 7 --auto --gun awm --ads --pitch 0.6 --lock-range 450
shot look_sight_nothing 9 --host --map depot --mode tdm --bots 0 --seed 7 --auto --gun awm --ads --pitch 0.6
for s in 2 3 4; do
    shot look_sight_$s 14 --host --map island --mode br --bots 1 --seed 7 --auto --br-jump --ads $R --exec "bots passive on; land; give gun scarh; give sight $s"
done
# The canyon (greybox): from above, from the great mesa, the open valley, the canyon's floor,
# its wall close by and across it (shadows and the 2 m grid on the walls), the big map with
# the places' names
C="--host --map canyon --mode br --bots 0 --seed 7 --video high"
CS="$C --auto --no-hud --team spec"
shot canyon_above 12 $CS --spec-at 150,190,620 --look-at 0,20,150
shot canyon_plateau 12 $CS --spec-at 386,100.8,-498 --look-at 100,34,-200
shot canyon_valley 12 $CS --spec-at 130,33.8,60 --look-at -200,34,-300
shot canyon_floor 12 $CS --spec-at -300,20.8,125 --look-at -100,19,165
shot canyon_wall_near 12 $CS --spec-at -380,21.6,80 --look-at -380,32,40
shot canyon_wall_far 12 $CS --spec-at -330,38.3,54 --look-at -330,22,170
shot canyon_map 10 $C --auto --br-jump --open-map
# (step 2a) the places built for real: Copper Gulch, its adits, the airfield, the station,
# the plane wreck, the observatory, the stair tower with its bridge, the cleft's ladder,
# a homestead (docs/maps/canyon-2a keeps them)
shot canyon_town 12 $CS --spec-at 10,58,-590 --look-at -130,46,-655
shot canyon_adits 12 $CS --spec-at -125,66,-630 --look-at -125,46,-700
shot canyon_airfield 12 $CS --spec-at -590,62,-370 --look-at -720,46,-450
shot canyon_station 12 $CS --spec-at 250,58,-130 --look-at 280,35,-200
shot canyon_wreck 12 $CS --spec-at 175,45,60 --look-at 130,32,20
shot canyon_observatory 12 $CS --spec-at 720,118,-570 --look-at 640,98,-650
shot canyon_tower 12 $CS --spec-at 760,82,-395 --look-at 690,82,-445
shot canyon_cleft 12 $CS --spec-at 950,58,-575 --look-at 880,66,-580
shot canyon_homestead 12 $CS --spec-at -440,52,-100 --look-at -470,43,-130
# Sun shadows in every frame, not only in the one that redraws the shadow map: four
# frames in a row, long after it was drawn, each against the same frame with no shadows.
# (A texture the shadow map was bound as could be swapped for white before the frame was
# drawn: vendor/PATCHES.md, 5.)
S="--host --map island --mode br --bots 0 --seed 7 --auto --br-jump --video high --pitch -0.35"
shot shadows 10 $S --screenshot-frames 4
shot shadows_off 10 $S --screenshot-frames 4 --set shadows=false
for i in 0 1 2 3; do
    # pixels the shadows darken, above the chat (whose lines fade on their own)
    n=$(compare -metric AE -fuzz 4% "$OUT/shadows_$i.png[1280x410+0+0]" \
        "$OUT/shadows_off_$i.png[1280x410+0+0]" null: 2>&1)
    [ "${n%%.*}" -ge 5000 ] 2>/dev/null || echo "shadows_$i: no sun shadows ($n pixels differ)" >&2
done
[ -n "${XPID:-}" ] && kill "$XPID"
rm -rf "$WORK"
ls "$OUT"
