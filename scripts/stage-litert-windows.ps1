# Stage the Windows x64 CPU-only LiteRT-LM native runtime; Python is not used.
$ErrorActionPreference = 'Stop'
$destination = Join-Path $PSScriptRoot '../src-tauri/native/litert'
$wheelUrl = 'https://files.pythonhosted.org/packages/24/5d/24b50a599dd4e3eda6417bcbfce7484daa8f82aeb84472bbb014c05e9f34/litert_lm_api-0.20.1-py3-none-win_amd64.whl'
$wheelSha256 = 'BEAC943E792079065ECED3E6852A3BCC9DCB66503E2C98CC4F62E53A3BD73ACF'
$licenseUrl = 'https://raw.githubusercontent.com/google-ai-edge/LiteRT-LM/v0.20.1/LICENSE'
$licenseSha256 = 'C71D239DF91726FC519C6EB72D318EC65820627232B2F796219E87DCF35D0AB4'
# Cache only bytes matching the pinned binary inside the verified wheel.
$dllSha256 = 'DC747203DE1E2413817719945B028BF82C05D31D6FCF0982F3855C3766C8A6C9'
function Test-Hash($file, $sha) {
    (Test-Path -LiteralPath $file -PathType Leaf) -and ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -eq $sha)
}
$dll = Join-Path $destination 'litert-lm.dll'
$license = Join-Path $destination 'LICENSE-LiteRT-LM.txt'
if ((Test-Hash $dll $dllSha256) -and (Test-Hash $license $licenseSha256)) { exit 0 }
$work = Join-Path ([System.IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null
try {
    $wheel = Join-Path $work 'runtime.whl'
    Invoke-WebRequest -UseBasicParsing -Uri $wheelUrl -OutFile $wheel
    if (-not (Test-Hash $wheel $wheelSha256)) { throw 'LiteRT-LM wheel checksum mismatch.' }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [System.IO.Compression.ZipFile]::OpenRead($wheel)
    try {
        $entry = $archive.GetEntry('litert_lm/litert-lm.dll')
        if ($null -eq $entry) { throw 'Pinned wheel does not contain the LiteRT-LM DLL.' }
        [System.IO.Compression.ZipFileExtensions]::ExtractToFile($entry, (Join-Path $work 'litert-lm.dll'))
    } finally { $archive.Dispose() }
    if (-not (Test-Hash (Join-Path $work 'litert-lm.dll') $dllSha256)) { throw 'LiteRT-LM DLL checksum mismatch.' }
    Invoke-WebRequest -UseBasicParsing -Uri $licenseUrl -OutFile (Join-Path $work 'LICENSE-LiteRT-LM.txt')
    if (-not (Test-Hash (Join-Path $work 'LICENSE-LiteRT-LM.txt') $licenseSha256)) { throw 'LiteRT-LM license checksum mismatch.' }
    New-Item -ItemType Directory -Force -Path $destination | Out-Null
    Copy-Item -LiteralPath (Join-Path $work 'litert-lm.dll') -Destination $dll -Force
    Copy-Item -LiteralPath (Join-Path $work 'LICENSE-LiteRT-LM.txt') -Destination $license -Force
} finally { Remove-Item -LiteralPath $work -Recurse -Force }
