# Copyright (c) 2026-27 tectune.in. All rights reserved.
# SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial
<#
.SYNOPSIS
Builds and publishes a Billify release (Windows NSIS setup + optional signed
Android APK) with the Tauri static updater manifest.

.DESCRIPTION
Run from inside the billify git repository on branch main or release/* with a
clean working tree. Production releases require HEAD to be exactly on tag
vX.Y.Z; the dev channel uses the fixed pre-release tag dev-channel.

Secrets are read from environment variables only and are never printed:
  TAURI_SIGNING_PRIVATE_KEY
  TAURI_SIGNING_PRIVATE_KEY_PASSWORD
  BILLIFY_ANDROID_KEYSTORE_PATH
  BILLIFY_ANDROID_KEYSTORE_PASSWORD
  BILLIFY_ANDROID_KEY_ALIAS
  BILLIFY_ANDROID_KEY_PASSWORD

.EXAMPLE
.\scripts\release.ps1 -Version 1.2.3 -Flag feature -Title "Billify 1.2.3" -Description "Faster invoices and bug fixes." -DryRun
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
    [switch]$SkipAndroid,
    [ValidateSet("dev", "production")]
    [string]$Channel = "production"
)

$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$StagingDir = Join-Path $RepoRoot "src-tauri/target/release/bundle/release-staging"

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

# Release repository config and placeholder guard.
$configPath = Join-Path $RepoRoot "releases.config.json"
$config = Read-JsonFile -Path $configPath
$configOwner = [string]$config.owner
$configRepo = [string]$config.repo
if ([string]::IsNullOrWhiteSpace($configOwner) -or [string]::IsNullOrWhiteSpace($configRepo)) {
    throw "releases.config.json must define non-empty 'owner' and 'repo'."
}
if ($configOwner -match 'OWNER' -or $configRepo -match 'OWNER') {
    throw "releases.config.json still contains the OWNER placeholder (owner='$configOwner', repo='$configRepo'). Replace OWNER with your GitHub username or organisation before releasing."
}
$configUrls = @("stableManifestUrl", "devManifestUrl", "releaseHostPrefix")
foreach ($field in $configUrls) {
    $value = [string]$config.$field
    if ([string]::IsNullOrWhiteSpace($value)) {
        throw "releases.config.json is missing '$field'."
    }
    if ($value -match '/OWNER/') {
        throw "releases.config.json '$field' still contains the /OWNER/ placeholder. Replace OWNER before releasing."
    }
    if ($value -notmatch '^https://') {
        throw "releases.config.json '$field' must be an https URL."
    }
}
$repoSlug = "$configOwner/$configRepo"
$hostPrefix = [string]$config.releaseHostPrefix
if (-not $hostPrefix.EndsWith("/")) {
    $hostPrefix = $hostPrefix + "/"
}

# Tooling that must exist for a real release.
$nodeExe = Get-Executable -Name "node"
if (-not $nodeExe) {
    throw "Node.js (node) was not found in PATH."
}
$npmExe = Get-Executable -Name "npm" -Fallbacks @("npm.cmd")
if (-not $npmExe) {
    throw "npm was not found in PATH."
}
$npxExe = Get-Executable -Name "npx" -Fallbacks @("npx.cmd")
$gitExe = Get-Executable -Name "git"
if (-not $gitExe) {
    throw "git was not found in PATH."
}
$ghExe = Get-Executable -Name "gh" -Fallbacks @("gh.exe")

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
    throw "Tag '$tag' does not exist. Create it on this commit (git tag -a $tag -m 'Billify $Version'), push it, then re-run."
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

$windowsAssetName = "Billify_${Version}_x64-setup.exe"
$windowsUrl = $hostPrefix + $tag + "/" + $windowsAssetName
$androidAssetName = "billify-$Version-android.apk"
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

# Signing env check (never prints values).
$hasSigningKey = Test-EnvSet -Name "TAURI_SIGNING_PRIVATE_KEY"
$hasSigningPassword = Test-EnvSet -Name "TAURI_SIGNING_PRIVATE_KEY_PASSWORD"

# ---------------------------------------------------------------------------
# Dry run: validate and print the plan only.
# ---------------------------------------------------------------------------

if ($DryRun) {
    Write-Step "Dry run: no files changed, no build, no network"
    Write-Host "Planned commands:"
    Write-Host "  node scripts/sync-version.mjs --version $Version"
    Write-Host "  `$env:BILLIFY_BUILD_CHANNEL = '$Channel'"
    if ($Channel -eq "dev") {
        Write-Host "  npm run tauri build -- --bundles nsis --config src-tauri/tauri.dev.conf.json"
    } else {
        Write-Host "  npm run tauri build -- --bundles nsis"
    }
    if ($willBuildAndroid) {
        Write-Host "  npm run tauri android build -- --apk --target aarch64"
        Write-Host "  apksigner verify --verbose <apk> (when ANDROID_HOME/build-tools is available)"
        Write-Host "  node node_modules/@tauri-apps/cli/tauri.js signer sign --app-version $Version <staging>/$androidAssetName"
    } elseif ($SkipAndroid) {
        Write-Host "  (Android build skipped: -SkipAndroid)"
    } else {
        Write-Host "  (Android build will be skipped: no Android signing environment or keystore.properties)"
    }
    Write-Host "  node scripts/release-manifest.mjs --input <staging>/manifest-input.json --output <staging>/latest.json"
    if ($ghExe) {
        if ($Channel -eq "dev") {
            Write-Host "  gh release upload dev-channel <assets> --repo $repoSlug --clobber  (or gh release create dev-channel ... --prerelease)"
        } else {
            Write-Host "  gh release create $tag <assets> --repo $repoSlug --title `"$Title`" --notes-file <notes>$(if ($Prerelease) { ' --prerelease' } else { ' --latest' })"
        }
    } else {
        Write-Host "  (gh not found: the script will print manual upload steps after building)"
    }

    Write-Host ""
    Write-Host "Planned manifest fields:"
    Write-Host "  version: $Version"
    Write-Host "  notes: $($notesText.Replace("`r`n", "`n").Replace("`r", "`n").Trim().Length) character(s) from $(if ([string]::IsNullOrWhiteSpace($NotesFile)) { 'empty' } else { $NotesFile })"
    Write-Host "  pub_date: generated at publish time (UTC ISO-8601)"
    Write-Host "  platforms.windows-x86_64.url: $windowsUrl"
    Write-Host "  platforms.windows-x86_64.signature: from src-tauri/target/release/bundle/nsis/$windowsAssetName.sig"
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
    Write-Host "Publish tool: gh=$(if ($ghExe) { 'available' } else { 'missing (manual steps will be printed)' })"
    Write-Host "Target release: $repoSlug tag=$tag"
    exit 0
}

# ---------------------------------------------------------------------------
# Real release
# ---------------------------------------------------------------------------

if (-not $hasSigningKey) {
    throw "TAURI_SIGNING_PRIVATE_KEY is not set. Export the updater private key content (or path, as supported by the Tauri CLI) before releasing."
}
if (-not $hasSigningPassword) {
    throw "TAURI_SIGNING_PRIVATE_KEY_PASSWORD is not set. Export the updater key password before releasing."
}

Write-Step "Syncing version to $Version (Android versionCode $versionCode)"
$syncScript = Join-Path $PSScriptRoot "sync-version.mjs"
Invoke-Native -FilePath $nodeExe -Arguments @($syncScript, "--version", $Version) -ErrorMessage "sync-version failed"

if (Test-Path -LiteralPath $StagingDir) {
    Remove-Item -LiteralPath $StagingDir -Recurse -Force
}
New-Item -ItemType Directory -Path $StagingDir -Force | Out-Null

$previousBuildChannel = $env:BILLIFY_BUILD_CHANNEL
$env:BILLIFY_BUILD_CHANNEL = $Channel
try {
    Write-Step "Building Windows NSIS setup and updater artifacts (channel: $Channel)"
    $windowsBuildArgs = @("run", "tauri", "build", "--", "--bundles", "nsis")
    if ($Channel -eq "dev") {
        $windowsBuildArgs += @("--config", "src-tauri/tauri.dev.conf.json")
    }
    Invoke-Native -FilePath $npmExe -Arguments $windowsBuildArgs -ErrorMessage "Tauri Windows build failed"

    $nsisDir = Join-Path $RepoRoot "src-tauri/target/release/bundle/nsis"
    if (-not (Test-Path -LiteralPath $nsisDir -PathType Container)) {
        throw "NSIS bundle directory not found: $nsisDir"
    }
    $exeCandidates = @(Get-ChildItem -LiteralPath $nsisDir -Filter "*.exe" -File | Where-Object { $_.Name -like "*setup*" } | Sort-Object LastWriteTime -Descending)
    if ($exeCandidates.Count -eq 0) {
        $exeCandidates = @(Get-ChildItem -LiteralPath $nsisDir -Filter "*.exe" -File | Sort-Object LastWriteTime -Descending)
    }
    if ($exeCandidates.Count -eq 0) {
        throw "No NSIS setup .exe found under $nsisDir."
    }
    $setupExe = $exeCandidates[0]
    $setupSigPath = $setupExe.FullName + ".sig"
    if (-not (Test-Path -LiteralPath $setupSigPath -PathType Leaf)) {
        $sigCandidates = @(Get-ChildItem -LiteralPath $nsisDir -Filter "*.sig" -File | Sort-Object LastWriteTime -Descending)
        if ($sigCandidates.Count -gt 0) {
            $setupSigPath = $sigCandidates[0].FullName
        } else {
            throw "Updater signature not found for $($setupExe.Name) in $nsisDir. Enable updater artifacts in tauri.conf.json and ensure TAURI_SIGNING_PRIVATE_KEY is set for the build."
        }
    }
    $windowsSignature = ([System.IO.File]::ReadAllText($setupSigPath)).Trim()
    if ([string]::IsNullOrWhiteSpace($windowsSignature)) {
        throw "Updater signature file is empty: $setupSigPath"
    }
    $windowsSize = [int64]((Get-Item -LiteralPath $setupExe.FullName).Length)
    $windowsSha256 = (Get-FileHash -LiteralPath $setupExe.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    $windowsAssetName = $setupExe.Name
    $windowsUrl = $hostPrefix + $tag + "/" + $windowsAssetName

    Write-Info "Windows setup: $($setupExe.Name)"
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
        Invoke-Native -FilePath $npmExe -Arguments @("run", "tauri", "android", "build", "--", "--apk", "--target", "aarch64") -ErrorMessage "Tauri Android build failed"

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
            Write-Warn "apksigner was not found under ANDROID_HOME/build-tools; skipping APK signature verification."
        }

        Write-Step "Signing Android APK with tauri signer sign"
        Invoke-Native -FilePath $nodeExe -Arguments @((Join-Path $RepoRoot "node_modules/@tauri-apps/cli/tauri.js"), "signer", "sign", "--app-version", $Version, $stagingApk) -ErrorMessage "tauri signer sign failed for the Android APK"
        $stagingApkSig = $stagingApk + ".sig"
        if (-not (Test-Path -LiteralPath $stagingApkSig -PathType Leaf)) {
            throw "APK signature file not found after signing: $stagingApkSig"
        }
        $apkSignature = ([System.IO.File]::ReadAllText($stagingApkSig)).Trim()
        if ([string]::IsNullOrWhiteSpace($apkSignature)) {
            throw "APK signature file is empty: $stagingApkSig"
        }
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
    $uploadAssets = @($setupExe.FullName, $setupSigPath, $manifestOutputPath)
    if ($null -ne $androidInfo) {
        $uploadAssets += $androidInfo.Path
        $uploadAssets += $androidInfo.SigPath
    }

    # Local release report with package sizes (recorded for future delta decisions).
    $reportLines = @(
        "Billify release $Version ($Channel channel)",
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

    Write-Step "Publishing release $tag to $repoSlug"
    if (-not $ghExe) {
        Write-Warn "GitHub CLI (gh) was not found. No release was published. Upload these files manually."
        Write-Host ""
        Write-Host "Manual publish steps for repository $repoSlug (tag $tag):"
        if ($Channel -eq "dev") {
            Write-Host "  1. Ensure tag 'dev-channel' is pushed: git push --force origin dev-channel"
            Write-Host "  2. Open https://github.com/$repoSlug/releases and edit the existing 'Dev channel' pre-release (tag dev-channel)."
            Write-Host "     If it does not exist, create a pre-release with tag dev-channel and title 'Dev channel'."
            Write-Host "  3. Replace/upload these assets:"
        } else {
            Write-Host "  1. Ensure tag '$tag' is pushed: git push origin $tag"
            Write-Host "  2. Open https://github.com/$repoSlug/releases/new?tag=$tag"
            Write-Host "     Title: $Title"
            if ($Prerelease) {
                Write-Host "     Mark as: pre-release"
            } else {
                Write-Host "     Mark as: latest release"
            }
            Write-Host "     Release notes: $releaseNotesPath"
            Write-Host "  3. Upload these assets:"
        }
        foreach ($asset in $uploadAssets) {
            Write-Host "     - $(Split-Path -Leaf $asset)  ($asset)"
        }
        Write-Host ""
        Write-Host "Manifest URL (must be uploaded as latest.json):"
        if ($Channel -eq "dev") {
            Write-Host "  $($config.devManifestUrl)"
        } else {
            Write-Host "  $($config.stableManifestUrl)"
        }
        Write-Host ""
        Write-Host "Release report: $reportPath"
        exit 0
    }

    if ($Channel -eq "dev") {
        $viewResult = Invoke-Capture -FilePath $ghExe -Arguments @("release", "view", "dev-channel", "--repo", $repoSlug)
        if ($viewResult.ExitCode -eq 0) {
            Write-Info "Updating existing dev-channel release assets (--clobber)."
            $uploadArgs = @("release", "upload", "dev-channel") + $uploadAssets + @("--repo", $repoSlug, "--clobber")
            Invoke-Native -FilePath $ghExe -Arguments $uploadArgs -ErrorMessage "gh release upload failed for dev-channel"
        } else {
            Write-Info "Creating dev-channel pre-release."
            $createArgs = @("release", "create", "dev-channel") + $uploadAssets + @("--repo", $repoSlug, "--title", "Dev channel", "--prerelease", "--notes-file", $releaseNotesPath)
            Invoke-Native -FilePath $ghExe -Arguments $createArgs -ErrorMessage "gh release create failed for dev-channel"
        }
    } else {
        $viewResult = Invoke-Capture -FilePath $ghExe -Arguments @("release", "view", $tag, "--repo", $repoSlug)
        if ($viewResult.ExitCode -eq 0) {
            Write-Info "Release $tag already exists; uploading assets with --clobber and updating metadata."
            $uploadArgs = @("release", "upload", $tag) + $uploadAssets + @("--repo", $repoSlug, "--clobber")
            Invoke-Native -FilePath $ghExe -Arguments $uploadArgs -ErrorMessage "gh release upload failed for $tag"
            $editArgs = @("release", "edit", $tag, "--repo", $repoSlug, "--title", $Title, "--notes-file", $releaseNotesPath)
            if ($Prerelease) {
                $editArgs += "--prerelease"
            } else {
                $editArgs += "--latest"
            }
            Invoke-Native -FilePath $ghExe -Arguments $editArgs -ErrorMessage "gh release edit failed for $tag"
        } else {
            Write-Info "Creating release $tag."
            $createArgs = @("release", "create", $tag) + $uploadAssets + @("--repo", $repoSlug, "--title", $Title, "--notes-file", $releaseNotesPath)
            if ($Prerelease) {
                $createArgs += "--prerelease"
            } else {
                $createArgs += "--latest"
            }
            Invoke-Native -FilePath $ghExe -Arguments $createArgs -ErrorMessage "gh release create failed for $tag"
        }
    }

    Write-Step "Release complete"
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
    if ($Channel -eq "dev") {
        Write-Host "  manifest URL: $($config.devManifestUrl)"
    } else {
        Write-Host "  manifest URL: $($config.stableManifestUrl)"
    }
} finally {
    if ($null -eq $previousBuildChannel) {
        Remove-Item Env:BILLIFY_BUILD_CHANNEL -ErrorAction SilentlyContinue
    } else {
        $env:BILLIFY_BUILD_CHANNEL = $previousBuildChannel
    }
}
