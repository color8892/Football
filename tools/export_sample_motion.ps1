# Bring the running and a sliding tackle of Epic's Game Animation Sample into the Unreal client.
#   pwsh -File tools/export_sample_motion.ps1 [-Sample FOLDER] [-Engine FOLDER]
# The sample comes from Fab, with your own Epic account. It is only read: the few folders that are
# needed are copied to target\ue\sample first. The result, client/unreal/Content/Local/sample.bin,
# stays local. Its listing says "Allows usage with AI: No": the Fab Standard License forbids it in
# datasets for, in the development of and as training input to generative AI. So keep it away from
# tools/motionbricks and from training/. It is only played back here.
param(
    [string]$Sample = "$HOME\Documents\Unreal Projects\GameAnimationSample",
    [string]$Engine = "$HOME\Epic Games\UE_5.9"
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$editor = Join-Path $Engine 'Engine\Binaries\Win64\UnrealEditor-Cmd.exe'
$source = Join-Path $Sample 'Content\Characters\UEFN_Mannequin'
if (-not (Test-Path $editor)) { throw "No Unreal editor at $editor. Pass -Engine." }
if (-not (Test-Path $source)) { throw "No Game Animation Sample at $Sample. Pass -Sample." }
$project = Join-Path $root 'target\ue\sample'
$content = Join-Path $project 'Content\Characters\UEFN_Mannequin'
foreach ($part in 'Animations\Run', 'Animations\Walk', 'Animations\Sprint', 'Animations\Slide', 'Meshes') {
    $to = Join-Path $content $part
    New-Item -ItemType Directory -Force $to | Out-Null
    Get-ChildItem (Join-Path $source $part) -File |
        Where-Object { $part -eq 'Meshes' -or $_.Name -like 'M_Neutral_*' -or $_.Name -like 'M_Relaxed_Slide_FootOut_*' } |
        Copy-Item -Destination $to -Force
}
'{"FileVersion": 3, "EngineAssociation": "5.9"}' | Set-Content (Join-Path $project 'Sample.uproject')
$out = Join-Path $root 'client\unreal\Content\Local\sample.bin'
$made = Get-Date
$env:FOOTBALL_MOTION_OUT = $out
& $editor (Join-Path $project 'Sample.uproject') -EnablePlugins=PythonScriptPlugin `
    -run=pythonscript "-script=$PSScriptRoot\export_sample_motion.py" -unattended -nosplash -nullrhi | Out-Null
if (-not (Test-Path $out) -or (Get-Item $out).LastWriteTime -lt $made) {
    throw 'The sample could not be read. See target\ue\sample\Saved\Logs\Sample.log'
}
"Running and sliding written to $out"
