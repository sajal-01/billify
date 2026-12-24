# Copyright (c) 2026-27 tectune.in. All rights reserved.
# SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial
<#
.SYNOPSIS
Builds a signed Gintee release (Windows x64 NSIS setup + optional Android APK)
and publishes it to the configured GitHub repository unless -BuildOnly is set.

.DESCRIPTION
Run from inside the billify git repository on branch main or release/* with a
clean working tree with release versions already committed. HEAD must be on
vX.Y.Z for production or dev-channel for the dev prerelease. Use -DryRun to
validate the plan without building or publishing.

Secrets are read from environment variables only and are never printed:
  TAURI_SIGNING_PRIVATE_KEY
  TAURI_SIGNING_PRIVATE_KEY_PASSWORD
  BILLIFY_ANDROID_KEYSTORE_PATH
  BILLIFY_ANDROID_KEYSTORE_PASSWORD
  BILLIFY_ANDROID_KEY_ALIAS
  BILLIFY_ANDROID_KEY_PASSWORD

.EXAMPLE
.\scripts\release.ps1 -Version 1.2.3 -Flag feature -Title "Gintee 1.2.3" -Description "Faster invoices and bug fixes." -DryRun
#>
[CmdletBinding()]
param(
    [string]$Version = "",
    [ValidateSet("essential", "auto", "bugfix", "feature")]
    [string]$Flag = "feature",
    [string]$Title = "",
    [string]$Description = "",
    [string]$NotesFile = "",
    [switch]$Prerelease,
    [switch]$DryRun,
    [switch]$BuildOnly,
    [switch]$SkipAndroid,
    [ValidateSet("dev", "production")]
    [string]$Channel = "production"
)

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$WindowsTarget = "x86_64-pc-windows-msvc"


function Write-Step {
    param([string]$Message)
    Write-Host ""
    Write-Host "==> $Message" -ForegroundColor Cyan
}

function Write-Info {
    param([string]$Message)
    Write-Host "    $Message"
}

function Write-Warn {
    param([string]$Message)
    Write-Host "WARNING: $Message" -ForegroundColor Yellow
}

function Get-Executable {
    param([string]$Name, [string[]]$Fallbacks = @())
    $candidates = @($Name) + $Fallbacks
    foreach ($candidate in $candidates) {
        $cmd = Get-Command $candidate -ErrorAction SilentlyContinue
        if ($cmd -and $cmd.Source) {
            return $cmd.Source
        }
    }
    return $null
}

function Invoke-Native {
    param(
        [Parameter(Mandatory = $true)][string]$FilePath,
        [string[]]$Arguments = @(),
        [string]$ErrorMessage = "",
        [string]$WorkingDirectory = $RepoRoot
    )
    Push-Location -LiteralPath $WorkingDirectory
    try {
        & $FilePath @Arguments
        $exitCode = $LASTEXITCODE
    } finally {
        Pop-Location
    }
    if ($exitCode -ne 0) {
        if ([string]::IsNullOrWhiteSpace($ErrorMessage)) {
            $ErrorMessage = "Command failed: $FilePath"
        }
        throw "$ErrorMessage (exit code $exitCode)"
    }
}

function Invoke-Capture {
    param(
        [Parameter(Mandatory = $true)][string]$FilePath,
        [string[]]$Arguments = @(),
        [string]$WorkingDirectory = $RepoRoot
    )
    Push-Location -LiteralPath $WorkingDirectory
    try {
        $output = & $FilePath @Arguments 2>$null
        $exitCode = $LASTEXITCODE
    } finally {
        Pop-Location
    }
    $text = ""
    if ($null -ne $output) {
        $text = (($output | Out-String) -replace "`r`n", "`n").Trim()
    }
    return @{ Output = $text; ExitCode = $exitCode }
}

function Read-JsonFile {
    param([Parameter(Mandatory = $true)][string]$Path)
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        throw "File not found: $Path"
    }
    $text = [System.IO.File]::ReadAllText($Path)
    if ($text.Length -gt 0 -and $text[0] -eq [char]0xFEFF) {
        $text = $text.Substring(1)
    }
    try {
        return ($text | ConvertFrom-Json)
    } catch {
        throw "Could not parse JSON file ${Path}: $($_.Exception.Message)"
    }
}

function Write-Utf8NoBom {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][AllowEmptyString()][string]$Text
    )
    $encoding = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($Path, $Text, $encoding)
}

function Read-UpdaterSignature {
    param([string]$ArtifactPath)
    $path = "$ArtifactPath.sig"
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "Missing updater signature: $path"
    }
    $signature = [System.IO.File]::ReadAllText($path).Trim()
    $nativeSigPath = "$ArtifactPath.minisig"
    try {
        # Tauri wraps the standard minisign text format in base64.
        [System.IO.File]::WriteAllBytes($nativeSigPath, [Convert]::FromBase64String($signature))
        $verified = Invoke-Capture -FilePath $minisignExe -Arguments @("-V", "-Q", "-m", $ArtifactPath, "-x", $nativeSigPath, "-P", $minisignPubKey)
        if ($verified.ExitCode -ne 0) {
            throw "Updater signature verification failed for $ArtifactPath. Check that the signing key matches plugins.updater.pubkey."
        }
        if (($verified.Output -csplit "`t") -cnotcontains "version:$Version") {
            throw "Verified updater signature for $ArtifactPath is not bound to version $Version."
        }
    } finally {
        Remove-Item -LiteralPath $nativeSigPath -ErrorAction SilentlyContinue
    }
    return $signature
}

function Get-TrimmedEnv {
    param([string]$Name)
    $value = [Environment]::GetEnvironmentVariable($Name)
    if ($null -eq $value) { return $null }
    return $value
}

function Test-EnvSet {
    param([string]$Name)
    $value = [Environment]::GetEnvironmentVariable($Name)
    return -not [string]::IsNullOrEmpty($value)
}

# ---------------------------------------------------------------------------
# Validation (always runs, including -DryRun)
# ---------------------------------------------------------------------------

if (-not (Test-Path -LiteralPath (Join-Path $RepoRoot "package.json") -PathType Leaf)) {
    throw "release.ps1 must live in the billify/scripts directory (package.json not found at $RepoRoot)."
}

$Channel = $Channel.ToLowerInvariant()
$Flag = $Flag.ToLowerInvariant()

if ([string]::IsNullOrWhiteSpace($Version)) {
    throw "Version is required, for example -Version 1.2.3."
}
$Version = $Version.Trim()
if ($Version -notmatch '^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$') {
    throw "Invalid version '$Version'. Expected semver MAJOR.MINOR.PATCH (for example 1.2.3)."
}
$versionParts = $Version.Split('.')
$major = [int]$versionParts[0]
$minor = [int]$versionParts[1]
$patch = [int]$versionParts[2]
if ($minor -gt 99 -or $patch -gt 99) {
    throw "Invalid version '$Version'. Minor and patch must be 0..99 so the Android versionCode stays unique."
}
$versionCode = $major * 10000 + $minor * 100 + $patch

$Title = $Title.Trim()
$Description = $Description.Trim()
if ($Title.Length -lt 1 -or $Title.Length -gt 120) {
    throw "Title must be 1..120 characters (got $($Title.Length))."
}
if ($Description.Length -lt 1 -or $Description.Length -gt 600) {
    throw "Description must be 1..600 characters (got $($Description.Length))."
}

$notesText = ""
if (-not [string]::IsNullOrWhiteSpace($NotesFile)) {
    $notesCandidate = $NotesFile
    if (-not [System.IO.Path]::IsPathRooted($notesCandidate)) {
        $fromRepo = Join-Path $RepoRoot $notesCandidate
        if (Test-Path -LiteralPath $fromRepo -PathType Leaf) {
            $notesCandidate = $fromRepo
        }
    }
    if (-not (Test-Path -LiteralPath $notesCandidate -PathType Leaf)) {
        throw "NotesFile not found: $NotesFile"
    }
    $notesText = [System.IO.File]::ReadAllText((Resolve-Path -LiteralPath $notesCandidate).Path)
}

# The URLs must address the same repository that receives the release.
$configPath = Join-Path $RepoRoot "releases.config.json"
$config = Read-JsonFile -Path $configPath
$configOwner = [string]$config.owner
$configRepo = [string]$config.repo
if ($configOwner -cnotmatch '^[A-Za-z0-9][A-Za-z0-9-]*$' -or $configOwner -ieq 'OWNER' -or
    $configRepo -cnotmatch '^[A-Za-z0-9_-][A-Za-z0-9_.-]*$') {
    throw "releases.config.json must define a GitHub owner and repository name."
}
$repoSlug = "$configOwner/$configRepo"
$releaseBase = "https://github.com/$repoSlug/releases"
$hostPrefix = "$releaseBase/download/"
if ($config.releaseHostPrefix -cne $hostPrefix -or
    $config.stableManifestUrl -cne "$releaseBase/latest/download/latest.json" -or
    $config.devManifestUrl -cne "${hostPrefix}dev-channel/latest.json") {
    throw "The manifest URLs and releaseHostPrefix must match GitHub Releases for $repoSlug."
}

$tauri = Read-JsonFile -Path (Join-Path $RepoRoot "src-tauri/tauri.conf.json")
$package = Read-JsonFile -Path (Join-Path $RepoRoot "package.json")
if ($tauri.version -cne $Version -or $package.version -cne $Version) {
    throw "Version $Version must match tauri.conf.json and package.json. Run node scripts/sync-version.mjs --version $Version before committing and tagging."
}
$updater = $tauri.plugins.updater
if (@($updater.endpoints).Count -ne 1 -or $updater.endpoints[0] -cne $config.stableManifestUrl -or
    $updater.dangerousInsecureTransportProtocol -or $updater.dangerousAcceptInvalidCerts -or
    $updater.dangerousAcceptInvalidHostnames -or $updater.requireSignedVersion -ne $true -or
    $updater.windows.installMode -cne 'passive') {
    throw "tauri.conf.json must use the configured HTTPS stable feed, version-bound signatures and passive Windows updater mode."
}
$updaterPubKey = ([string]$updater.pubkey).Trim()

# Tooling that must exist for a real release.
$nodeExe = Get-Executable -Name "node"
if (-not $nodeExe) {
    throw "Node.js (node) was not found in PATH."
}
$npmExe = Get-Executable -Name "npm.cmd" -Fallbacks @("npm")
if (-not $npmExe) {
    throw "npm was not found in PATH."
}

$gitExe = Get-Executable -Name "git"
if (-not $gitExe) {
    throw "git was not found in PATH."
}
$ghExe = Get-Executable -Name "gh"
$minisignExe = Get-Executable -Name "minisign"

# Git state: branch main or release/*, clean tree, HEAD exactly on the tag.
if ($Channel -eq "dev") {
    $tag = "dev-channel"
} else {
    $tag = "v$Version"
}

Write-Step "Checking git state"
$branchResult = Invoke-Capture -FilePath $gitExe -Arguments @("-C", $RepoRoot, "rev-parse", "--abbrev-ref", "HEAD")
if ($branchResult.ExitCode -ne 0) {
    throw "Could not determine the current git branch. Run this script inside the billify git repository."
}
$branch = $branchResult.Output
if ($branch -ne "main" -and $branch -notmatch '^release/') {
    throw "Releases must be cut from 'main' or 'release/*' (current branch: '$branch')."
}

$statusResult = Invoke-Capture -FilePath $gitExe -Arguments @("-C", $RepoRoot, "status", "--porcelain")
if ($statusResult.ExitCode -ne 0) {
    throw "git status failed."
}
if ($statusResult.Output -ne "") {
    throw "Working tree is not clean. Commit or stash changes before releasing:`n$($statusResult.Output)"
}

$tagVerify = Invoke-Capture -FilePath $gitExe -Arguments @("-C", $RepoRoot, "rev-parse", "-q", "--verify", ("refs/tags/" + $tag + "^{commit}"))
if ($tagVerify.ExitCode -ne 0 -or [string]::IsNullOrWhiteSpace($tagVerify.Output)) {
    if ($Channel -eq "dev") {
        throw "Tag 'dev-channel' does not exist. Create or move the dev-channel tag to this commit, push it, then re-run."
    }
    throw "Tag '$tag' does not exist. Create it on this commit (git tag -a $tag -m 'Gintee $Version'), push it, then re-run."
}
$headResult = Invoke-Capture -FilePath $gitExe -Arguments @("-C", $RepoRoot, "rev-parse", "HEAD")
if ($headResult.ExitCode -ne 0) {
    throw "Could not resolve HEAD."
}
if ($headResult.Output -ne $tagVerify.Output) {
    throw "HEAD ($($headResult.Output)) is not exactly on tag '$tag' ($($tagVerify.Output)). Check out the tag commit before releasing."
}
Write-Info "branch: $branch"
Write-Info "HEAD is on tag: $tag ($($tagVerify.Output))"
Write-Info "working tree: clean"

$windowsAssetName = "Gintee_${Version}_x64-setup.exe"
$windowsUrl = $hostPrefix + $tag + "/" + $windowsAssetName
$androidAssetName = "gintee-$Version-android.apk"
$androidUrl = $hostPrefix + $tag + "/" + $androidAssetName

# Android signing configuration check (never prints values).
$keystorePropertiesPath = Join-Path $RepoRoot "src-tauri/gen/android/keystore.properties"
$androidEnvNames = @(
    "BILLIFY_ANDROID_KEYSTORE_PATH",
    "BILLIFY_ANDROID_KEYSTORE_PASSWORD",
    "BILLIFY_ANDROID_KEY_ALIAS",
    "BILLIFY_ANDROID_KEY_PASSWORD"
)
$missingAndroidEnv = @()
foreach ($envName in $androidEnvNames) {
    if (-not (Test-EnvSet -Name $envName)) {
        $missingAndroidEnv += $envName
    }
}
$hasAndroidEnv = ($missingAndroidEnv.Count -eq 0)
$hasAndroidKeystoreProps = Test-Path -LiteralPath $keystorePropertiesPath -PathType Leaf
$willBuildAndroid = (-not $SkipAndroid) -and ($hasAndroidEnv -or $hasAndroidKeystoreProps)
if ($willBuildAndroid -and $tauri.bundle.android.versionCode -ne $versionCode) {
    throw "Android versionCode in tauri.conf.json must be $versionCode. Sync the version before tagging."
}

# Signing env check (never prints values).
$hasSigningKey = Test-EnvSet -Name "TAURI_SIGNING_PRIVATE_KEY"
$hasSigningPassword = Test-EnvSet -Name "TAURI_SIGNING_PRIVATE_KEY_PASSWORD"

# ---------------------------------------------------------------------------
# Dry run: validate and print the plan only.
# ---------------------------------------------------------------------------

if ($DryRun) {
    Write-Step "Dry run: no files changed, no build, no network"
    Write-Host "Planned commands:"
    Write-Host "  cargo metadata --no-deps --format-version 1 --locked"
    Write-Host "  `$env:APP_ENV = 'release'"
    Write-Host "  `$env:BILLIFY_BUILD_CHANNEL = '$Channel'"
    Write-Host "  npm run tauri build -- --target $WindowsTarget --bundles nsis --ci -- --locked"
    Write-Host "  minisign: verify the installer and its signed version against plugins.updater.pubkey"
    if ($willBuildAndroid) {
        Write-Host "  GINTEE_ANDROID_DISTRIBUTION=sideload npm run tauri android build -- --apk --target aarch64"
        Write-Host "  apksigner verify --verbose <apk> (required when building Android)"
        Write-Host "  node node_modules/@tauri-apps/cli/tauri.js signer sign --app-version $Version <staging>/$androidAssetName"
    } elseif ($SkipAndroid) {
        Write-Host "  (Android build skipped: -SkipAndroid)"
    } else {
        Write-Host "  (Android build will be skipped: no Android signing environment or keystore.properties)"
    }
    Write-Host "  node scripts/release-manifest.mjs --input <staging>/manifest-input.json --output <staging>/latest.json"
    if ($BuildOnly) {
        Write-Host "  (no publish: -BuildOnly)"
    } elseif ($Channel -eq "dev") {
        Write-Host "  gh release upload dev-channel <assets> --repo $repoSlug --clobber (or gh release create dev-channel ... --verify-tag --prerelease --latest=false)"
    } else {
        Write-Host "  gh release create $tag <assets> --repo $repoSlug --verify-tag --title `"$Title`" --notes-file <notes>$(if ($Prerelease) { ' --prerelease --latest=false' } else { ' --latest' })"
    }

    Write-Host ""
    Write-Host "Planned manifest fields:"
    Write-Host "  version: $Version"
    Write-Host "  notes: $($notesText.Replace("`r`n", "`n").Replace("`r", "`n").Trim().Length) character(s) from $(if ([string]::IsNullOrWhiteSpace($NotesFile)) { 'empty' } else { $NotesFile })"
    Write-Host "  pub_date: generated during staging (UTC ISO-8601)"
    Write-Host "  platforms.windows-x86_64.url: $windowsUrl"
    Write-Host "  platforms.windows-x86_64.signature: from bundle/nsis/$windowsAssetName.sig"
    Write-Host "  billify.channel: $Channel"
    Write-Host "  billify.kind: full"
    Write-Host "  billify.flag: $Flag"
    Write-Host "  billify.title: $Title"
    Write-Host "  billify.description: $Description"
    Write-Host "  billify.min_supported_version: (omitted)"
    Write-Host "  billify.size_bytes.windows-x86_64: computed after build"
    if ($willBuildAndroid) {
        Write-Host "  billify.android: version_code=$versionCode, url=$androidUrl, sha256/signature/size_bytes computed after build"
    } else {
        Write-Host "  billify.android: (omitted)"
    }
    Write-Host "  billify.i18n: {}"
    Write-Host ""
    Write-Host "Signing environment: TAURI_SIGNING_PRIVATE_KEY=$(if ($hasSigningKey) { 'set' } else { 'missing' }), TAURI_SIGNING_PRIVATE_KEY_PASSWORD=$(if ($hasSigningPassword) { 'set' } else { 'missing' })"
    Write-Host "Updater public key: $(if ($updaterPubKey) { 'configured (not verified)' } else { 'missing; required for a signed build' })"
    Write-Host "Tools: minisign=$(if ($minisignExe) { 'available' } else { 'missing' }), gh=$(if ($ghExe) { 'available' } else { 'missing (required to publish)' })"
    Write-Host "Target release: $repoSlug tag=$tag"
    exit 0
}

# ---------------------------------------------------------------------------
# Real release
# ---------------------------------------------------------------------------

if ([string]::IsNullOrWhiteSpace($updaterPubKey)) {
    throw "No release public key is configured. Set plugins.updater.pubkey in src-tauri/tauri.conf.json before tagging."
}
try {
    $keyLines = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($updaterPubKey)).Trim() -split '\r?\n'
    if ($keyLines.Count -ne 2 -or $keyLines[0] -cnotlike 'untrusted comment:*' -or
        [Convert]::FromBase64String($keyLines[1]).Length -ne 42) {
        throw "Invalid minisign public key format."
    }
    $minisignPubKey = $keyLines[1]
} catch {
    throw "plugins.updater.pubkey must contain the public key text produced by tauri signer generate, not a path."
}
if (-not $minisignExe) {
    throw "minisign is required on PATH to verify release signatures before staging or publishing."
}
if (-not $BuildOnly -and -not $ghExe) {
    throw "GitHub CLI (gh) is required to publish. Use -BuildOnly to stage assets without publishing."
}
if (-not $hasSigningKey) {
    throw "TAURI_SIGNING_PRIVATE_KEY is not set. Export the updater private key content (or path, as supported by the Tauri CLI) before releasing."
}
if (-not $hasSigningPassword) {
    throw "TAURI_SIGNING_PRIVATE_KEY_PASSWORD is not set. Export the updater key password before releasing."
}

$cargoExe = Get-Executable -Name "cargo"
if (-not $cargoExe) {
    throw "Cargo is required on PATH for a release build."
}
$cargoManifest = Join-Path $RepoRoot "src-tauri/Cargo.toml"
$metadataResult = Invoke-Capture -FilePath $cargoExe -WorkingDirectory (Split-Path -Parent $cargoManifest) -Arguments @("metadata", "--manifest-path", $cargoManifest, "--no-deps", "--format-version", "1", "--locked")
if ($metadataResult.ExitCode -ne 0) {
    throw "Could not read Cargo metadata. Check src-tauri/Cargo.toml and Cargo.lock."
}
$metadata = $metadataResult.Output | ConvertFrom-Json
$cargoPackage = @($metadata.packages | Where-Object { $_.manifest_path -eq $cargoManifest })
if ($cargoPackage.Count -ne 1 -or $cargoPackage[0].version -cne $Version) {
    throw "Version $Version must match src-tauri/Cargo.toml. Sync the version before tagging."
}
if (-not $BuildOnly) {
    $remoteTag = Invoke-Capture -FilePath $gitExe -Arguments @("ls-remote", "--exit-code", "https://github.com/$repoSlug.git", "refs/tags/$tag", "refs/tags/$tag^{}")
    $remoteCommits = @($remoteTag.Output -split "`n" | ForEach-Object { ($_ -split "`t", 2)[0] })
    if ($remoteTag.ExitCode -ne 0 -or $remoteCommits -notcontains $headResult.Output) {
        throw "The remote tag '$tag' on $repoSlug does not resolve to HEAD. Push the intended tag before publishing."
    }
}

$bundleDir = Join-Path $metadata.target_directory "$WindowsTarget/release/bundle"
$StagingDir = Join-Path $bundleDir "release-staging"
if (Test-Path -LiteralPath $StagingDir) {
    Remove-Item -LiteralPath $StagingDir -Recurse -Force
}
New-Item -ItemType Directory -Path $StagingDir -Force | Out-Null

$previousAppEnv = $env:APP_ENV
$previousNodeEnv = $env:NODE_ENV
$previousBuildChannel = $env:BILLIFY_BUILD_CHANNEL
$env:APP_ENV = 'release'
$env:NODE_ENV = 'production'
$env:BILLIFY_BUILD_CHANNEL = $Channel
try {
    Write-Step "Building Windows NSIS setup and updater artifacts (channel: $Channel)"
    $setupPath = Join-Path $bundleDir "nsis/$windowsAssetName"
    $setupSigPath = "$setupPath.sig"
    foreach ($path in @($setupPath, $setupSigPath)) {
        if (Test-Path -LiteralPath $path -PathType Leaf) {
            Remove-Item -LiteralPath $path -Force
        }
    }
    $windowsBuildArgs = @("run", "tauri", "build", "--", "--target", $WindowsTarget, "--bundles", "nsis", "--ci", "--", "--locked")
    Invoke-Native -FilePath $npmExe -Arguments $windowsBuildArgs -ErrorMessage "Tauri Windows build failed"

    if (-not (Test-Path -LiteralPath $setupPath -PathType Leaf)) {
        throw "NSIS build did not produce the expected installer: $setupPath"
    }
    $windowsSignature = Read-UpdaterSignature -ArtifactPath $setupPath
    $windowsSize = [int64]((Get-Item -LiteralPath $setupPath).Length)
    $windowsSha256 = (Get-FileHash -LiteralPath $setupPath -Algorithm SHA256).Hash.ToLowerInvariant()

    Write-Info "Windows setup: $windowsAssetName"
    Write-Info "size: $windowsSize bytes"
    Write-Info "sha256: $windowsSha256"

    $androidInfo = $null
    if ($SkipAndroid) {
        Write-Step "Skipping Android build (-SkipAndroid)"
    } elseif (-not $willBuildAndroid) {
        Write-Step "Skipping Android build"
        Write-Warn "Android signing is not configured. Set BILLIFY_ANDROID_KEYSTORE_PATH, BILLIFY_ANDROID_KEYSTORE_PASSWORD, BILLIFY_ANDROID_KEY_ALIAS and BILLIFY_ANDROID_KEY_PASSWORD (or create src-tauri/gen/android/keystore.properties) to include a signed APK. The Windows release continues."
    } else {
        Write-Step "Building Android APK (aarch64, release)"
        $previousAndroidDistribution = $env:GINTEE_ANDROID_DISTRIBUTION
        try {
            $env:GINTEE_ANDROID_DISTRIBUTION = 'sideload'
            Invoke-Native -FilePath $npmExe -Arguments @("run", "tauri", "android", "build", "--", "--apk", "--target", "aarch64") -ErrorMessage "Tauri Android build failed"
        } finally {
            $env:GINTEE_ANDROID_DISTRIBUTION = $previousAndroidDistribution
        }

        $apkRoot = Join-Path $RepoRoot "src-tauri/gen/android/app/build/outputs/apk"
        $apkCandidates = @()
        if (Test-Path -LiteralPath $apkRoot -PathType Container) {
            $apkCandidates = @(Get-ChildItem -LiteralPath $apkRoot -Recurse -Filter "*.apk" -File | Where-Object { $_.Name -notlike "*unsigned*" -and $_.FullName -match 'release' } | Sort-Object LastWriteTime -Descending)
        }
        if ($apkCandidates.Count -eq 0) {
            throw "No signed release APK found under $apkRoot."
        }
        $sourceApk = $apkCandidates[0]
        $stagingApk = Join-Path $StagingDir $androidAssetName
        Copy-Item -LiteralPath $sourceApk.FullName -Destination $stagingApk -Force

        $androidHome = Get-TrimmedEnv -Name "ANDROID_HOME"
        if ([string]::IsNullOrWhiteSpace($androidHome)) {
            $androidHome = Get-TrimmedEnv -Name "ANDROID_SDK_ROOT"
        }
        $apksigner = $null
        if (-not [string]::IsNullOrWhiteSpace($androidHome)) {
            $buildToolsDir = Join-Path $androidHome "build-tools"
            if (Test-Path -LiteralPath $buildToolsDir -PathType Container) {
                $toolVersions = @(Get-ChildItem -LiteralPath $buildToolsDir -Directory | Sort-Object {
                        try { [version]$_.Name } catch { [version]"0.0" }
                    } -Descending)
                foreach ($toolVersion in $toolVersions) {
                    foreach ($toolName in @("apksigner.bat", "apksigner")) {
                        $candidate = Join-Path $toolVersion.FullName $toolName
                        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
                            $apksigner = $candidate
                            break
                        }
                    }
                    if ($apksigner) { break }
                }
            }
        }
        if ($apksigner) {
            Write-Info "Verifying APK signature with $apksigner"
            Invoke-Native -FilePath $apksigner -Arguments @("verify", "--verbose", $stagingApk) -ErrorMessage "apksigner verification failed for $androidAssetName"
        } else {
            throw "apksigner was not found under Android SDK build-tools. Install it or pass -SkipAndroid."
        }

        Write-Step "Signing Android APK with tauri signer sign"
        $tauriKey = $env:TAURI_SIGNING_PRIVATE_KEY
        try {
            # `build` accepts key paths in this variable; `signer sign` expects key contents.
            if ([System.IO.File]::Exists($tauriKey)) {
                $env:TAURI_SIGNING_PRIVATE_KEY = [System.IO.File]::ReadAllText($tauriKey).Trim()
            }
            Invoke-Native -FilePath $nodeExe -Arguments @((Join-Path $RepoRoot "node_modules/@tauri-apps/cli/tauri.js"), "signer", "sign", "--app-version", $Version, $stagingApk) -ErrorMessage "tauri signer sign failed for the Android APK"
        } finally {
            $env:TAURI_SIGNING_PRIVATE_KEY = $tauriKey
        }
        $stagingApkSig = $stagingApk + ".sig"
        $apkSignature = Read-UpdaterSignature -ArtifactPath $stagingApk
        $apkSha256 = (Get-FileHash -LiteralPath $stagingApk -Algorithm SHA256).Hash.ToLowerInvariant()
        $apkSize = [int64]((Get-Item -LiteralPath $stagingApk).Length)
        $androidInfo = @{
            Path = $stagingApk
            SigPath = $stagingApkSig
            Url = $androidUrl
            Signature = $apkSignature
            Sha256 = $apkSha256
            Size = $apkSize
        }
        Write-Info "Android APK: $androidAssetName"
        Write-Info "size: $apkSize bytes"
        Write-Info "sha256: $apkSha256"
    }

    Write-Step "Generating latest.json"
    $manifestInputPath = Join-Path $StagingDir "manifest-input.json"
    $manifestOutputPath = Join-Path $StagingDir "latest.json"
    $manifestInput = [ordered]@{
        version = $Version
        channel = $Channel
        flag = $Flag
        title = $Title
        description = $Description
        notes = $notesText
        pubDate = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ss.fffZ")
        windowsUrl = $windowsUrl
        windowsSignature = $windowsSignature
        windowsSize = $windowsSize
    }
    if ($null -ne $androidInfo) {
        $manifestInput.androidUrl = $androidInfo.Url
        $manifestInput.androidSignature = $androidInfo.Signature
        $manifestInput.androidSha256 = $androidInfo.Sha256
        $manifestInput.androidSize = $androidInfo.Size
        $manifestInput.androidVersionCode = $versionCode
    }
    Write-Utf8NoBom -Path $manifestInputPath -Text ($manifestInput | ConvertTo-Json -Depth 5)
    $manifestScript = Join-Path $PSScriptRoot "release-manifest.mjs"
    Invoke-Native -FilePath $nodeExe -Arguments @($manifestScript, "--input", $manifestInputPath, "--output", $manifestOutputPath) -ErrorMessage "release-manifest generation failed"
    Remove-Item -LiteralPath $manifestInputPath -Force -ErrorAction SilentlyContinue
    $manifest = Read-JsonFile -Path $manifestOutputPath
    Write-Info "manifest: $manifestOutputPath"

    # Release notes for GitHub (the manifest notes field is normalized by node).
    $releaseNotesPath = Join-Path $StagingDir "release-notes.md"
    $releaseNotesText = $notesText.Trim()
    if ([string]::IsNullOrWhiteSpace($releaseNotesText)) {
        $releaseNotesText = "$Title`n`n$Description"
    }
    Write-Utf8NoBom -Path $releaseNotesPath -Text ($releaseNotesText + "`n")

    # Assets to upload.
    Copy-Item -LiteralPath $setupPath, $setupSigPath -Destination $StagingDir
    $uploadAssets = @((Join-Path $StagingDir $windowsAssetName), (Join-Path $StagingDir "$windowsAssetName.sig"))
    if ($null -ne $androidInfo) {
        $uploadAssets += $androidInfo.Path
        $uploadAssets += $androidInfo.SigPath
    }
    $uploadAssets += $manifestOutputPath

    # Local release report with package sizes (recorded for future delta decisions).
    $reportLines = @(
        "Gintee release $Version ($Channel channel)",
        "tag: $tag",
        "flag: $Flag",
        "title: $Title",
        "description: $Description",
        "pub_date: $($manifest.pub_date)",
        "windows asset: $windowsAssetName",
        "windows size_bytes: $windowsSize",
        "windows sha256: $windowsSha256",
        "windows url: $windowsUrl"
    )
    if ($null -ne $androidInfo) {
        $reportLines += "android asset: $androidAssetName"
        $reportLines += "android version_code: $versionCode"
        $reportLines += "android size_bytes: $($androidInfo.Size)"
        $reportLines += "android sha256: $($androidInfo.Sha256)"
        $reportLines += "android url: $androidUrl"
    } else {
        $reportLines += "android asset: skipped"
    }
    $reportPath = Join-Path $StagingDir "release-report.txt"
    Write-Utf8NoBom -Path $reportPath -Text (($reportLines -join "`n") + "`n")

    if ($BuildOnly) {
        Write-Step "Signed assets staged in $StagingDir; nothing published"
    } else {
        Write-Step "Publishing release $tag to $repoSlug"
        $createArgs = @("release", "create", $tag) + $uploadAssets + @("--repo", $repoSlug, "--verify-tag", "--notes-file", $releaseNotesPath)
        if ($Channel -eq "dev") {
            $viewResult = Invoke-Capture -FilePath $ghExe -Arguments @("release", "view", $tag, "--repo", $repoSlug, "--json", "isDraft,isPrerelease")
            if ($viewResult.ExitCode -eq 0) {
                $existing = $viewResult.Output | ConvertFrom-Json
                if ($existing.isDraft -or -not $existing.isPrerelease) {
                    throw "The existing dev-channel release must be a published prerelease."
                }
                # Keep the old manifest live until the new installer and signatures are uploaded.
                $packages = @($uploadAssets | Where-Object { $_ -ne $manifestOutputPath })
                Invoke-Native -FilePath $ghExe -Arguments (@("release", "upload", $tag) + $packages + @("--repo", $repoSlug, "--clobber")) -ErrorMessage "gh release upload failed for dev-channel packages"
                Invoke-Native -FilePath $ghExe -Arguments @("release", "upload", $tag, $manifestOutputPath, "--repo", $repoSlug, "--clobber") -ErrorMessage "gh release upload failed for dev-channel manifest"
            } else {
                Invoke-Native -FilePath $ghExe -Arguments ($createArgs + @("--title", "Dev channel", "--prerelease", "--latest=false")) -ErrorMessage "gh release create failed for dev-channel"
            }
        } else {
            $createArgs += @("--title", $Title)
            if ($Prerelease) {
                $createArgs += @("--prerelease", "--latest=false")
            } else {
                $createArgs += "--latest"
            }
            Invoke-Native -FilePath $ghExe -Arguments $createArgs -ErrorMessage "gh release create failed for $tag (existing versioned releases are not replaced)"
        }
        Write-Step "Release published"
    }
    Write-Host "  version: $Version (channel $Channel, flag $Flag)"
    Write-Host "  tag: $tag"
    Write-Host "  windows: $windowsAssetName ($windowsSize bytes, sha256 $windowsSha256)"
    if ($null -ne $androidInfo) {
        Write-Host "  android: $androidAssetName ($($androidInfo.Size) bytes, sha256 $($androidInfo.Sha256))"
    } else {
        Write-Host "  android: skipped"
    }
    Write-Host "  manifest: $manifestOutputPath"
    Write-Host "  report: $reportPath"
    if (-not $BuildOnly) {
        if ($Channel -eq "dev") {
            Write-Host "  manifest URL: $($config.devManifestUrl)"
        } elseif (-not $Prerelease) {
            Write-Host "  manifest URL: $($config.stableManifestUrl)"
        } else {
            Write-Host "  manifest URL: ${hostPrefix}$tag/latest.json (not on stable feed)"
        }
    }
} finally {
    $env:APP_ENV = $previousAppEnv
    $env:NODE_ENV = $previousNodeEnv
    if ($null -eq $previousBuildChannel) {
        Remove-Item Env:BILLIFY_BUILD_CHANNEL -ErrorAction SilentlyContinue
    } else {
        $env:BILLIFY_BUILD_CHANNEL = $previousBuildChannel
    }
}
