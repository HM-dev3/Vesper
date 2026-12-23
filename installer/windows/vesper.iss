#ifndef AppVersion
  #define AppVersion "1.1.0"
#endif

#define AppName "Vesper"
#define AppPublisher "Vesper"
#define AppExeName "vesper.exe"
#define SourceDir "..\..\app\build\windows\x64\runner\Release"

[Setup]
AppId={{9D3A7E41-5C2B-4F86-A1D0-6B8E2F4C9A57}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppCopyright=Copyright (C) 2026 Vesper
DefaultDirName={autopf}\Vesper
DefaultGroupName=Vesper
DisableProgramGroupPage=yes
OutputDir=..\..\dist\releases\v{#AppVersion}\windows
OutputBaseFilename=Vesper-Setup-{#AppVersion}-x64
SetupIconFile=..\..\app\windows\runner\resources\app_icon.ico
UninstallDisplayIcon={app}\vesper.ico
UninstallDisplayName={#AppName} {#AppVersion}
LicenseFile=..\..\LICENSE
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=admin
MinVersion=10.0
VersionInfoVersion={#AppVersion}.0
VersionInfoCompany={#AppPublisher}
VersionInfoProductName={#AppName}
VersionInfoProductVersion={#AppVersion}
VersionInfoDescription=Vesper VPN Setup

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional icons:"
Name: "startup"; Description: "Start Vesper when Windows starts"; GroupDescription: "Startup:"

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Excludes: "*.pdb,*.lib,*.exp"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "vesper.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "vesper_cleanup.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "vesper_install.ps1"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExeName}"; IconFilename: "{app}\vesper.ico"; AppUserModelID: "HMdev.Vesper.VPN"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; IconFilename: "{app}\vesper.ico"; Tasks: desktopicon; AppUserModelID: "HMdev.Vesper.VPN"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Vesper"; ValueData: """{app}\{#AppExeName}"""; Flags: uninsdeletevalue; Tasks: startup

[Run]
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\vesper_install.ps1"" -AppDir ""{app}"""; Flags: runhidden waituntilterminated; StatusMsg: "Adding Windows Defender Firewall allow rules..."
Filename: "{app}\{#AppExeName}"; Description: "Launch Vesper"; Flags: nowait postinstall skipifsilent runasoriginaluser

[UninstallRun]
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\vesper_cleanup.ps1"" -AppDir ""{app}"""; Flags: runhidden waituntilterminated; RunOnceId: "VesperCleanup"

[UninstallDelete]
Type: filesandordirs; Name: "{app}\tunnel"
Type: files; Name: "{localappdata}\Vesper\recovery.json"

[Code]
const
  SHCNE_ASSOCCHANGED = $08000000;
  SHCNF_IDLIST = $0000;

procedure SHChangeNotify(wEventId: Longint; uFlags: Cardinal; dwItem1, dwItem2: Longint);
  external 'SHChangeNotify@shell32.dll stdcall';

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, 0, 0);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then
    SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, 0, 0);
end;
