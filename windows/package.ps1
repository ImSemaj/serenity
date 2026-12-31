# Gathers the built app and everything it needs in target\serenity-rust, so it runs on a PC without Qt or mpv.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$out = Join-Path $root 'target\serenity-rust'
if (Test-Path $out) { Remove-Item $out -Recurse -Force }
New-Item "$out\licenses" -ItemType Directory | Out-Null

$qmake = if ($env:QMAKE) { $env:QMAKE } else { 'qmake6' }
$qt = & $qmake -query QT_INSTALL_BINS
Copy-Item "$root\target\release\serenity.exe" "$out\serenity-rust.exe"
Copy-Item "$root\target\mpv\libmpv-2.dll" $out
# Everything is drawn with OpenGL, so what Direct3D would need can stay out.
& "$qt\windeployqt.exe" --release --qmldir "$root\app\qml" --no-translations --no-compiler-runtime --no-system-d3d-compiler --no-system-dxc-compiler "$out\serenity-rust.exe"
if ($LASTEXITCODE) { throw 'windeployqt failed.' }
# It also brings along debugging tools, and every look for buttons that Serenity doesn't use.
Remove-Item "$out\qmltooling" -Recurse
Get-ChildItem "$out\qml\QtQuick\Controls" -Directory -Exclude Basic, impl | Remove-Item -Recurse
# Microsoft's runtime, next to the app, because installing it for the whole PC needs an administrator.
$runtime = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -find 'VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT\*.dll'
if (-not $runtime) { throw 'The Visual C++ runtime is missing.' }
$runtime | Copy-Item -Destination $out

Copy-Item "$root\LICENSE" "$out\licenses\Serenity.txt"
& python "$root\licenses.py" "$out\licenses\Rust libraries.txt"
if ($LASTEXITCODE) { throw 'The licenses of the Rust libraries are missing.' }
Copy-Item "$root\app\assets\fonts\OFL.txt" "$out\licenses\Albert Sans.txt"
Copy-Item "$root\target\mpv\LICENSE.LGPL" "$out\licenses\LGPL-2.1.txt"
Copy-Item "$root\windows\LGPL-3.txt", "$root\windows\GPL-3.txt", "$root\windows\README.txt" "$out\licenses"
'{0:N0} MB in {1} files' -f ((Get-ChildItem $out -Recurse -File | Measure-Object Length -Sum).Sum / 1MB), (Get-ChildItem $out -Recurse -File).Count
