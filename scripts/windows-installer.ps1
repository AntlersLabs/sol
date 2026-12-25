# Builds the Sol Windows installer and prepares/uses the SignPath signing requests.
#
# Modes:
#   unsigned        compile installer\sol.iss once (no code signing; the default releases today)
#   prepare-signing first compile with SignedUninstaller mode: Inno Setup writes the unsigned
#                   uninstaller engine (uninst-*.e32/.e64) to signpath\uninstaller and stops.
#                   Stages Sol.exe + Uninstaller.exe in signpath\request for SignPath.
#   finish-signing  waits for signpath\signed-binaries (signed Sol.exe + Uninstaller.exe), puts
#                   them back, compiles the installer again so the signed engine is embedded
#                   (signing Setup's temporary self-copies and the installed uninstaller too),
#                   and stages the unsigned setup as signpath\setup-request\Setup.exe.
#   install-setup   copies the signed installer from signpath\signed-setup to dist.
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('unsigned', 'prepare-signing', 'finish-signing', 'install-setup')]
    [string]$Mode
)

$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

function Get-Version {
    (Get-Content Cargo.toml | Select-String '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches.Groups[1].Value
}

function Find-Iscc {
    $candidates = @(
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "${env:ProgramFiles}\Inno Setup 6\ISCC.exe",
        "${env:ProgramFiles(x86)}\Inno Setup 7\ISCC.exe",
        "${env:ProgramFiles}\Inno Setup 7\ISCC.exe"
    )
    $iscc = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $iscc) {
        choco install innosetup -y --no-progress
        $iscc = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
    }
    if (-not $iscc) {
        $iscc = (Get-Command iscc.exe -ErrorAction SilentlyContinue).Source
    }
    if (-not $iscc) { throw 'Inno Setup compiler (ISCC.exe) was not found' }
    return $iscc
}

function Assert-Signed([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { throw "Missing signed file $Path" }
    $sig = Get-AuthenticodeSignature -LiteralPath $Path
    if ($sig.Status -ne 'Valid') { throw "$Path failed Authenticode verification: $($sig.Status)" }
    if (-not $sig.SignerCertificate) { throw "$Path has no signer certificate" }
    Write-Host "$Path signed by $($sig.SignerCertificate.Subject)"
}

function Get-Engine {
    $engines = @(Get-ChildItem -Path 'signpath\uninstaller' -File -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -like 'uninst-*.e32' -or $_.Name -like 'uninst-*.e64' })
    if ($engines.Count -ne 1) {
        throw "Expected one Inno Setup engine (uninst-*.e32/.e64) in signpath\uninstaller, found $($engines.Count)"
    }
    return $engines[0]
}

$version = Get-Version
$setup = "dist\Sol-$version-Windows-x64-Setup.exe"
$iscc = Find-Iscc

switch ($Mode) {
    'unsigned' {
        & $iscc 'installer\sol.iss' "/DAppVersion=$version"
        if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed with exit code $LASTEXITCODE" }
        if (-not (Test-Path $setup)) { throw "Expected installer $setup was not created" }
        Get-Item $setup | Format-Table Name, Length
    }
    'prepare-signing' {
        $root = (Get-Location).Path
        $uninstallerDir = Join-Path $root 'signpath\uninstaller'
        $requestDir = Join-Path $root 'signpath\request'
        foreach ($dir in @($uninstallerDir, $requestDir, (Join-Path $root 'signpath\signed-binaries'))) {
            if (Test-Path $dir) { Remove-Item -LiteralPath $dir -Recurse -Force }
        }
        New-Item -ItemType Directory -Force $uninstallerDir, $requestDir | Out-Null
        # With SignedUninstaller=yes and no SignTool, Inno Setup writes the unsigned engine here
        # and stops, asking for it to be signed externally.
        $eap = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        $log = & $iscc 'installer\sol.iss' "/DAppVersion=$version" "/DUninstallerDir=$uninstallerDir" 2>&1
        $ErrorActionPreference = $eap
        $log | ForEach-Object { Write-Host $_ }
        $engine = Get-Engine
        Write-Host "Inno Setup engine to sign: $($engine.Name)"
        Copy-Item 'target\release\sol.exe' (Join-Path $requestDir 'Sol.exe') -Force
        Copy-Item $engine.FullName (Join-Path $requestDir 'Uninstaller.exe') -Force
        Get-ChildItem $requestDir | Format-Table Name, Length
    }
    'finish-signing' {
        $root = (Get-Location).Path
        $signedDir = Join-Path $root 'signpath\signed-binaries'
        $signedSol = Join-Path $signedDir 'Sol.exe'
        $signedEngine = Join-Path $signedDir 'Uninstaller.exe'
        Assert-Signed $signedSol
        Assert-Signed $signedEngine
        Copy-Item $signedSol 'target\release\sol.exe' -Force
        $engine = Get-Engine
        Copy-Item $signedEngine $engine.FullName -Force
        Assert-Signed $engine.FullName
        $uninstallerDir = Join-Path $root 'signpath\uninstaller'
        & $iscc 'installer\sol.iss' "/DAppVersion=$version" "/DUninstallerDir=$uninstallerDir"
        if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed with exit code $LASTEXITCODE" }
        if (-not (Test-Path $setup)) { throw "Expected installer $setup was not created" }
        $setupRequest = Join-Path $root 'signpath\setup-request'
        if (Test-Path $setupRequest) { Remove-Item -LiteralPath $setupRequest -Recurse -Force }
        New-Item -ItemType Directory -Force $setupRequest | Out-Null
        Copy-Item $setup (Join-Path $setupRequest 'Setup.exe') -Force
        Get-ChildItem $setupRequest | Format-Table Name, Length
    }
    'install-setup' {
        $signedSetup = Join-Path (Get-Location).Path 'signpath\signed-setup\Setup.exe'
        Assert-Signed $signedSetup
        Copy-Item $signedSetup $setup -Force
        Assert-Signed $setup
        Get-Item $setup | Format-Table Name, Length
    }
}
