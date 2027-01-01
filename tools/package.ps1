# Make a Windows build of the UE client that runs without Unreal and Rust.
#   pwsh tools/package.ps1 [-Shipping] [-Engine DIR]
# Result: target/package/Windows/FootBall.exe
# For this computer only: the players and motions come from Epic and Mixamo.
# Check their licences before giving the folder to anybody.
param(
    [switch]$Shipping,
    [string]$Engine = "$HOME\Epic Games\UE_5.9"
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$project = "$root\client\unreal\FootBall.uproject"
$local = "$root\client\unreal\Content\Local"
$out = "$root\target\package"
$config = $Shipping ? 'Shipping' : 'Development'

if (-not (Test-Path "$local\motion.bin")) { throw "$local\motion.bin is missing, see tools\export_motion.gd" }
if (-not (Test-Path "$local\Mannequin\Mannequin.uasset")) { throw "The players are missing, see tools\import_mannequin.ps1" }

Push-Location $root
try { cargo build --release --locked -p football-cli } finally { Pop-Location }
if ($LASTEXITCODE) { throw 'cargo build failed' }

& "$Engine\Engine\Build\BatchFiles\RunUAT.bat" BuildCookRun "-project=$project" -platform=Win64 "-clientconfig=$config" `
    -build -cook -stage -pak -iostore -compressed -prereqs -nodebuginfo -noP4 -utf8output -unattended "-stagingdirectory=$out"
if ($LASTEXITCODE) { throw 'packaging failed' }

# Read as plain files, so the cooker does not know them.
$game = "$out\Windows\FootBall"
New-Item -ItemType Directory -Force "$game\Content\Local", "$game\Simulator" | Out-Null
Copy-Item "$local\*.bin" "$game\Content\Local"
Copy-Item "$root\target\release\football-cli.exe" "$game\Simulator"
# The simulator needs the C runtime, which a fresh Windows does not have.
Copy-Item "$Engine\Engine\Binaries\ThirdParty\AppLocalDependencies\Win64\x64\Microsoft.VC.CRT\vcruntime140*.dll" "$game\Simulator"
# Without these two the switches of the front page stay off.
foreach ($model in 'target\a202\pair.bin', 'target\a205\carry.bin') {
    if (Test-Path "$root\$model") { Copy-Item "$root\$model" "$game\Simulator" } else { Write-Warning "$model is missing" }
}
$size = (Get-ChildItem "$out\Windows" -Recurse -File | Measure-Object Length -Sum).Sum / 1MB
'{0}: {1:n0} MB in {2}' -f $config, $size, "$out\Windows"
