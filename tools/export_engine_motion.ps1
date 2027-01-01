# Bring the unarmed strides of Unreal's mannequin into the Unreal client.
#   pwsh -File tools/export_engine_motion.ps1 [-Engine FOLDER]
# They come with the engine, in its templates. Nothing is downloaded. The result,
# client/unreal/Content/Local/engine.bin, stays local like the other recordings.
param([string]$Engine = "$HOME\Epic Games\UE_5.9")
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$editor = Join-Path $Engine 'Engine\Binaries\Win64\UnrealEditor-Cmd.exe'
$source = Join-Path $Engine 'Templates\TemplateResources\High\Characters\Content\Mannequins'
if (-not (Test-Path $editor)) { throw "No Unreal editor at $editor. Pass -Engine." }
if (-not (Test-Path $source)) { throw "The engine was installed without its templates: no $source" }
# The assets only load under the path that they were made in.
$project = Join-Path $root 'target\ue\mannequin'
$content = Join-Path $project 'Content\Characters\Mannequins'
New-Item -ItemType Directory -Force $content | Out-Null
foreach ($part in 'Anims\Unarmed', 'Meshes', 'Rigs') {
    $to = Join-Path $content $part
    New-Item -ItemType Directory -Force $to | Out-Null
    Copy-Item (Join-Path $source "$part\*") $to -Recurse -Force
}
'{"FileVersion": 3, "EngineAssociation": "5.9"}' | Set-Content (Join-Path $project 'Mannequin.uproject')
$out = Join-Path $root 'client\unreal\Content\Local\engine.bin'
$made = Get-Date
$env:FOOTBALL_MOTION_OUT = $out
& $editor (Join-Path $project 'Mannequin.uproject') -EnablePlugins=PythonScriptPlugin `
    -run=pythonscript "-script=$PSScriptRoot\export_engine_motion.py" -unattended -nosplash -nullrhi | Out-Null
if (-not (Test-Path $out) -or (Get-Item $out).LastWriteTime -lt $made) {
    throw 'The strides could not be read. See target\ue\mannequin\Saved\Logs\Mannequin.log'
}
"Strides written to $out"
