; Installs what package.ps1 gathered, for one account and without an administrator. Version 1 keeps working beside it.
; Every version has a folder of its own, and the launcher opens the newest. Updates add a folder, so AppId and DefaultDirName can't change.
; iscc /DVersion=2.0.0 windows\installer.iss
[Setup]
AppId={{6F0C3B52-6C0E-4D0B-9B57-2B1C6E3D9A41}
AppName=Serenity (Rust)
AppVersion={#Version}
AppPublisher=ImSemaj
AppPublisherURL=https://github.com/ImSemaj/serenity
DefaultDirName={localappdata}\Programs\serenity-rust
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
SetupIconFile=..\app\icon.ico
UninstallDisplayIcon={app}\serenity-rust.exe
UninstallDisplayName=Serenity (Rust)
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\target
OutputBaseFilename=serenity-rust-setup

[InstallDelete]
; So that what's being installed is the newest, even when it's an older version than before.
Type: filesandordirs; Name: "{app}\2.*"

[UninstallDelete]
; Updates add folders that the installer doesn't know about.
Type: filesandordirs; Name: "{app}"

[Files]
Source: "..\target\serenity-rust\*"; DestDir: "{app}\{#Version}"; Flags: ignoreversion recursesubdirs
Source: "..\target\release\serenity-launcher.exe"; DestDir: "{app}"; DestName: "serenity-rust.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Serenity (Rust)"; Filename: "{app}\serenity-rust.exe"; AppUserModelID: "ImSemaj.SerenityRust"

[Run]
Filename: "{app}\serenity-rust.exe"; Description: "Open Serenity"; Flags: nowait postinstall skipifsilent
