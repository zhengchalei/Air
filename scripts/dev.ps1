# Run cargo with the MSVC C++ linker and Windows SDK on PATH.
# Usage: .\scripts\dev.ps1 build -p air-app
#        .\scripts\dev.ps1 run -p air-app -- --theme paper
#        .\scripts\dev.ps1 test -p air-lcu
# (Uses $args instead of a param block so cargo flags like -p are not parsed as PowerShell parameters.)
$ErrorActionPreference = 'Stop'
$CargoArgs = @($args)
$repo = Split-Path -Parent $PSScriptRoot
$vcvars = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat'
if (-not (Test-Path $vcvars)) {
    throw "vcvars64.bat not found at $vcvars. Install the 'Desktop development with C++' workload in Visual Studio Build Tools."
}

# Import the environment vcvars64 sets, without leaving cmd.exe.
$envLines = & "$env:SystemRoot\System32\cmd.exe" /c """$vcvars"" >nul && set" 2>$null
foreach ($line in $envLines) {
    if ($line -match '^([^=]+)=(.*)$') {
        Set-Item -Path "Env:$($matches[1])" -Value $matches[2]
    }
}

# Some Build Tools installs do not register the Windows SDK with vcvars; add it explicitly.
$sdkRoot = 'C:\Program Files (x86)\Windows Kits\10'
$sdkVer = Get-ChildItem "$sdkRoot\Lib" -Directory -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -match '^10\.' } |
    Sort-Object Name -Descending |
    Select-Object -First 1
if ($sdkVer) {
    $v = $sdkVer.Name
    if ($env:LIB -notmatch 'Windows Kits') {
        $env:LIB = "$env:LIB;$sdkRoot\Lib\$v\um\x64;$sdkRoot\Lib\$v\ucrt\x64"
        $env:INCLUDE = "$env:INCLUDE;$sdkRoot\Include\$v\um;$sdkRoot\Include\$v\ucrt;$sdkRoot\Include\$v\shared"
    }
}

$cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
if (-not (Test-Path $cargo)) {
    $cargo = 'cargo'
}
Push-Location $repo
try {
    & $cargo @CargoArgs
    exit $LASTEXITCODE
} finally {
    Pop-Location
}
