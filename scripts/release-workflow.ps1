# SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial
[CmdletBinding(DefaultParameterSetName = 'Build')]
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('stable', 'patch', 'debug')]
    [string]$Type,
    [Parameter(Mandatory = $true)]
    [ValidatePattern('^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$')]
    [string]$Version,
    [Parameter(ParameterSetName = 'Prepare', Mandatory = $true)]
    [switch]$Prepare,
    [Parameter(ParameterSetName = 'Plan', Mandatory = $true)]
    [switch]$DryRun
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$Type = $Type.ToLowerInvariant()
$releaseTag = "v$Version"
$debugTag = "$releaseTag-debug"
$tag = if ($Type -eq 'debug') { $debugTag } else { $releaseTag }
$tagPattern = '^v([0-9]+\.[0-9]+\.[0-9]+)(-debug)?$'
$notesPath = "release/$Type/v$Version [$Type].md"
$utf8 = [Text.UTF8Encoding]::new($false)
$windowsTarget = 'x86_64-pc-windows-msvc'
$androidNames = @('BILLIFY_ANDROID_KEYSTORE_PATH', 'BILLIFY_ANDROID_KEYSTORE_PASSWORD', 'BILLIFY_ANDROID_KEY_ALIAS', 'BILLIFY_ANDROID_KEY_PASSWORD')

function Invoke-Checked($Command, [string[]]$Arguments) {
    & $Command @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Command $($Arguments[0]) failed (exit $LASTEXITCODE)." }
}

function Assert-Clean {
    $changes = @(Invoke-Checked git @('status', '--porcelain'))
    if ($changes.Count) { throw "Commit the intended release files before continuing:`n$($changes -join "`n")" }
}

function Confirm-RemoteTags {
    $refs = @(Invoke-Checked git @('ls-remote', '--tags', '--refs', "https://github.com/$slug.git", 'refs/tags/v*'))
    foreach ($ref in $refs) {
        $hash, $name = $ref -split "`t", 2
        $remoteTag = $name -replace '^refs/tags/', ''
        if ($remoteTag -notmatch $tagPattern) { continue }
        if ($remoteTag -in @($releaseTag, $debugTag)) { throw "$remoteTag already exists on $slug. Choose an unused version." }
        $localHash = & git rev-parse -q --verify $name
        if ($LASTEXITCODE -ne 0 -or $localHash -cne $hash) {
            throw "Local $name is missing or differs from $slug. Sync and review the release repo tags before allocating a build number."
        }
    }
}

function Get-PreviousBuild {
    $code = 0
    $versionFloor = [version]'0.0.0'
    foreach ($name in @(Invoke-Checked git @('tag', '--list', 'v*'))) {
        if ($name -notmatch $tagPattern) { continue }
        $number = [version]$Matches[1]
        if ($name -eq $tag -and -not $Prepare) { continue }
        if ($name -in @($releaseTag, $debugTag)) { throw "$name is already reserved locally. Use a different version." }
        if ($number -gt $versionFloor) { $versionFloor = $number }
        $taggedConfig = (Invoke-Checked git @('show', "refs/tags/${name}:src-tauri/tauri.conf.json")) -join "`n" | ConvertFrom-Json
        $code = [Math]::Max($code, [int]$taggedConfig.bundle.android.versionCode)
    }
    [pscustomobject]@{ Code = $code; Version = $versionFloor }
}

Push-Location -LiteralPath $root
try {
    Assert-Clean
    if ((Invoke-Checked git @('branch', '--show-current')) -cne 'main') {
        throw 'Run the template workflow on main so Android build numbers are allocated from one release history.'
    }

    $config = Get-Content -LiteralPath 'releases.config.json' -Raw | ConvertFrom-Json
    $slug = "$($config.owner)/$($config.repo)"
    if ($slug -notmatch '^[A-Za-z0-9][A-Za-z0-9-]*/[A-Za-z0-9_.-]+$') { throw 'Invalid release repository.' }
    $tauri = Get-Content -LiteralPath 'src-tauri/tauri.conf.json' -Raw | ConvertFrom-Json
    $package = Get-Content -LiteralPath 'package.json' -Raw | ConvertFrom-Json
    $previous = Get-PreviousBuild
    $npm = 'npm.cmd'

    if ($Prepare) {
        Confirm-RemoteTags
        if ([version]$Version -le [version]$tauri.version -or [version]$Version -le $previous.Version) {
            throw "Choose a version newer than the checkout ($($tauri.version)) and the latest local release tag ($($previous.Version))."
        }
        if (Test-Path -LiteralPath $notesPath) { throw "Release notes already exist: $notesPath" }
        $nextCode = [Math]::Max([int]$tauri.bundle.android.versionCode, $previous.Code) + 1
        Invoke-Checked node @('scripts/sync-version.mjs', '--version', $Version, '--android-code', "$nextCode")
        Invoke-Checked cargo @('metadata', '--manifest-path', 'src-tauri/Cargo.toml', '--format-version', '1') | Out-Null
        New-Item -ItemType Directory -Path (Split-Path -Parent $notesPath) -Force | Out-Null
        $section = switch ($Type) { stable { 'Features' } patch { 'Fixes' } debug { 'Testing notes' } }
        [IO.File]::WriteAllText((Join-Path $root $notesPath), "# Details about $Type release v$Version`n`n${section}:`n- TODO: Describe the changes.`n`nAndroid build number: $nextCode`n", $utf8)
        Write-Host "Prepared $notesPath (Android build number $nextCode). Replace the TODO, review and commit the notes and version files, then run:"
        Write-Host "  npm run release:workflow -- -Type $Type -Version $Version"
        return
    }

    if ($tauri.version -cne $Version -or $package.version -cne $Version -or -not (Test-Path -LiteralPath $notesPath -PathType Leaf)) {
        throw "Missing prepared release version or notes. Run with -Prepare and commit the generated files first. Expected $notesPath."
    }
    $code = [int]$tauri.bundle.android.versionCode
    if ($code -lt 1 -or $code -gt 2100000000 -or $code -le $previous.Code -or [version]$Version -le $previous.Version) {
        throw "Version $Version / Android build number $code must be newer than the other tagged builds."
    }
    $notes = Get-Content -LiteralPath $notesPath -Raw -Encoding UTF8
    if ($notes -match '(?m)^\s*-\s*TODO:' -or $notes -notmatch "(?m)^Android build number: ${code}\s*$") {
        throw "Complete and commit $notesPath, including Android build number $code."
    }
    $head = Invoke-Checked git @('rev-parse', 'HEAD')
    $existing = & git rev-parse --verify -q "refs/tags/$tag^{commit}"
    if ($LASTEXITCODE -eq 0 -and $existing -cne $head) { throw "Local tag $tag points at a different commit. This workflow never moves tags." }
    if ($Type -ne 'debug') {
        $missing = @(@('TAURI_SIGNING_PRIVATE_KEY', 'TAURI_SIGNING_PRIVATE_KEY_PASSWORD') | Where-Object { -not [Environment]::GetEnvironmentVariable($_) })
        if (-not (Test-Path -LiteralPath 'src-tauri/gen/android/keystore.properties' -PathType Leaf)) {
            $missing += @($androidNames | Where-Object { -not [Environment]::GetEnvironmentVariable($_) })
        }
        if ($missing) { throw "Load the signing variables in this PowerShell window: $($missing -join ', ')" }
        if (-not (Get-Command minisign -ErrorAction SilentlyContinue)) { throw 'Install minisign before building stable or patch.' }
    }

    $testScript = if ($Type -eq 'debug') { 'test:patch' } else { 'test:release' }
    Write-Host "$Type build $tag at $head | Android build number $code | notes: $notesPath"
    if ($DryRun) {
        Write-Host "Would run npm run $testScript, create/verify the local tag, and build Windows x64 and Android ARM64. Nothing changed or published."
        Write-Host "To proceed: npm run release:workflow -- -Type $Type -Version $Version"
        return
    }
    Confirm-RemoteTags
    Invoke-Checked $npm @('run', $testScript)
    Assert-Clean
    if ((Invoke-Checked git @('rev-parse', 'HEAD')) -cne $head) { throw 'HEAD changed during testing; start again.' }

    $metadata = (Invoke-Checked cargo @('metadata', '--manifest-path', 'src-tauri/Cargo.toml', '--no-deps', '--locked', '--format-version', '1')) -join "`n" | ConvertFrom-Json
    $appPackage = @($metadata.packages | Where-Object { $_.manifest_path -eq (Join-Path $root 'src-tauri/Cargo.toml') })
    if ($appPackage.Count -ne 1 -or $appPackage[0].version -cne $Version) {
        throw "Cargo package version must be $Version before tagging."
    }
    if ($existing -cne $head) { Invoke-Checked git @('tag', '-a', $tag, $head, '-m', "Gintee $Version [$Type]") }

    if ($Type -eq 'debug') {
        $env:BILLIFY_BUILD_CHANNEL = 'dev'
        $env:GINTEE_ANDROID_DISTRIBUTION = 'play'
        $env:GINTEE_DEBUG_DISTRIBUTION = '1'
        $started = [DateTime]::UtcNow
        Invoke-Checked $npm @('run', 'build:development:desktop', '--', '--config', 'src-tauri/tauri.workflow-debug.conf.json', '--debug', '--target', $windowsTarget, '--bundles', 'nsis', '--ci', '--', '--locked')
        Invoke-Checked $npm @('run', 'build:development:android', '--', '--debug', '--apk', '--target', 'aarch64')
        $windowsDir = Join-Path $metadata.target_directory "$windowsTarget/debug/bundle/nsis"
        $apkDir = 'src-tauri/gen/android/app/build/outputs/apk'
        $windows = @(Get-ChildItem -LiteralPath $windowsDir -Filter '*-setup.exe' -File | Where-Object { $_.Name -like "*_${Version}_x64-setup.exe" -and $_.LastWriteTimeUtc -ge $started })
        $apk = @(Get-ChildItem -LiteralPath $apkDir -Filter '*.apk' -File -Recurse | Where-Object { $_.Directory.Name -eq 'debug' -and $_.Name -notlike '*unsigned*' -and $_.LastWriteTimeUtc -ge $started })
        if ($windows.Count -ne 1 -or $apk.Count -ne 1) { throw 'Expected one fresh Windows debug installer and one fresh Android debug APK. See the build output paths above.' }
        $assets = Join-Path $metadata.target_directory "release-workflow/$tag"
        New-Item -ItemType Directory -Path $assets -Force | Out-Null
        Copy-Item -LiteralPath $windows[0].FullName -Destination (Join-Path $assets "Gintee_${Version}_windows-debug-setup.exe") -Force
        Copy-Item -LiteralPath $apk[0].FullName -Destination (Join-Path $assets "gintee-$Version-android-debug.apk") -Force
        $upload = 'Upload only the debug .exe and .apk. Mark the GitHub release as a pre-release; do not set it as latest.'
    } else {
        $flag = if ($Type -eq 'patch') { 'bugfix' } else { 'feature' }
        & (Join-Path $PSScriptRoot 'release.ps1') -Version $Version -Channel production -Flag $flag -Title "Gintee $Version" -Description "Gintee $Type build for Windows and Android." -NotesFile $notesPath -BuildOnly -RequireAndroid
        $assets = Join-Path $metadata.target_directory "$windowsTarget/release/bundle/release-staging"
        $upload = 'Upload the Windows .exe, ARM64 .apk, both .sig files, and latest.json together. Set the release as latest only when ready to roll it out.'
    }
    Copy-Item -LiteralPath $notesPath -Destination $assets -Force
    Write-Host "`nBuild complete. Nothing published."
    Write-Host "1. Open the output folder: explorer.exe `"$assets`""
    Write-Host "2. Smoke-test both installers. Use $notesPath as the GitHub release description."
    Write-Host "3. After reviewing the tagged source, push the local tag: git push https://github.com/$slug.git refs/tags/$tag"
    Write-Host "4. Open https://github.com/$slug/releases/new and select $tag. $upload"
} finally {
    Pop-Location
}
