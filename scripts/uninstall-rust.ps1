# Mencopot semua instalasi Rust yang dipakai project ini.
#
# Pakai:
#   powershell -ExecutionPolicy Bypass -File scripts\uninstall-rust.ps1
#   powershell -ExecutionPolicy Bypass -File scripts\uninstall-rust.ps1 -Force
#   powershell -ExecutionPolicy Bypass -File scripts\uninstall-rust.ps1 -IncludeBuildTools
#
# Yang dihapus:
#   - toolchain Rust via `rustup self uninstall`
#   - sisa folder %USERPROFILE%\.rustup dan %USERPROFILE%\.cargo
#   - entri PATH user yang menunjuk ke .cargo\bin / .rustup
#
# -IncludeBuildTools (butuh admin / UAC) juga mencopot
#   Visual Studio Build Tools 2022 (MSVC + Windows SDK).
#   Windows SDK dibiarkan; hapus manual lewat Settings > Apps kalau mau.

[CmdletBinding()]
param(
    [switch]$Force,
    [switch]$IncludeBuildTools
)

$ErrorActionPreference = 'Stop'

function Remove-DirSafe {
    param([string]$Path)

    if (-not (Test-Path -LiteralPath $Path)) {
        Write-Host "  (tidak ada) $Path" -ForegroundColor DarkGray
        return
    }

    Write-Host "  menghapus $Path" -ForegroundColor DarkGray
    try {
        Remove-Item -LiteralPath $Path -Recurse -Force
    }
    catch {
        Write-Warning "  gagal: $($_.Exception.Message)"
    }
}

if (-not $Force) {
    Write-Host "Ini akan mencopot Rust dari mesin ini." -ForegroundColor Yellow
    if ($IncludeBuildTools) {
        Write-Host "Termasuk Visual Studio Build Tools 2022 (butuh admin)." -ForegroundColor Yellow
    }
    $answer = Read-Host "Lanjut? ketik 'ya'"
    if ($answer -ne 'ya') {
        Write-Host "Dibatalkan." -ForegroundColor Red
        exit 1
    }
}

Write-Host "`n[1/4] rustup self uninstall" -ForegroundColor Cyan
$rustup = Join-Path $env:USERPROFILE '.cargo\bin\rustup.exe'
if (Test-Path -LiteralPath $rustup) {
    & $rustup self uninstall -y
}
else {
    Write-Host "  rustup.exe tidak ditemukan, lanjut ke penghapusan manual" -ForegroundColor DarkGray
}

Write-Host "`n[2/4] hapus folder sisa" -ForegroundColor Cyan
Remove-DirSafe (Join-Path $env:USERPROFILE '.rustup')
Remove-DirSafe (Join-Path $env:USERPROFILE '.cargo')

Write-Host "`n[3/4] bersihkan PATH user" -ForegroundColor Cyan
$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
if ([string]::IsNullOrEmpty($userPath)) {
    Write-Host "  PATH user kosong" -ForegroundColor DarkGray
}
else {
    $entries = $userPath -split ';'
    $kept = $entries | Where-Object {
        $e = $_.Trim()
        $e -ne '' -and
        $e -notlike '*\.cargo\bin*' -and
        $e -notlike '*\.rustup*'
    }

    if ($kept.Count -eq $entries.Count) {
        Write-Host "  tidak ada entri Rust di PATH" -ForegroundColor DarkGray
    }
    else {
        [Environment]::SetEnvironmentVariable('Path', ($kept -join ';'), 'User')
        Write-Host "  entri Rust dihapus dari PATH user" -ForegroundColor Green
    }
}

Write-Host "`n[4/4] Visual Studio Build Tools" -ForegroundColor Cyan
if (-not $IncludeBuildTools) {
    Write-Host "  dilewati (pakai -IncludeBuildTools kalau mau ikut dicopot)" -ForegroundColor DarkGray
}
else {
    $setup = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\setup.exe'
    $installPath = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\2022\BuildTools'

    if (-not (Test-Path -LiteralPath $installPath)) {
        Write-Host "  Build Tools tidak terpasang" -ForegroundColor DarkGray
    }
    elseif (-not (Test-Path -LiteralPath $setup)) {
        Write-Warning "  installer Visual Studio tidak ditemukan: $setup"
    }
    else {
        Write-Host "  mencopot Build Tools (UAC akan muncul) ..." -ForegroundColor Yellow
        Start-Process -FilePath $setup `
            -ArgumentList "uninstall --installPath `"$installPath`" --quiet --norestart" `
            -Verb RunAs -Wait
        Write-Host "  selesai" -ForegroundColor Green
    }

    Write-Host "  catatan: Windows SDK di 'C:\Program Files (x86)\Windows Kits'" -ForegroundColor DarkGray
    Write-Host "  masih terpasang. Hapus lewat Settings > Apps kalau perlu." -ForegroundColor DarkGray
}

Write-Host "`nSelesai. Tutup terminal lalu buka lagi supaya PATH ter-refresh." -ForegroundColor Green
