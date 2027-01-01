# Make the materials of the Unreal client again from tools/make_look.py.
#   pwsh -File tools/make_look.ps1 [-Engine FOLDER]
# The photographs are in Content/Look. Those that are missing are downloaded from where they come from:
# ambientCG.com and polyhaven.com, both CC0 1.0: free for any use, without naming the source.
param([string]$Engine = "$HOME\Epic Games\UE_5.9")
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$editor = Join-Path $Engine 'Engine\Binaries\Win64\UnrealEditor-Cmd.exe'
if (-not (Test-Path $editor)) { throw "No Unreal editor at $editor. Pass -Engine." }

$assets = Join-Path $root 'target\assets'
$haven = 'https://dl.polyhaven.org/file/ph-assets'
$concrete = "$haven/Textures/jpg/2k/concrete_floor_worn_001/concrete_floor_worn_001"
$lawn = 'https://ambientcg.com/get?file=Grass008_2K-JPG.zip'
$photos = @(
    @{ Name = 'GrassColor'; File = 'grass\Grass008_2K-JPG_Color.jpg'; From = $lawn; Hash = 'E83F37C63C1F5E3E4EE7D66CDB6B32277108C94E19CAB7754595C5C60ED750E7' }
    @{ Name = 'GrassNormal'; File = 'grass\Grass008_2K-JPG_NormalDX.jpg'; From = $lawn; Hash = 'E83F37C63C1F5E3E4EE7D66CDB6B32277108C94E19CAB7754595C5C60ED750E7' }
    @{ Name = 'ConcreteColor'; File = 'concrete\concrete_floor_worn_001_diff_2k.jpg'; From = "${concrete}_diff_2k.jpg"; Hash = 'E29B45CDCD6D02FAE3C087C456196FFA750779A9B62E7071AA3831DC322A0CC4' }
    @{ Name = 'ConcreteNormal'; File = 'concrete\concrete_floor_worn_001_nor_dx_2k.jpg'; From = "${concrete}_nor_dx_2k.jpg"; Hash = 'B2C2DFB210C08B3308EB03549F6C0CDB2D34523C2F1D384BAA4CDB688222A219' }
    @{ Name = 'ConcreteRough'; File = 'concrete\concrete_floor_worn_001_rough_2k.jpg'; From = "${concrete}_rough_2k.jpg"; Hash = 'B904992F0D75DA2C41EDF832BBB838622CCA076F48F7913065A152C3B640690E' }
    @{ Name = 'DaySky'; File = 'sky\farm_field_puresky_2k.hdr'; From = "$haven/HDRIs/hdr/2k/farm_field_puresky_2k.hdr"; Hash = '51C732607A26AEC353A418C4E2A2772257234A055BE99B3716AFF34A189C88D2' }
)
foreach ($photo in $photos) {
    $variable = "FOOTBALL_$($photo.Name.ToUpper())"
    Remove-Item "Env:$variable" -ErrorAction Ignore
    if (Test-Path (Join-Path $root "client\unreal\Content\Look\$($photo.Name).uasset")) { continue }
    $file = Join-Path $assets $photo.File
    $folder = Split-Path $file
    New-Item -ItemType Directory -Force $folder | Out-Null
    $packed = $photo.From -like '*.zip'
    $got = if ($packed) { Join-Path $folder 'Grass008_2K-JPG.zip' } else { $file }
    if (-not (Test-Path $got)) { Invoke-WebRequest $photo.From -OutFile $got }
    if ((Get-FileHash $got).Hash -ne $photo.Hash) { throw "$got is not the file that was chosen." }
    if ($packed) {
        $zip = [IO.Compression.ZipFile]::OpenRead($got)
        try { [IO.Compression.ZipFileExtensions]::ExtractToFile($zip.GetEntry((Split-Path $file -Leaf)), $file, $true) }
        finally { $zip.Dispose() }
    }
    Set-Item "Env:$variable" $file
}

& $editor (Join-Path $root 'client\unreal\FootBall.uproject') -EnablePlugins=PythonScriptPlugin `
    -run=pythonscript "-script=$PSScriptRoot\make_look.py" -unattended -nosplash -AllowCommandletRendering | Out-Null
if ($LASTEXITCODE) { throw 'The materials could not be made. See client\unreal\Saved\Logs\FootBall.log' }
'Materials made.'
