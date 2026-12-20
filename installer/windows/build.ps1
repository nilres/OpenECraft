# Builds the Windows setup: the release binaries with a static C runtime (no Visual C++
# redistributable needed on the target machine), the Inno Setup package
# target\installer\OpenECraft-<version>-setup.exe and the same programs as
# target\installer\OpenECraft-<version>-windows-x64-portable.zip.
#
#   powershell -ExecutionPolicy Bypass -File installer\windows\build.ps1
#
# Needs Inno Setup 6 (winget install JRSoftware.InnoSetup) and cargo-about for the
# third-party licenses (cargo install cargo-about@0.9.3 --locked --features cli).
#
# WINDOWS_SIGN_CERT=<.pfx file> and WINDOWS_SIGN_PASSWORD sign the programs and the setup
# with signtool (Windows SDK); otherwise they stay unsigned.
#
# OPENECRAFT_BIN_DIR=<dir> packages the programs built before (and signs them there)
# instead of running cargo; -Programs only builds them
# (target\x86_64-pc-windows-msvc\release), as CI does once for the setup and the MCP
# bundle.

param([switch]$Programs)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$target = 'x86_64-pc-windows-msvc'
$work = "$root\target\installer\windows"

$manifest = Get-Content "$root\Cargo.toml" -Raw
if ($manifest -notmatch '(?ms)^\[workspace\.package\][^\[]*?^version\s*=\s*"([^"]+)"') {
    throw 'no version in [workspace.package] of Cargo.toml'
}
$version = $Matches[1]
# The build ID keys the open cache of project folders: the one given, otherwise that of the
# working tree as installer/build-id.sh works it out (the commit; changed tracked files and
# untracked files git does not ignore add a hash of the changes, the names of the untracked
# files and their hashes, so that a build of other code never takes the ID of a commit).
if (-not $env:OPENECRAFT_BUILD_ID) {
    try {
        $commit = git -C $root rev-parse HEAD 2>$null
        if ($LASTEXITCODE -eq 0 -and $commit) {
            $untracked = @(git -C $root ls-files --others --exclude-standard)
            git -C $root diff --quiet HEAD --
            if ($LASTEXITCODE -ne 0 -or $untracked.Count -gt 0) {
                $changes = New-TemporaryFile
                git -C $root diff --binary HEAD "--output=$($changes.FullName)" --
                if ($untracked.Count -gt 0) {
                    $hashes = @(git -C $root hash-object -- @untracked)
                    $lines = ($untracked + $hashes | ForEach-Object { "$_`n" }) -join ''
                    [System.IO.File]::AppendAllText($changes.FullName, $lines, (New-Object System.Text.UTF8Encoding $false))
                }
                $commit = "$commit-dirty-$(git -C $root hash-object --no-filters $changes.FullName)"
                Remove-Item $changes
            }
            $env:OPENECRAFT_BUILD_ID = $commit
        }
    } catch { $env:OPENECRAFT_BUILD_ID = '' }
}

if ($env:OPENECRAFT_BIN_DIR -and -not $Programs) {
    $bin = (Resolve-Path $env:OPENECRAFT_BIN_DIR).Path
} else {
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
    cargo build --release --locked --target $target --manifest-path "$root\Cargo.toml" `
        -p openecraft -p openecraft-parts-manager -p openecraft-cli -p openecraft-parts-server -p openecraft-project-server
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    if ($Programs) { exit 0 }
    $bin = "$root\target\$target\release"
}

if (-not (Get-Command cargo-about -ErrorAction SilentlyContinue)) {
    throw 'cargo-about not found: cargo install cargo-about@0.9.3 --locked --features cli'
}

$iscc = @(
    (Get-Command iscc.exe -ErrorAction SilentlyContinue).Source,
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 not found: winget install JRSoftware.InnoSetup' }

New-Item -ItemType Directory -Force $work | Out-Null
cargo about generate --fail --manifest-path "$root\Cargo.toml" -c "$root\installer\about.toml" `
    -o "$work\THIRD-PARTY-LICENSES.html" "$root\installer\about.hbs"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$sign = @()
if ($env:WINDOWS_SIGN_CERT) {
    $signtool = @(
        (Get-Command signtool.exe -ErrorAction SilentlyContinue).Source,
        (Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue |
            Sort-Object FullName -Descending | Select-Object -First 1).FullName
    ) | Where-Object { $_ } | Select-Object -First 1
    if (-not $signtool) { throw 'signtool not found (Windows SDK)' }
    $signArgs = 'sign', '/fd', 'sha256', '/tr', 'http://timestamp.digicert.com', '/td', 'sha256',
        '/f', $env:WINDOWS_SIGN_CERT, '/p', $env:WINDOWS_SIGN_PASSWORD
    foreach ($exe in 'openecraft', 'openecraft-parts-manager', 'openecraft-cli', 'openecraft-parts-server', 'openecraft-project-server') {
        & $signtool @signArgs "$bin\$exe.exe"
        if ($LASTEXITCODE -ne 0) { throw "signing $exe.exe failed" }
    }
    # Inno Setup signs the setup and the uninstaller ($q is a quote, $f the file).
    $sign = '/DSignTool', ('/Ssigntool=$q' + $signtool + '$q ' + (($signArgs | ForEach-Object { if ($_ -match '\s') { '$q' + $_ + '$q' } else { $_ } }) -join ' ') + ' $f')
}

& $iscc "/DAppVersion=$version" "/DBinDir=$bin" "/DOutputDir=$root\target\installer" `
    "/DNotices=$work\THIRD-PARTY-LICENSES.html" @sign "$PSScriptRoot\openecraft.iss"
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# The same programs without a setup, named as launchers of other projects look for them
# (<name>-<version>-windows-x64-portable.zip): one folder with the programs and the
# licenses of the setup.
$name = "OpenECraft-$version-windows-x64"
$portable = "$work\portable"
if (Test-Path $portable) { Remove-Item -Recurse -Force $portable }
New-Item -ItemType Directory -Force "$portable\$name\licenses" | Out-Null
foreach ($exe in 'openecraft', 'openecraft-parts-manager', 'openecraft-cli', 'openecraft-parts-server', 'openecraft-project-server') {
    Copy-Item "$bin\$exe.exe" "$portable\$name\"
}
Copy-Item "$root\LICENSE-MIT", "$root\LICENSE-APACHE", "$work\THIRD-PARTY-LICENSES.html" "$portable\$name\licenses\"
Copy-Item "$root\crates\openecraft-fonts\fonts\OFL.txt" "$portable\$name\licenses\OFL-NotoSans.txt"
$zip = "$root\target\installer\$name-portable.zip"
if (Test-Path $zip) { Remove-Item $zip }
# The entries are named here with forward slashes, as the zip format and the unzip tools of
# every platform expect them: in Windows PowerShell 5.1 both Compress-Archive and
# ZipFile.CreateFromDirectory write backslashes, which ArtCraft Launcher refuses.
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$archive = [System.IO.Compression.ZipFile]::Open($zip, [System.IO.Compression.ZipArchiveMode]::Create)
try {
    Get-ChildItem -Recurse -File $portable | Sort-Object FullName | ForEach-Object {
        $entry = $_.FullName.Substring($portable.Length + 1).Replace('\', '/')
        [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $_.FullName, $entry,
            [System.IO.Compression.CompressionLevel]::Optimal)
    }
} finally { $archive.Dispose() }
$archive = [System.IO.Compression.ZipFile]::OpenRead($zip)
try {
    $backslashes = @($archive.Entries | Where-Object { $_.FullName.Contains('\') })
} finally { $archive.Dispose() }
if ($backslashes.Count -gt 0) { throw "$zip names an entry with backslashes: $($backslashes[0].FullName)" }
Get-Item $zip
