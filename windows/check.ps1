# Installs Serenity, and checks that it opens without anything from this PC's Qt or mpv.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$setup = Start-Process "$root\target\serenity-rust-setup.exe" '/VERYSILENT', '/SUPPRESSMSGBOXES' -Wait -PassThru
if ($setup.ExitCode) { throw "The installer failed ($($setup.ExitCode))." }
$program = "$env:LOCALAPPDATA\Programs\serenity-rust\serenity-rust.exe"
$log = "$root\target\start.log"

# GitHub's machines have no graphics card, so this one draws without. It's Qt's own, and isn't in the installer.
$drawing = "$root\target\drawing"
if (-not (Test-Path "$drawing\opengl32sw.dll")) {
    $ProgressPreference = 'SilentlyContinue'
    New-Item $drawing -ItemType Directory -Force | Out-Null
    Invoke-WebRequest 'https://download.qt.io/development_releases/prebuilt/llvmpipe/windows/opengl32sw-64.7z' -OutFile "$drawing\drawing.7z"
    & 7z x "$drawing\drawing.7z" "-o$drawing" -y -bso0 -bsp0
}
$env:QT_OPENGL = 'software'

$env:PATH = "$env:SystemRoot\System32;$env:SystemRoot;$drawing"
$env:SERENITY_DATA = "$root\target\check"
$env:SERENITY_NO_KEYRING = $env:SERENITY_NO_SOUND = '1'
$env:QT_FORCE_STDERR_LOGGING = '1'
Start-Process $program -RedirectStandardError $log
Start-Sleep 15
# The launcher has opened the real one by now, and is gone.
$app = Get-Process serenity-rust -ErrorAction SilentlyContinue

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$size = [System.Windows.Forms.SystemInformation]::PrimaryMonitorSize
$picture = New-Object System.Drawing.Bitmap $size.Width, $size.Height
[System.Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $size)
$picture.Save("$root\target\start.png")

Get-Content $log
if (@($app).Count -ne 1 -or $app.Path -eq $program) { throw "Serenity isn't open: $($app.Path)" }
if (Select-String 'qrc:/', 'mpv', 'Failed' $log) { throw 'Something is wrong on the screens.' }
Stop-Process $app
