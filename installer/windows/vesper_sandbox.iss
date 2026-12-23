#ifndef AppVersion
  #define AppVersion "1.0.0"
#endif

#define AppName "Vesper Sandbox"
#define AppExeName "vesper.exe"
#define SourceDir "..\..\app\build\windows\x64\runner\Release"

[Setup]
AppId={{0B9E1C74-2D6A-4B3F-8A51-7F3D9C2E5A11}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=Vesper
DefaultDirName={localappdata}\VesperSandbox
DefaultGroupName=Vesper Sandbox
DisableProgramGroupPage=yes
DisableDirPage=yes
OutputDir=..\..\dist\windows\sandbox
OutputBaseFilename=Vesper-Sandbox-x64
SetupIconFile=..\..\app\windows\runner\resources\app_icon.ico
UninstallDisplayIcon={app}\{#AppExeName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
MinVersion=10.0
VersionInfoVersion={#AppVersion}.0

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Excludes: "*.pdb,*.lib,*.exp"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "vesper_cleanup.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "vesper_install.ps1"; DestDir: "{app}"; Flags: ignoreversion

[UninstallRun]
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\vesper_cleanup.ps1"" -AppDir ""{app}"""; Flags: runhidden waituntilterminated; RunOnceId: "VesperSandboxCleanup"

[UninstallDelete]
Type: filesandordirs; Name: "{app}\tunnel"
Type: filesandordirs; Name: "{app}\data"
