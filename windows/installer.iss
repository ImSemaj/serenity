; Installs what package.ps1 gathered, for one account and without an administrator.
; Every version has a folder of its own, and the launcher opens the newest. Updates add a folder, so AppId and DefaultDirName can't change.
; The files are called serenity-rust, because copies that are already installed look for that name when they update.
; iscc /DVersion=2.0.0 windows\installer.iss
[Setup]
AppId={{6F0C3B52-6C0E-4D0B-9B57-2B1C6E3D9A41}
AppName=Serenity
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
UninstallDisplayName=Serenity
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\target
OutputBaseFilename=serenity-rust-setup

[InstallDelete]
; The name before 2.0.0.
Type: files; Name: "{autoprograms}\Serenity (Rust).lnk"

[UninstallDelete]
; Updates add folders that the installer doesn't know about.
Type: filesandordirs; Name: "{app}"

[Files]
Source: "..\target\serenity-rust\*"; DestDir: "{app}\new-setup"; Flags: ignoreversion recursesubdirs
Source: "..\target\release\serenity-launcher.exe"; DestDir: "{app}"; DestName: "serenity-rust.exe"; Flags: ignoreversion
; The launcher needs this part of Microsoft's runtime too, and doesn't look for it in the other folder.
Source: "..\target\serenity-rust\vcruntime140.dll"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Serenity"; Filename: "{app}\serenity-rust.exe"; AppUserModelID: "ImSemaj.SerenityRust"

[Run]
Filename: "{app}\serenity-rust.exe"; Description: "Open Serenity"; Flags: nowait postinstall skipifsilent

[Code]
// Nobody can write to a program that's open.
function IsOpen(Folder: String): Boolean;
begin
  Result := False;
  if FileExists(Folder + '\serenity-rust.exe') then
    try
      TFileStream.Create(Folder + '\serenity-rust.exe', fmOpenReadWrite or fmShareDenyNone).Free;
    except
      Result := True;
    end;
end;

// Moves a version aside before deleting it, so the launcher never finds a part of one. All of one that's open stays.
procedure Forget(Folder: String);
var
  Aside: String;
begin
  if IsOpen(Folder) then exit;
  Aside := ExpandConstant('{app}\old-setup');
  DelTree(Aside, True, True, True);
  if RenameFile(Folder, Aside) then DelTree(Aside, True, True, True);
end;

// The launcher doesn't look at new-setup, so a version only counts once it's complete. The others go after that.
procedure CurStepChanged(Step: TSetupStep);
var
  New, Place: String;
  Tries: Integer;
  Found: TFindRec;
begin
  if Step <> ssPostInstall then exit;
  New := ExpandConstant('{app}\new-setup');
  Place := ExpandConstant('{app}\{#Version}');
  if DirExists(Place) then Forget(Place);
  // Virus scanners look at new files, and hold on to them for a moment.
  Tries := 0;
  while not DirExists(Place) and not RenameFile(New, Place) and (Tries < 50) do begin
    Sleep(100);
    Tries := Tries + 1;
  end;
  if not DirExists(Place) then RaiseException('Serenity could not be put in place. Run this again.');
  // Still there when this same version is open, and then there's nothing to replace.
  DelTree(New, True, True, True);
  if FindFirst(ExpandConstant('{app}\2.*'), Found) then begin
    repeat
      if (Found.Attributes and FILE_ATTRIBUTE_DIRECTORY <> 0) and (CompareText(Found.Name, '{#Version}') <> 0) then Forget(ExpandConstant('{app}\') + Found.Name);
    until not FindNext(Found);
    FindClose(Found);
  end;
end;
