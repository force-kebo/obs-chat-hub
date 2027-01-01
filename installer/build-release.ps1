# obs-chat-hub - membangun paket rilis dan installer (Windows, PowerShell)
#
# Hasil:
#   <hasil>\obs-chat-hub-<versi>\                  folder paket (exe release + skin + skrip OBS + docs + config awal)
#   <hasil>\obs-chat-hub-<versi>-portable.zip      versi portabel (tanpa installer)
#   <hasil>\obs-chat-hub-setup-<versi>.exe         installer sekali klik (jika Inno Setup 6 terpasang)
# <hasil> = folder 03-HASIL di samping folder proyek (paket bernomor), atau dist\ di dalam proyek.
#
# Prasyarat: Rust (rustup) + Visual Studio Build Tools (workload C++); Inno Setup 6 untuk installer.
# Pemakaian:  powershell -ExecutionPolicy Bypass -File installer\build-release.ps1
#             tambah  -SkipInstaller  untuk hanya membuat folder paket + zip
#             tambah  -Iscc "D:\jalur\ISCC.exe"  jika Inno Setup di lokasi lain

param(
    [switch]$SkipInstaller,
    [string]$Iscc = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$ver = (Select-String -Path "Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
Write-Host "== obs-chat-hub v$ver =="

Write-Host "-- Menjalankan test"
cargo test
if ($LASTEXITCODE -ne 0) { throw "cargo test gagal" }

Write-Host "-- Membangun binary release (dioptimalkan)"
cargo build --release
if ($LASTEXITCODE -ne 0) { throw "cargo build --release gagal" }

# Paket bernomor: hasil ke folder 03-HASIL di samping proyek. Tanpa itu (mis. repo biasa): dist\ di dalam proyek.
$dist = Join-Path $root "dist"
$hasil = Join-Path (Split-Path -Parent $root) "03-HASIL"
if (Test-Path $hasil) { $dist = $hasil }
$stage = Join-Path $dist "obs-chat-hub-$ver"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force -Path $stage | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $stage "data") | Out-Null

Write-Host "-- Menyusun paket (hanya file yang dibutuhkan, bukan folder target mentah)"
Copy-Item "target\release\obs-chat-hub.exe" $stage
Copy-Item "skin" $stage -Recurse
# Skrip Lua OBS: semua *.lua di obs-scripts\ WAJIB masuk paket di scripts\ (installer menaruhnya di {app}\scripts\,
# juga saat opsi salin-ke-OBS tidak dicentang). Tidak ada *.lua = build gagal.
$luaSrc = @(Get-ChildItem -Path "obs-scripts" -Filter "*.lua" -File)
if ($luaSrc.Count -eq 0) { throw "obs-scripts\ tidak berisi file *.lua" }
$luaDir = Join-Path $stage "scripts"
New-Item -ItemType Directory -Force -Path $luaDir | Out-Null
Copy-Item -Path $luaSrc.FullName -Destination $luaDir
Copy-Item "docs" $stage -Recurse
Copy-Item "README.md", "CHANGELOG.md", "LICENSE", "THIRD_PARTY_NOTICES.txt" $stage

# Config awal dibuat oleh aplikasi sendiri agar selalu sesuai skema. UTF-8 TANPA BOM.
$config = (& "$stage\obs-chat-hub.exe" --print-default-config) -join "`n"
if ($LASTEXITCODE -ne 0 -or $config -notmatch '"schema_version"') { throw "gagal membuat config awal" }
[System.IO.File]::WriteAllText((Join-Path $stage "data\config.json"), $config, (New-Object System.Text.UTF8Encoding($false)))

# Pemeriksaan isi paket
foreach ($must in @("obs-chat-hub.exe", "skin\index.html", "skin\chat.html", "skin\alerts.html",
                    "skin\themes\sample\theme.json", "scripts\obs-chat-hub-launcher.lua", "data\config.json",
                    "skin\now-playing.html", "skin\now-playing.css", "skin\now-playing.js", "skin\spotify.js",
                    "skin\obs-script.js", "skin\obs-script.css",
                    "skin\spotify-themes\default\theme.css", "skin\spotify-themes\glass\theme.css", "skin\spotify-themes\compact\theme.css",
                    "LICENSE", "THIRD_PARTY_NOTICES.txt")) {
    if (-not (Test-Path (Join-Path $stage $must))) { throw "paket tidak lengkap: $must" }
}
foreach ($l in $luaSrc) {
    if (-not (Test-Path (Join-Path $luaDir $l.Name))) { throw "skrip Lua tidak ikut paket: $($l.Name)" }
}
if (Test-Path (Join-Path $stage "obs-scripts")) { throw "folder obs-scripts tidak boleh ada di paket (pakai scripts\)" }
# Token Spotify (data\spotify.json) adalah data pengguna: tidak boleh ikut paket.
if (Test-Path (Join-Path $stage "data\spotify.json")) { throw "data\spotify.json tidak boleh ada di paket" }
# Pilihan sumber Now Playing (data\nowplaying.json) juga data pengguna.
if (Test-Path (Join-Path $stage "data\nowplaying.json")) { throw "data\nowplaying.json tidak boleh ada di paket" }
# v0.8.5: multistream/relay sudah dihapus; file sisanya tidak boleh ikut paket.
foreach ($gone in @("skin\multistream.js", "skin\multistream.css")) {
    if (Test-Path (Join-Path $stage $gone)) { throw "sisa multistream ikut paket: $gone" }
}
if (Test-Path (Join-Path $stage "target")) { throw "folder target tidak boleh ada di paket" }
$exeMb = [math]::Round((Get-Item (Join-Path $stage "obs-chat-hub.exe")).Length / 1MB, 1)
Write-Host "   obs-chat-hub.exe: $exeMb MB"

$zip = Join-Path $dist "obs-chat-hub-$ver-portable.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
# Pembuat zip sendiri (bukan Compress-Archive): file dibuka dengan berbagi baca, dan dicoba ulang bila sedang dikunci
# proses lain (pratinjau editor, antivirus, OneDrive). Isi zip sama: satu folder induk obs-chat-hub-<versi>\.
Add-Type -AssemblyName System.IO.Compression
function New-ReleaseZip([string]$SourceDir, [string]$ZipPath) {
    $prefix = (Split-Path -Leaf $SourceDir)
    $base = (Resolve-Path $SourceDir).Path.TrimEnd('\')
    $zfs = [System.IO.File]::Open($ZipPath, [System.IO.FileMode]::Create, [System.IO.FileAccess]::ReadWrite)
    try {
        $za = New-Object System.IO.Compression.ZipArchive($zfs, [System.IO.Compression.ZipArchiveMode]::Create)
        try {
            foreach ($f in (Get-ChildItem -LiteralPath $base -Recurse -File)) {
                $rel = $f.FullName.Substring($base.Length).TrimStart('\').Replace('\', '/')
                $in = $null
                for ($try = 1; $try -le 8; $try++) {
                    try {
                        $in = [System.IO.File]::Open($f.FullName, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite -bor [System.IO.FileShare]::Delete)
                        break
                    } catch [System.IO.IOException] {
                        if ($try -eq 8) { throw "file dikunci proses lain: $($f.FullName). Tutup pratinjau/editor atau jeda antivirus/OneDrive untuk folder dist, lalu ulangi." }
                        Start-Sleep -Milliseconds 750
                    }
                }
                try {
                    $entry = $za.CreateEntry("$prefix/$rel", [System.IO.Compression.CompressionLevel]::Optimal)
                    $es = $entry.Open()
                    try { $in.CopyTo($es) } finally { $es.Dispose() }
                } finally { $in.Dispose() }
            }
        } finally { $za.Dispose() }
    } finally { $zfs.Dispose() }
}
New-ReleaseZip $stage $zip
Write-Host "-- Portabel: $zip"

if ($SkipInstaller) { Write-Host "Selesai (installer dilewati)."; exit 0 }

if (-not $Iscc) {
    $candidates = @(
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    )
    $Iscc = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $Iscc) {
        $cmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
        if ($cmd) { $Iscc = $cmd.Source }
    }
}
if (-not $Iscc -or -not (Test-Path $Iscc)) {
    Write-Warning "Inno Setup 6 tidak ditemukan. Pasang dari jrsoftware.org/isinfo.php lalu jalankan ulang, atau pakai -Iscc."
    exit 0
}

Write-Host "-- Membuat installer dengan $Iscc"
# Versi selalu dari Cargo.toml (/DAppVersion), supaya nama installer dan metadatanya sama dengan folder + zip.
$setup = Join-Path $dist "obs-chat-hub-setup-$ver.exe"
if (Test-Path $setup) { Remove-Item -Force $setup }
& $Iscc "/DAppVersion=$ver" "/DStageDir=$stage" "/DOutDir=$dist" (Join-Path $root "installer\obs-chat-hub.iss")
if ($LASTEXITCODE -ne 0) { throw "ISCC gagal" }
if (-not (Test-Path $setup)) { throw "installer tidak ditemukan: $setup (nama keluaran tidak sama dengan versi $ver)" }

# Verifikasi singkat: versi di exe aplikasi, dan metadata (versi + penerbit) di installer.
$appVer = (& (Join-Path $stage "obs-chat-hub.exe") --version) -join " "
if ($appVer -notmatch [regex]::Escape($ver)) { throw "versi exe aplikasi tidak cocok: '$appVer' (harus $ver)" }
$vi = (Get-Item $setup).VersionInfo
$fv = "$($vi.FileVersion)".Trim()
$pv = "$($vi.ProductVersion)".Trim()
$co = "$($vi.CompanyName)".Trim()
Write-Host "   exe aplikasi : $appVer"
Write-Host "   installer    : FileVersion='$fv' ProductVersion='$pv' CompanyName='$co' ProductName='$($vi.ProductName)'"
# Inno menulis versi 4 bagian (0.7.0 -> 0.7.0.0). Bandingkan angkanya, bukan teks mentah.
$want = [version]"$ver.0"
$gotF = $null; $gotP = $null
[void][version]::TryParse($fv, [ref]$gotF)
[void][version]::TryParse($pv, [ref]$gotP)
$problems = @()
if ($gotF -ne $want) { $problems += "FileVersion='$fv' (harus $want)" }
if ($gotP -ne $want) { $problems += "ProductVersion='$pv' (harus $want)" }
if ($co -ne "Nutssyolo") { $problems += "CompanyName='$co' (harus Nutssyolo)" }
if ($problems.Count -gt 0) { throw "metadata installer tidak sesuai: $($problems -join '; ')" }
Write-Host "Selesai: $setup"
