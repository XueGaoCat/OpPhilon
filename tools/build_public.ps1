param(
    [switch]$Offline,
    [switch]$NoZip
)
$ErrorActionPreference = 'Stop'
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Set-Location $Root
$buildArgs = @('build', '--release', '--features', 'public')
if ($Offline) { $buildArgs += '--offline' }
& cargo @buildArgs
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }

$out = Join-Path $Root 'dist\OpPhilon-Public'
if (Test-Path $out) { Remove-Item -LiteralPath $out -Recurse -Force }
New-Item -ItemType Directory -Force -Path $out | Out-Null
Copy-Item -LiteralPath 'target\release\opphilon.exe' -Destination (Join-Path $out 'OpPhilon.exe')
Copy-Item -LiteralPath 'docs\PUBLIC.md' -Destination (Join-Path $out 'README.md')
Copy-Item -LiteralPath 'public\OFL-NotoSansSC.txt' -Destination (Join-Path $out 'OFL-NotoSansSC.txt')

if (-not $NoZip) {
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = Join-Path $Root 'dist\OpPhilon-Public-4.1.0.zip'
    if (Test-Path $zip) { Remove-Item -LiteralPath $zip -Force }
    [System.IO.Compression.ZipFile]::CreateFromDirectory(
        $out, $zip, [System.IO.Compression.CompressionLevel]::Optimal, $false
    )
    Write-Host "Public installer package: $zip"
}
Write-Host "Public executable: $out"
Write-Host 'No assets/ folder is included. Run the executable and import the separately distributed AssetsPack.'
