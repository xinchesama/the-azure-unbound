[CmdletBinding(SupportsShouldProcess)]
param(
    [string]$GameDirectory = 'E:\SteamLibrary\steamapps\common\Europa Universalis IV'
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'native_install_common.ps1')
$paths = Get-TauInstallPaths $GameDirectory
$source = Join-Path (Split-Path -Parent $PSScriptRoot) 'dist\winmm.dll'
$hash = (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash
if ((Get-Item -LiteralPath $paths.Dll -Force -ErrorAction SilentlyContinue) -or
    (Get-Item -LiteralPath $paths.Ini -Force -ErrorAction SilentlyContinue)) {
    if ((Get-TauInstallHash $paths) -ceq $hash) {
        Write-Output 'This TAU build is already installed.'
        return
    }
    throw 'A different TAU build is installed. Uninstall it before replacing it.'
}
if (-not $PSCmdlet.ShouldProcess($GameDirectory, 'Install winmm.dll and tau_native.ini')) { return }

$id = [Guid]::NewGuid().ToString('N')
$dllTemp = "$($paths.Dll).$id.tmp"
$iniTemp = "$($paths.Ini).$id.tmp"
$iniMoved = $false
try {
    [IO.File]::Copy($source, $dllTemp, $false)
    if ((Get-FileHash -LiteralPath $dllTemp -Algorithm SHA256).Hash -cne $hash) {
        throw 'Staged DLL failed SHA-256 verification.'
    }
    [IO.File]::WriteAllLines($iniTemp, [string[]]@(
        "; tau_native_install_sha256=$hash",
        '[tau_native]', 'enabled=1', 'mode=mt', 'log_perf=1',
        'write_gameplay_feedback=1', 'lazy_ui_projection=1',
        "state_dir=$(Join-Path $GameDirectory 'tau_state')"
    ))
    [IO.File]::Move($iniTemp, $paths.Ini)
    $iniMoved = $true
    [IO.File]::Move($dllTemp, $paths.Dll)
} catch {
    if ($iniMoved) { [IO.File]::Delete($paths.Ini) }
    throw
} finally {
    [IO.File]::Delete($dllTemp)
    [IO.File]::Delete($iniTemp)
}
Write-Output "Installed winmm.dll and tau_native.ini in $GameDirectory"
