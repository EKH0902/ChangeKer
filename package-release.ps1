param(
    [string]$OutputDirectory = (Join-Path $PSScriptRoot 'dist')
)

$ErrorActionPreference = 'Stop'
$cargo = Get-Command cargo -ErrorAction Stop
$manifest = Join-Path $PSScriptRoot 'Cargo.toml'
$manifestText = Get-Content -LiteralPath $manifest -Raw
if ($manifestText -notmatch '(?m)^version\s*=\s*"([^"]+)"') {
    throw 'Could not read the Changeker version from Cargo.toml.'
}
$version = $Matches[1]

if ([string]::IsNullOrWhiteSpace($env:CARGO_TARGET_DIR)) {
    $env:CARGO_TARGET_DIR = Join-Path $PSScriptRoot 'target'
}

Push-Location $PSScriptRoot
try {
    & $cargo.Source test --locked
    if ($LASTEXITCODE -ne 0) { throw 'Changeker tests failed.' }

    & $cargo.Source build --locked --release
    if ($LASTEXITCODE -ne 0) { throw 'Changeker release build failed.' }
}
finally {
    Pop-Location
}

$binary = Join-Path $env:CARGO_TARGET_DIR 'release\changeker.exe'
if (-not (Test-Path -LiteralPath $binary -PathType Leaf)) {
    throw "Release executable not found: $binary"
}

$packageName = "Changeker-v$version-windows-x64"
New-Item -ItemType Directory -Force -Path $OutputDirectory | Out-Null
$archive = Join-Path $OutputDirectory ($packageName + '.zip')
if (Test-Path -LiteralPath $archive) {
    throw "Package already exists and will not be overwritten: $archive"
}
$stage = Join-Path $OutputDirectory ($packageName + '.staging-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $stage | Out-Null

try {
    Copy-Item -LiteralPath $binary -Destination (Join-Path $stage 'Changeker.exe')
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'Run Changeker.cmd') -Destination $stage
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'README.md') -Destination $stage
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'HowToUse.md') -Destination $stage
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'plan.md') -Destination $stage
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'Cargo.toml') -Destination $stage
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'Cargo.lock') -Destination $stage
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'Changeker.ps1') -Destination $stage
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'package-release.ps1') -Destination $stage
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'src') -Destination $stage -Recurse

    $licenseNote = @'
Changeker source license has not been selected yet.

The source is included for inspection and building. No additional permission
to modify, redistribute, or use the source is granted by this package.

Third-party dependency license information is available from the package
registry and the included Cargo.lock file. Check each dependency's terms
before redistributing modified or linked versions.
'@
    Set-Content -LiteralPath (Join-Path $stage 'SOURCE-LICENSE-NOT-SET.txt') -Value $licenseNote -Encoding UTF8

    Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $archive -CompressionLevel Optimal
    $hash = Get-FileHash -LiteralPath $archive -Algorithm SHA256
    Set-Content -LiteralPath ($archive + '.sha256') -Value ("{0}  {1}" -f $hash.Hash, [IO.Path]::GetFileName($archive)) -Encoding ASCII
}
finally {
    if (Test-Path -LiteralPath $stage) {
        Remove-Item -LiteralPath $stage -Recurse -Force
    }
}

Write-Output ("Package: {0}" -f $archive)
Write-Output ("SHA-256: {0}" -f $hash.Hash)
