[CmdletBinding(SupportsShouldProcess)]
param(
    [string]$GameDirectory = 'E:\SteamLibrary\steamapps\common\Europa Universalis IV'
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'native_install_common.ps1')
$paths = Get-TauInstallPaths $GameDirectory
if (-not (Get-Item -LiteralPath $paths.Dll -Force -ErrorAction SilentlyContinue) -and
    -not (Get-Item -LiteralPath $paths.Ini -Force -ErrorAction SilentlyContinue)) {
    Write-Output 'TAU native bridge is already absent.'
    return
}
Get-TauInstallHash $paths | Out-Null
if (-not $PSCmdlet.ShouldProcess($GameDirectory, 'Uninstall winmm.dll and tau_native.ini')) { return }

$id = [Guid]::NewGuid().ToString('N')
$dllTemp = "$($paths.Dll).$id.tmp"
$iniTemp = "$($paths.Ini).$id.tmp"
[IO.File]::Move($paths.Dll, $dllTemp)
try {
    [IO.File]::Move($paths.Ini, $iniTemp)
} catch {
    [IO.File]::Move($dllTemp, $paths.Dll)
    throw
}
[IO.File]::Delete($dllTemp)
[IO.File]::Delete($iniTemp)
Write-Output "Uninstalled winmm.dll and tau_native.ini from $GameDirectory"
