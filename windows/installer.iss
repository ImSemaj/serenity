; Installs what package.ps1 gathered, for one account and without an administrator. Version 1 keeps working beside it.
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
; Parts of an older Qt shouldn't stay behind next to a newer one.
Type: files; Name: "{app}\Qt6*.dll"
Type: filesandordirs; Name: "{app}\qml"

[Files]
Source: "..\target\serenity-rust\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\Serenity (Rust)"; Filename: "{app}\serenity-rust.exe"; AppUserModelID: "ImSemaj.SerenityRust"

[Run]
Filename: "{app}\serenity-rust.exe"; Description: "Open Serenity"; Flags: nowait postinstall skipifsilent
