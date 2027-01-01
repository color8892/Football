# Dress Kellan of Epic's Game Animation Sample for football and bring him into the Unreal client.
#   pwsh -File tools/import_kellan.ps1 [-Sample FOLDER] [-Engine FOLDER] [-Blender PROGRAM]
# The sample comes from Fab, with your own Epic account. It is only read: the MetaHumans are copied
# to target\ue\kellan first. The result, client/unreal/Content/Local/Kellan, is made of Epic's
# models and stays local. Its listing says "Allows usage with AI: No", so nothing of it may become
# training input. Without it the client shows the model of tools/import_player.ps1.
param(
    [string]$Sample = "$HOME\Documents\Unreal Projects\GameAnimationSample",
    [string]$Engine = "$HOME\Epic Games\UE_5.9",
    [string]$Blender = ''
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$editor = Join-Path $Engine 'Engine\Binaries\Win64\UnrealEditor-Cmd.exe'
$source = Join-Path $Sample 'Content\MetaHumans'
if (-not (Test-Path $editor)) { throw "No Unreal editor at $editor. Pass -Engine." }
if (-not (Test-Path $source)) { throw "No MetaHumans in $Sample. Pass -Sample." }
if (-not $Blender) {
    $Blender = Get-ChildItem "$env:ProgramFiles\Blender Foundation\Blender *\blender.exe" -ErrorAction Ignore |
        Sort-Object { [version]($_.Directory.Name -replace '^Blender ') } | Select-Object -Last 1 -ExpandProperty FullName
}
if (-not $Blender -or -not (Test-Path $Blender)) { throw 'No Blender found. Pass -Blender.' }

$project = Join-Path $root 'target\ue\kellan'
$work = Join-Path $project 'out'
New-Item -ItemType Directory -Force $work, (Join-Path $project 'Content') | Out-Null
if (-not (Test-Path (Join-Path $project 'Content\MetaHumans'))) {
    Copy-Item $source (Join-Path $project 'Content') -Recurse
}
'{"FileVersion": 3, "EngineAssociation": "5.9"}' | Set-Content (Join-Path $project 'Kellan.uproject')

function Invoke-Editor([string]$Project, [string]$Step, [string[]]$More) {
    $env:FOOTBALL_KELLAN = $work
    $env:FOOTBALL_KELLAN_STEP = $Step
    & $editor $Project -EnablePlugins=PythonScriptPlugin -run=pythonscript "-script=$PSScriptRoot\import_kellan.py" `
        -unattended -nosplash @More | Out-Null
    $code = $LASTEXITCODE
    Remove-Item Env:FOOTBALL_KELLAN, Env:FOOTBALL_KELLAN_STEP
    if ($code) { throw "Step '$Step' failed. See Saved\Logs next to $Project" }
}

# Nothing is drawn here, and the materials of the sample would take many minutes to compile.
Invoke-Editor (Join-Path $project 'Kellan.uproject') 'export' @('-nullrhi', '-noshadercompile')
$model = Join-Path $work 'Kellan.fbx'
$begun = Get-Date
& $Blender -b --factory-startup -P "$PSScriptRoot\build_kellan.py" -- $work | Select-String '^KELLAN', '^Traceback', 'Error: ' | Out-Host
if (-not (Test-Path $model) -or (Get-Item $model).LastWriteTime -lt $begun) { throw 'Blender could not dress him.' }
Invoke-Editor (Join-Path $root 'client\unreal\FootBall.uproject') 'import' @('-AllowCommandletRendering')
'Kellan imported.'
