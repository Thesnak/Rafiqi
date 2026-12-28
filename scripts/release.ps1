# Makes a release: raises the version, tests, builds the one file people
# download and signs it for the updater.
#
#   powershell -ExecutionPolicy Bypass -File scripts\release.ps1 -Version 1.0.1 -Notes "What is new"
#   ... the same with -Publish: commits, tags, pushes and puts it on GitHub
#
# Needs the private key made by make-keys.ps1, and for -Publish the GitHub
# CLI (gh), signed in. Installed copies find the release within an hour.
# Since 1.4.0 always with -Arm64: ARM copies look for update-arm64.json in the
# newest release, and find no update in one without it.
param(
    [Parameter(Mandatory = $true)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version,
    [string]$Notes = '',
    [string]$Keys,
    [string]$Gh = 'gh',
    # ARM64's files too (needs Visual Studio's ARM64 build tools)
    [switch]$Arm64,
    [switch]$Publish
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
if (-not $Keys) { $Keys = Join-Path (Split-Path $root) 'Rafiqi-Keys' }
# The owner's Rust; elsewhere the usual one is used.
if (Test-Path 'E:\Rust\cargo\bin') {
    $env:RUSTUP_HOME = 'E:\Rust\rustup'; $env:CARGO_HOME = 'E:\Rust\cargo'
    $env:Path = "E:\Rust\cargo\bin;$env:Path"
    $env:TEMP = Join-Path $root '.tmp'; $env:TMP = $env:TEMP
}
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
function Step([string]$what, [scriptblock]$do) {
    Write-Host "== $what"
    & $do
    if ($LASTEXITCODE -ne 0) { throw "$what failed" }
}
# The builds only: Rust writes the full paths of the libraries' files into the
# program, and with them the name of the Windows account. This variable takes the
# place of .cargo\config.toml's flags, so crt-static is here too.
function Build([string]$what, [scriptblock]$do) {
    $before = $env:CARGO_ENCODED_RUSTFLAGS
    $env:CARGO_ENCODED_RUSTFLAGS = @('-C', 'target-feature=+crt-static', "--remap-path-prefix=$cargoHome=cargo", "--remap-path-prefix=$root=rafiqi") -join [char]0x1f
    try { Step $what $do } finally { $env:CARGO_ENCODED_RUSTFLAGS = $before }
}
# A test feed must never end up in a release.
Remove-Item Env:RAFIQI_FEED -ErrorAction SilentlyContinue
Push-Location $root
try {
    if ($Publish) {
        if (git status --porcelain) { throw 'There are changes that are not committed' }
        if (git tag --list "v$Version") { throw "v$Version is there already" }
        Step 'GitHub' { & $Gh auth status }
    }
    # Only the package's own version, the first in the file.
    $toml = [IO.File]::ReadAllText("$root\Cargo.toml")
    $new = ([regex]'(?m)^version = "[^"]*"').Replace($toml, "version = `"$Version`"", 1)
    if ($new -ne $toml) { [IO.File]::WriteAllText("$root\Cargo.toml", $new) }
    Step 'Tests' { cargo test --quiet }
    Build 'Build' { cargo build --release }
    # x64's files have the names they always had: installed copies fetch those.
    $kinds = @(@{ Name = 'x64'; End = ''; Exe = 'target\release\rafiqi.exe' })
    if ($Arm64) {
        Build 'Build for ARM64' { cargo build --release --target aarch64-pc-windows-msvc }
        $kinds += @{ Name = 'arm64'; End = '-arm64'; Exe = 'target\aarch64-pc-windows-msvc\release\rafiqi.exe' }
    }

    $dist = Join-Path $root 'dist'
    New-Item -ItemType Directory -Force $dist | Out-Null
    $files = foreach ($kind in $kinds) {
        $setup = Join-Path $dist "Rafiqi-Setup$($kind.End).exe"
        $offer = Join-Path $dist "update$($kind.End).json"
        Copy-Item $kind.Exe $setup -Force
        # A nameless program is what scanners guess to be a trojan.
        $says = (Get-Item $setup).VersionInfo
        if ($says.FileVersion -ne $Version -or -not $says.CompanyName -or -not $says.ProductName) { throw 'The program does not say its name, maker and version' }
        & (Join-Path $PSScriptRoot 'sign-update.ps1') -File $setup -Version $Version -Out $offer -Keys $Keys | Out-Null
        # The portable copy (#31): the app in a folder of its own. Its settings
        # stay in a data folder beside it, and updates replace it where it is.
        $zip = Join-Path $dist "Rafiqi-portable-$($kind.Name).zip"
        $box = Join-Path $dist 'portable'
        Remove-Item -Recurse -Force $box -ErrorAction SilentlyContinue
        New-Item -ItemType Directory -Force "$box\Rafiqi" | Out-Null
        # Named as the app, not as a setup (see src\setup\identity.rs): else
        # Windows never gives it notifications (#253).
        $latin = [Text.Encoding]::GetEncoding(28591)
        $program = $latin.GetString([IO.File]::ReadAllBytes((Join-Path $root $kind.Exe)))
        # As text of one byte and of two a letter.
        foreach ($mine in $env:USERPROFILE, $cargoHome, $root) {
            foreach ($form in $mine, $mine.Replace('\', '/')) {
                foreach ($coding in [Text.Encoding]::UTF8, [Text.Encoding]::Unicode) {
                    if ($program.IndexOf($latin.GetString($coding.GetBytes($form)), [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "The program has a path of this PC in it: $form" }
                }
            }
        }
        $asSetup = 'packageName="Rafiqi.SetupApp"'
        if ([regex]::Matches($program, [regex]::Escape($asSetup)).Count -ne 1) { throw 'The program names its package more or less than once' }
        [IO.File]::WriteAllBytes("$box\Rafiqi\rafiqi.exe", $latin.GetBytes($program.Replace($asSetup, 'packageName="Rafiqi.Personal"')))
        Compress-Archive -Path "$box\Rafiqi" -DestinationPath $zip -Force
        Remove-Item -Recurse -Force $box
        $setup, $zip, $offer
    }
    # Defender's opinion here; its cloud may still think otherwise on another PC.
    $scanner = "$env:ProgramFiles\Windows Defender\MpCmdRun.exe"
    if (Test-Path $scanner) {
        foreach ($file in $files | Where-Object { $_ -notlike '*.json' }) { Step "Scan $(Split-Path $file -Leaf)" { & $scanner -Scan -ScanType 3 -File $file -DisableRemediation } }
    }
    Write-Host "Ready: $($files -join ', ')"

    if (-not $Publish) { return }
    if (git status --porcelain) {
        Step 'Commit' { git commit -q -m "chore: release $Version" -- Cargo.toml Cargo.lock }
    }
    Step 'Tag' { git tag "v$Version" }
    Step 'Push' { git push origin HEAD "v$Version" }
    # The repository by name: with PixelPerch's as a second remote, gh can't choose.
    # All files at once: "latest" must never have one without the others.
    $text = Join-Path $dist 'notes.md'
    [IO.File]::WriteAllText($text, $(if ($Notes) { $Notes } else { "Rafiqi $Version" }))
    Step 'Release' { & $Gh release create "v$Version" @files --repo Thesnak/Rafiqi --title "Rafiqi $Version" --notes-file $text --latest }
} finally { Pop-Location }
