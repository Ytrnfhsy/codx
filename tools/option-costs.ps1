# What each option of the High preset costs on this computer: every scene with High, then
# with one option lowered at a time; $Secs seconds each (after a 5 s warm-up). The reports go
# to $Out and a summary table (frame time against plain High) to $Out\summary.md.
#   powershell -ExecutionPolicy Bypass -File tools\option-costs.ps1 [-Out option-costs] [-Secs 20] [-Bin toon-warfare.exe]
# The game must be closed. Your saved settings are not changed.
param([string]$Out = "option-costs", [int]$Secs = 20, [string]$Bin = "target\release\toon-warfare.exe")
New-Item -ItemType Directory -Force -Path $Out | Out-Null
$common = @("--no-sound", "--no-update", "--no-vsync", "--profile", "$Secs", "--video", "high")
$game = @("--host", "--seed", "7", "--auto")
$variants = [ordered]@{
    "high" = ""; "msaa-4" = "msaa=4"; "no-msaa" = "msaa=0"; "fxaa" = "msaa=0 fxaa=true"; "no-shadows" = "shadows=false"; "shadows-1" = "shadow_quality=1";
    "no-outlines" = "outlines=false"; "no-bloom" = "bloom=false"; "no-grass" = "grass=0";
    "scale-0.8" = "render_scale=0.8"; "view-0.8" = "view_distance=0.8"; "no-textures" = "textures=false"
}
$scenes = [ordered]@{
    "tdm" = $game + @("--map", "depot", "--mode", "tdm", "--bots", "9", "--gun", "uar15");
    "br-town" = $game + @("--map", "island", "--mode", "br", "--bots", "31", "--team", "spec", "--spec-at", "-180,9.6,-80", "--look-at", "-60,9,-80");
    "scope8x" = $game + @("--map", "site", "--mode", "tdm", "--bots", "9", "--gun", "awm", "--ads")
}
foreach ($scene in $scenes.Keys) {
    foreach ($name in $variants.Keys) {
        Write-Host "== $scene / $name"
        $set = @()
        foreach ($kv in ($variants[$name] -split ' ' | Where-Object { $_ })) { $set += @("--set", $kv) }
        & $Bin @common @set --profile-out "$Out\$scene-$name.md" @($scenes[$scene]) | Out-Null
    }
}
# the summary: mean frame, its difference from plain High, p99, 1% low
$rows = @("| scene | variant | frame ms | vs High | p99 ms | 1% low FPS |", "|---|---|---:|---:|---:|---:|")
foreach ($scene in $scenes.Keys) {
    $base = $null
    foreach ($name in $variants.Keys) {
        $f = "$Out\$scene-$name.md"
        if (-not (Test-Path $f)) { continue }
        $t = Get-Content $f -Raw
        if ($t -match 'on average \(([0-9.]+) ms\), p99 ([0-9.]+) ms, 1% low ([0-9.]+) FPS') {
            $ms = [double]$Matches[1]; $p99 = $Matches[2]; $low = $Matches[3]
            if ($name -eq "high") { $base = $ms }
            $d = if ($base) { "{0:+0.00;-0.00}" -f ($ms - $base) } else { "" }
            $rows += "| $scene | $name | $ms | $d | $p99 | $low |"
        }
    }
}
$rows | Set-Content "$Out\summary.md"
$rows | Write-Host
