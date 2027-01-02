# Puts Qt's own build for Microsoft's compiler in target\qt. To move to a newer Qt, change the version.
$ErrorActionPreference = 'Stop'
$version = '6.12.1'

$folder = Join-Path (Split-Path $PSScriptRoot) 'target\qt'
if (Test-Path $folder) { Remove-Item $folder -Recurse -Force }
New-Item $folder -ItemType Directory | Out-Null
$ProgressPreference = 'SilentlyContinue'
$short = $version -replace '\.'
$place = "https://download.qt.io/online/qtsdkrepository/windows_x86/desktop/qt6_$short/qt6_${short}_msvc2022_64"
$list = [xml](Invoke-WebRequest "$place/Updates.xml" -UseBasicParsing).Content
$package = $list.Updates.PackageUpdate | Where-Object Name -eq "qt.qt6.$short.win64_msvc2022_64"
if (-not $package) { throw "Qt $version isn't there. These are: $($list.Updates.PackageUpdate.Name -join ', ')" }
foreach ($archive in $package.DownloadableArchives -split ',\s*' -match '^(qtbase|qtdeclarative|qtsvg|qttools|opengl32sw)') {
    $address = "$place/$($package.Name)/$($package.Version)$archive"
    $file = Join-Path $folder $archive
    Invoke-WebRequest $address -OutFile $file -UseBasicParsing
    # Straight from Qt, because the file itself can come from a mirror.
    $sum = (Invoke-RestMethod "$address.sha256" -UseBasicParsing).Trim().Split()[0]
    if ((Get-FileHash $file -Algorithm SHA256).Hash -ne $sum) { throw "$archive was damaged on the way here." }
    & 7z x $file "-o$folder" -y -bso0 -bsp0
    if ($LASTEXITCODE) { throw "$archive couldn't be unpacked." }
    Remove-Item $file
}
$qmake = Get-ChildItem $folder -Recurse -Filter qmake.exe | Select-Object -First 1
if (-not $qmake) { throw "There's no qmake in what Qt $version came with." }
Write-Host "Qt $version is ready. Set QMAKE to $($qmake.FullName)"
if ($env:GITHUB_ENV) { "QMAKE=$($qmake.FullName)" >> $env:GITHUB_ENV }
