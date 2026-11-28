[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$vcvars = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat'
$target = 'C:\tau_target'
$dll = Join-Path $target 'release\winmm.dll'
if (-not (Test-Path -LiteralPath $vcvars -PathType Leaf)) {
    throw "VS 2022 x64 environment not found: $vcvars"
}

Push-Location -LiteralPath $root
try {
    # The workspace default is panic=abort. The bridge catches Rust panics at
    # its callback boundary, so ship this build with unwind enabled.
    $build = 'call "{0}" && set "CARGO_TARGET_DIR={1}" && set "CARGO_PROFILE_RELEASE_PANIC=unwind" && cargo build --release --workspace --offline --locked' -f $vcvars, $target
    & $env:ComSpec /d /c $build
    if ($LASTEXITCODE -ne 0) { throw "Release build failed ($LASTEXITCODE)" }

    $dump = 'call "{0}" >nul && dumpbin /nologo /exports "{1}"' -f $vcvars, $dll
    $report = @(& $env:ComSpec /d /c $dump)
    if ($LASTEXITCODE -ne 0) { throw "dumpbin failed ($LASTEXITCODE)" }

    $ref = Join-Path $root 'crates\tau_winmm\winmm_exports_ref.txt'
    $names = @(Get-Content -LiteralPath $ref | ForEach-Object { ($_ -split ';', 2)[0].Trim() } |
        Where-Object { $_ -and $_ -cne 'EXPORTS' })
    if ($names.Count -ne 180) { throw 'Expected exactly 180 names in the reference export list' }
    $exports = [Collections.Generic.Dictionary[string,int]]::new([StringComparer]::Ordinal)
    $unnamed = @()
    foreach ($line in $report) {
        if ($line -match '^\s+(\d+)\s+[0-9A-F]+\s+[0-9A-F]+\s+(\w+)(?:\s|$)') {
            $exports.Add($Matches[2], [int]$Matches[1])
        } elseif ($line -match '^\s+(\d+)\s+[0-9A-F]+\s+\[NONAME\]') {
            $unnamed += [int]$Matches[1]
        }
    }
    if ($exports.Count -ne $names.Count -or $unnamed.Count -ne 1 -or $unnamed[0] -ne 2) {
        throw "Unexpected export counts: $($exports.Count) named, $($unnamed.Count) unnamed"
    }
    for ($i = 0; $i -lt $names.Count; $i++) {
        $name = $names[$i]
        $ordinal = if ($name -ceq 'mciExecute') { 3 } elseif ($i -lt 29) { $i + 4 } else { $i + 3 }
        if (-not $exports.ContainsKey($name) -or $exports[$name] -ne $ordinal) {
            throw "Missing export or wrong ordinal: $name (expected @$ordinal)"
        }
    }

    $dist = Join-Path $root 'dist'
    [IO.Directory]::CreateDirectory($dist) | Out-Null
    $artifact = Join-Path $dist 'winmm.dll'
    Copy-Item -LiteralPath $dll -Destination $artifact -Force
    $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $artifact).Hash
    Write-Output "Verified all $($exports.Count) named WinMM exports and unnamed ordinal @2 with dumpbin."
    Write-Output "SHA-256 $hash  $artifact"
} finally {
    Pop-Location
}
