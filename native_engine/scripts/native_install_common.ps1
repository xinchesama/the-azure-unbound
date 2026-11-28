function Get-TauInstallPaths([string]$GameDirectory) {
    $directory = Get-Item -LiteralPath $GameDirectory -Force
    if (-not $directory.PSIsContainer -or ($directory.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Expected a real game directory: $GameDirectory"
    }
    if (-not (Test-Path -LiteralPath (Join-Path $directory.FullName 'eu4.exe') -PathType Leaf)) {
        throw "eu4.exe not found in: $($directory.FullName)"
    }
    if (Get-Process -Name 'eu4' -ErrorAction SilentlyContinue) {
        throw 'Close Europa Universalis IV before changing the native bridge.'
    }
    @{
        Dll = Join-Path $directory.FullName 'winmm.dll'
        Ini = Join-Path $directory.FullName 'tau_native.ini'
    }
}

function Get-TauInstallHash($Paths) {
    foreach ($path in @($Paths.Dll, $Paths.Ini)) {
        $file = Get-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
        if (-not $file -or $file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "Cannot establish install ownership: $path"
        }
    }
    $header = Get-Content -LiteralPath $Paths.Ini -TotalCount 1
    if ($header -cnotmatch '^; tau_native_install_sha256=([A-F0-9]{64})$') {
        throw 'tau_native.ini has no TAU install receipt.'
    }
    $recorded = $Matches[1]
    $actual = (Get-FileHash -LiteralPath $Paths.Dll -Algorithm SHA256).Hash
    if ($actual -cne $recorded) {
        throw 'winmm.dll does not match the TAU install receipt.'
    }
    $actual
}
