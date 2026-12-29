# Measures the client on this computer: every scene with the Low and the High preset,
# $Secs seconds each (after a 5 s warm-up), one Markdown report per run in $Out.
#   powershell -ExecutionPolicy Bypass -File tools\profile-client.ps1 [-Out profile] [-Secs 30] [-Bin toon-warfare.exe] [-Only 'canyon|br-field']
# The game must be closed. Your saved settings are not changed (--video is for one run).
param([string]$Out = "profile", [int]$Secs = 30, [string]$Bin = "target\release\toon-warfare.exe", [string]$Only = "")
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$common = @("--no-sound", "--no-update", "--no-vsync", "--profile", "$Secs")
$game = @("--host", "--seed", "7", "--auto")
function Scene($name, $more) {
    if ($Only -and -not ($name -match $Only)) { return }
    foreach ($v in @("low", "medium", "high")) {
        Write-Host "== $name ($v)"
        & $Bin @common --video $v --profile-out "$Out\$name-$v.md" @more | Out-Null
    }
}
Scene "menu" @()
Scene "tdm" ($game + @("--map", "depot", "--mode", "tdm", "--bots", "9", "--gun", "uar15"))
Scene "br-town" ($game + @("--map", "island", "--mode", "br", "--bots", "31", "--team", "spec", "--spec-at", "-180,9.6,-80", "--look-at", "-60,9,-80"))
Scene "br-field" ($game + @("--map", "island", "--mode", "br", "--bots", "31", "--team", "spec", "--spec-at", "60,11.2,-700", "--look-at", "-120,9,-80"))
Scene "br-drop" ($game + @("--map", "island", "--mode", "br", "--bots", "31", "--br-jump"))
Scene "scope8x" ($game + @("--map", "site", "--mode", "tdm", "--bots", "9", "--gun", "awm", "--ads"))
Scene "canyon-plateau" ($game + @("--map", "canyon", "--mode", "br", "--bots", "31", "--team", "spec", "--spec-at", "386,100.8,-498", "--look-at", "100,34,-200"))
Scene "canyon-valley" ($game + @("--map", "canyon", "--mode", "br", "--bots", "31", "--team", "spec", "--spec-at", "130,33.8,60", "--look-at", "-200,34,-300"))
Scene "canyon-floor" ($game + @("--map", "canyon", "--mode", "br", "--bots", "31", "--team", "spec", "--spec-at", "-300,20.8,125", "--look-at", "-100,19,165"))
# (step 2a) down Copper Gulch's main street, over the station's wagons and depot
Scene "canyon-town" ($game + @("--map", "canyon", "--mode", "br", "--bots", "31", "--team", "spec", "--spec-at", "-200,47,-640", "--look-at", "-60,47,-640"))
Scene "canyon-station" ($game + @("--map", "canyon", "--mode", "br", "--bots", "31", "--team", "spec", "--spec-at", "250,58,-130", "--look-at", "280,35,-200"))
Write-Host "Reports: $Out\"
