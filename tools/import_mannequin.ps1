# Bring the faceless mannequin of Epic's Game Animation Sample into the Unreal client.
#   pwsh -File tools/import_mannequin.ps1 [-Sample FOLDER] [-Engine FOLDER] [-Blender PROGRAM]
# The sample comes from Fab, with your own Epic account. It is only read: the model is copied to
# target\ue\mannequin first. The result, client/unreal/Content/Local/Mannequin, is made of Epic's
# model and stays local. The listing says "Allows usage with AI: No", so nothing of it may become
# training input. Without it the client shows Kellan, see tools/import_kellan.ps1.
param(
    [string]$Sample = "$HOME\Documents\Unreal Projects\GameAnimationSample",
    [string]$Engine = "$HOME\Epic Games\UE_5.9",
    [string]$Blender = ''
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$editor = Join-Path $Engine 'Engine\Binaries\Win64\UnrealEditor-Cmd.exe'
$source = Join-Path $Sample 'Content\Characters\UEFN_Mannequin'
if (-not (Test-Path $editor)) { throw "No Unreal editor at $editor. Pass -Engine." }
if (-not (Test-Path $source)) { throw "No UEFN_Mannequin in $Sample. Pass -Sample." }
if (-not $Blender) {
    $Blender = Get-ChildItem "$env:ProgramFiles\Blender Foundation\Blender *\blender.exe" -ErrorAction Ignore |
        Sort-Object { [version]($_.Directory.Name -replace '^Blender ') } | Select-Object -Last 1 -ExpandProperty FullName
}
if (-not $Blender -or -not (Test-Path $Blender)) { throw 'No Blender found. Pass -Blender.' }

$project = Join-Path $root 'target\ue\mannequin'
$work = Join-Path $project 'out'
$content = Join-Path $project 'Content\Characters\UEFN_Mannequin'
New-Item -ItemType Directory -Force $work, $content | Out-Null
foreach ($part in 'Meshes', 'Textures', 'Materials') {
    Copy-Item (Join-Path $source $part) $content -Recurse -Force
}
'{"FileVersion": 3, "EngineAssociation": "5.9"}' | Set-Content (Join-Path $project 'Mannequin.uproject')

function Invoke-Editor([string]$Project, [string]$Step, [string[]]$More) {
    $env:FOOTBALL_KELLAN = $work
    $env:FOOTBALL_KELLAN_STEP = $Step
    & $editor $Project -EnablePlugins=PythonScriptPlugin -run=pythonscript "-script=$PSScriptRoot\import_mannequin.py" `
        -unattended -nosplash @More | Out-Null
    $code = $LASTEXITCODE
    Remove-Item Env:FOOTBALL_KELLAN, Env:FOOTBALL_KELLAN_STEP
    if ($code) { throw "Step '$Step' failed. See Saved\Logs next to $Project" }
}

# Nothing is drawn here, and the materials of the sample would take many minutes to compile.
Invoke-Editor (Join-Path $project 'Mannequin.uproject') 'export' @('-nullrhi', '-noshadercompile')
$model = Join-Path $work 'Mannequin.fbx'
$begun = Get-Date
& $Blender -b --factory-startup -P "$PSScriptRoot\build_mannequin.py" -- $work | Select-String '^Mannequin', '^Traceback', 'Error: ' | Out-Host
if (-not (Test-Path $model) -or (Get-Item $model).LastWriteTime -lt $begun) { throw 'Blender could not prepare him.' }
Invoke-Editor (Join-Path $root 'client\unreal\FootBall.uproject') 'import' @('-AllowCommandletRendering')
'Mannequin imported.'
