# Puts mpv's library for Windows in target\mpv. It's the mpv project's own build, and the LGPL one, which only leaves out things like DVD menus.
# To move to a newer mpv, change both lines below. Get-FileHash on the new zip gives the second.
$ErrorActionPreference = 'Stop'
$version = '0.42.0'
$sha256 = '8e5f77430efc53ef175804ba6618527e3af0448a0dcabf04d3cc72659d1a6fce'

$folder = Join-Path (Split-Path $PSScriptRoot) 'target\mpv'
if (Test-Path $folder) { Remove-Item $folder -Recurse -Force }
New-Item $folder -ItemType Directory | Out-Null
$zip = Join-Path $folder 'mpv.zip'
$ProgressPreference = 'SilentlyContinue'
Invoke-WebRequest "https://github.com/mpv-player/mpv/releases/download/v$version/libmpv-v$version-x86_64-w64-mingw32-lgpl.zip" -OutFile $zip
if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $sha256) { throw "This isn't the mpv we expected, so it won't be used." }
Expand-Archive $zip $folder
Remove-Item $zip

# Microsoft's linker wants a list of what's in the library, in its own format.
$names = Get-ChildItem "$folder\include\mpv\*.h" | Select-String -Pattern '^MPV_EXPORT.*?\b(mpv_\w+)\(' | ForEach-Object { $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
Set-Content "$folder\mpv.def" (@('LIBRARY libmpv-2.dll', 'EXPORTS') + $names)
$studio = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -find 'VC\Tools\MSVC\*\bin\Hostx64\x64\lib.exe' | Select-Object -Last 1
& $studio /nologo "/def:$folder\mpv.def" /machine:x64 "/out:$folder\mpv.lib"
if ($LASTEXITCODE) { throw 'lib.exe failed.' }
Write-Host "mpv $version is ready, with $($names.Count) functions."
