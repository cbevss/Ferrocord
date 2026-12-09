; Ferrocord installer (Inno Setup 6).
; Build: iscc /DAppVersion=0.2.0 installer\ferrocord.iss
; Expects the release build at target\release\ferrocord.exe; writes dist\Ferrocord-Setup.exe.
;
; Installs for the current user only (no admin prompt), into
; %LOCALAPPDATA%\Programs\Ferrocord, so Ferrocord can update itself.
; The auto-updater runs this with /VERYSILENT; add /NORELAUNCH to not start
; Ferrocord afterwards.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{6F3C9B52-4E1A-4C7D-9B8E-3A2F1D0C5E71}
AppName=Ferrocord
AppVersion={#AppVersion}
AppVerName=Ferrocord {#AppVersion}
AppPublisher=Ferrocord
AppPublisherURL=https://github.com/cbevss/Ferrocord
AppSupportURL=https://github.com/cbevss/Ferrocord/issues
AppUpdatesURL=https://github.com/cbevss/Ferrocord/releases
VersionInfoVersion={#AppVersion}
VersionInfoProductName=Ferrocord
VersionInfoDescription=Ferrocord Setup
DefaultDirName={localappdata}\Programs\Ferrocord
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=Ferrocord-Setup
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\Ferrocord.exe
UninstallDisplayName=Ferrocord
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=force
RestartApplications=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "..\target\release\ferrocord.exe"; DestDir: "{app}"; DestName: "Ferrocord.exe"; Flags: ignoreversion

[Icons]
; The AppUserModelID matches the one Ferrocord sets on itself, so Windows
; search, the taskbar and pins all show "Ferrocord" with its icon.
Name: "{autoprograms}\Ferrocord"; Filename: "{app}\Ferrocord.exe"; AppUserModelID: "Ferrocord.Ferrocord"
Name: "{autodesktop}\Ferrocord"; Filename: "{app}\Ferrocord.exe"; AppUserModelID: "Ferrocord.Ferrocord"; Tasks: desktopicon

[Run]
Filename: "{app}\Ferrocord.exe"; Description: "Launch Ferrocord"; Flags: nowait postinstall skipifsilent
Filename: "{app}\Ferrocord.exe"; Flags: nowait; Check: RelaunchAfterSilentUpdate

[Code]
function RelaunchAfterSilentUpdate: Boolean;
var
  i: Integer;
begin
  Result := WizardSilent;
  for i := 1 to ParamCount do
    if CompareText(ParamStr(i), '/NORELAUNCH') = 0 then
      Result := False;
end;
