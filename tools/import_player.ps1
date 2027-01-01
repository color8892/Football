# Bring the local character model and the recorded strides into the Unreal client.
# Neither is part of the repository. Without them the client still plays, with
# simple figures. Needs Ch38_nonPBR.fbx in the repository folder, and for the
# strides client/godot/motion.bin from "make motion" and Godot.
#   pwsh -File tools/import_player.ps1 [-Engine FOLDER] [-Godot PROGRAM]
param(
    [string]$Engine = "$HOME\Epic Games\UE_5.9",
    [string]$Godot = ''
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$editor = Join-Path $Engine 'Engine\Binaries\Win64\UnrealEditor-Cmd.exe'
if (-not (Test-Path $editor)) { throw "No Unreal editor at $editor. Pass -Engine." }

$model = Join-Path $root 'Ch38_nonPBR.fbx'
if (Test-Path $model) {
    # The importer unpacks the pictures next to the file, so give it a copy.
    $folder = Join-Path $root 'target\ue\model'
    New-Item -ItemType Directory -Force $folder | Out-Null
    Copy-Item $model (Join-Path $folder 'Player.fbx')
    $env:FOOTBALL_MODEL = Join-Path $folder 'Player.fbx'
    & $editor (Join-Path $root 'client\unreal\FootBall.uproject') -EnablePlugins=PythonScriptPlugin `
        -run=pythonscript "-script=$PSScriptRoot\import_player.py" -unattended -nosplash -AllowCommandletRendering | Out-Null
    $code = $LASTEXITCODE
    Remove-Item Env:FOOTBALL_MODEL
    if ($code) { throw "The import failed. See client\unreal\Saved\Logs\FootBall.log" }
    'Character model imported.'
}
else { "No model at $model. Players stay simple figures." }

if (Test-Path (Join-Path $root 'client\godot\motion.bin')) {
    if (-not $Godot) {
        $Godot = (Get-Command godot -ErrorAction SilentlyContinue).Source
    }
    if (-not $Godot) {
        $Godot = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages\GodotEngine*\Godot*console.exe" -ErrorAction SilentlyContinue |
            Select-Object -First 1 -ExpandProperty FullName
    }
    if (-not $Godot) { throw 'Godot not found. Pass -Godot.' }
    $local = Join-Path $root 'client\unreal\Content\Local'
    New-Item -ItemType Directory -Force $local | Out-Null
    & $Godot --headless --path (Join-Path $root 'client\godot') --script "$PSScriptRoot\export_motion.gd" -- (Join-Path $local 'motion.bin') | Out-Null
    if ($LASTEXITCODE) { throw 'The strides could not be exported.' }
    'Recorded strides exported.'
}
else { 'No client\godot\motion.bin. Players run without recorded strides.' }
