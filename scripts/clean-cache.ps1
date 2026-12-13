# Membersihkan cache compile Rust untuk project ini.
#
# Pakai:
#   powershell -ExecutionPolicy Bypass -File scripts\clean-cache.ps1
#   powershell -ExecutionPolicy Bypass -File scripts\clean-cache.ps1 -All
#
# Tanpa -All : hanya hapus folder target/ (hasil compile project ini).
# Dengan -All: ikut hapus cache download crate + checkout git milik Cargo.
#              Build berikutnya akan download ulang (butuh internet).

[CmdletBinding()]
param(
    [switch]$All
)

$ErrorActionPreference = 'Stop'

$projectRoot = Split-Path -Parent $PSScriptRoot
$targetDir   = Join-Path $projectRoot 'target'
$cargoHome   = Join-Path $env:USERPROFILE '.cargo'

function Get-PathSize {
    param([string]$Path)

    if (-not (Test-Path -LiteralPath $Path)) { return 0 }

    $sum = Get-ChildItem -LiteralPath $Path -Recurse -Force -ErrorAction SilentlyContinue |
        Measure-Object -Property Length -Sum
    if ($null -eq $sum.Sum) { return 0 }
    return [double]$sum.Sum
}

function Format-Size {
    param([double]$Bytes)

    if ($Bytes -le 0) { return '0 MB' }
    if ($Bytes -ge 1GB) { return ('{0:N2} GB' -f ($Bytes / 1GB)) }
    return ('{0:N1} MB' -f ($Bytes / 1MB))
}

$paths = @($targetDir)
if ($All) {
    $paths += @(
        (Join-Path $cargoHome 'registry\cache'),
        (Join-Path $cargoHome 'registry\src'),
        (Join-Path $cargoHome 'registry\index'),
        (Join-Path $cargoHome 'git')
    )
}

$totalBefore = 0
foreach ($path in $paths) { $totalBefore += Get-PathSize $path }

Write-Host "Sebelum : $(Format-Size $totalBefore)" -ForegroundColor Yellow
foreach ($path in $paths) {
    Write-Host ("  {0,-54} {1,10}" -f $path, (Format-Size (Get-PathSize $path)))
}

foreach ($path in $paths) {
    if (-not (Test-Path -LiteralPath $path)) { continue }

    Write-Host "Menghapus $path ..." -ForegroundColor DarkGray
    try {
        Remove-Item -LiteralPath $path -Recurse -Force
    }
    catch {
        Write-Warning "Gagal menghapus $path : $($_.Exception.Message)"
    }
}

$totalAfter = 0
foreach ($path in $paths) { $totalAfter += Get-PathSize $path }

Write-Host "Sesudah : $(Format-Size $totalAfter)" -ForegroundColor Yellow
Write-Host "Dibebaskan: $(Format-Size ($totalBefore - $totalAfter))" -ForegroundColor Green

if (-not $All) {
    Write-Host ""
    Write-Host "Cache download crate masih disimpan. Untuk bersih total:" -ForegroundColor DarkGray
    Write-Host "  powershell -ExecutionPolicy Bypass -File scripts\clean-cache.ps1 -All" -ForegroundColor DarkGray
}
