; Mirage v1.0.1 — Minimalist Windows Installer (Inno Setup 6)
; Builds clean per-user installer from isolated staging dir (zero personal data).

#ifndef AppVersion
  #define AppVersion "1.0.1"
#endif
#ifndef StagingDir
  #define StagingDir "..\dist_release\installer_staging\Mirage"
#endif
#ifndef OutputDir
  #define OutputDir "..\dist_release"
#endif

[Setup]
AppId={{8D6B2A4E-7F93-4C5E-A2E1-9E4A1C3F2D01}
AppName=Mirage
AppVersion={#AppVersion}
AppVerName=Mirage {#AppVersion}
AppPublisher=Mirage Contributors
DefaultDirName={localappdata}\Mirage
DefaultGroupName=Mirage
DisableProgramGroupPage=yes
DisableDirPage=no
DisableReadyPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=Mirage_Setup_{#AppVersion}
SetupIconFile=..\apps\tg-ui\src-tauri\icons\icon.ico
UninstallDisplayIcon={app}\Mirage.exe
UninstallDisplayName=Mirage
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#StagingDir}\Mirage.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StagingDir}\tg-daemon.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StagingDir}\.env.example"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StagingDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StagingDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StagingDir}\README_LAUNCH.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StagingDir}\my_icons\*.png"; DestDir: "{app}\my_icons"; Flags: ignoreversion skipifsourcedoesntexist

[Icons]
Name: "{autoprograms}\Mirage"; Filename: "{app}\Mirage.exe"
Name: "{autodesktop}\Mirage"; Filename: "{app}\Mirage.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\Mirage.exe"; Description: "{cm:LaunchProgram,Mirage}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\mirage_crash.log"
Type: files; Name: "{app}\scroll_diag.log"
Type: files; Name: "{app}\call_diag.log"

[Code]
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM Mirage.exe /IM tg-daemon.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Sleep(300);
  Result := '';
end;

function InitializeUninstall(): Boolean;
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM Mirage.exe /IM tg-daemon.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Sleep(300);
  Result := True;
end;
