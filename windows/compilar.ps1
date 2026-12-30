# Compila la versión de Windows y deja el instalador en windows\salida.
# Necesita Rust, Blood 0.0.26, Clang 16 o posterior y Visual Studio Build Tools.
$ErrorActionPreference = 'Stop'
function Invoke-Paso([string]$Dir, [string]$Exe, [string[]]$Arg) {
    Push-Location (Join-Path $PSScriptRoot $Dir)
    try { & $Exe @Arg; if ($LASTEXITCODE) { throw "$Exe $Arg terminó con error $LASTEXITCODE" } } finally { Pop-Location }
}
# Todas las partes deben llevar la misma versión que la app de Linux.
$v = @('..\Cargo.toml', 'nucleo\Cargo.toml', 'instalador\Cargo.toml', 'interfaz\package.blood') | ForEach-Object {
    [regex]::Match((Get-Content -Raw (Join-Path $PSScriptRoot $_)), '(?m)^\s*version\s*[=:]\s*"([^"]+)"').Groups[1].Value
} | Select-Object -Unique
if (@($v).Count -ne 1) { throw "Las versiones no coinciden: $v" }

Invoke-Paso nucleo cargo @('test', '--release', '--locked')
Invoke-Paso nucleo cargo @('build', '--release', '--locked')
New-Item -ItemType Directory -Force "$PSScriptRoot\interfaz\lib", "$PSScriptRoot\salida" | Out-Null
Copy-Item "$PSScriptRoot\nucleo\target\release\atk_r6_nucleo.dll*" "$PSScriptRoot\interfaz\lib"
Invoke-Paso interfaz blood @('check')
Invoke-Paso interfaz blood @('test')
Invoke-Paso interfaz blood @('build', 'atkr6.main', '-o', 'AtkR6.exe')
Copy-Item "$PSScriptRoot\interfaz\lib\atk_r6_nucleo.dll" "$PSScriptRoot\interfaz"
Invoke-Paso instalador cargo @('build', '--release', '--locked')
Copy-Item "$PSScriptRoot\instalador\target\release\AtkR6-windows-x86_64.exe" "$PSScriptRoot\salida"
Get-Item "$PSScriptRoot\salida\*" | Select-Object Name, Length
