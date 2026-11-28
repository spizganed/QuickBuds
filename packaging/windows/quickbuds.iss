; QuickBuds for Windows: a per-user installer (Inno Setup 6). It needs no administrator rights.
; The Build workflow compiles it on a Windows runner:
;   iscc /DAppVersion=<version> /DSourceExe=<path to quickbuds.exe> /DOutDir=<folder> packaging\windows\quickbuds.iss
; Output: QuickBuds<version>-windows-x64-setup.exe. The app updater runs it with /VERYSILENT (desktop-tauri/src/update.rs).

#ifndef AppVersion
  #error Give the version with /DAppVersion=<version>
#endif
#ifndef SourceExe
  #error Give the program with /DSourceExe=<path to quickbuds.exe>
#endif
#ifndef OutDir
  #define OutDir "."
#endif

[Setup]
; The AppId stays the same in every version: the installer then updates the installed copy.
AppId={{6C1E3E2B-4F5A-4C8E-9B57-2E0B4A3F51D7}
AppName=QuickBuds
AppVersion={#AppVersion}
AppPublisher=spizganed
AppPublisherURL=https://github.com/spizganed/QuickBuds
AppSupportURL=https://github.com/spizganed/QuickBuds/issues
AppUpdatesURL=https://github.com/spizganed/QuickBuds/releases/latest
DefaultDirName={localappdata}\Programs\QuickBuds
DisableDirPage=yes
DefaultGroupName=QuickBuds
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir={#OutDir}
OutputBaseFilename=QuickBuds{#AppVersion}-windows-x64-setup
SetupIconFile=..\..\desktop-tauri\icons\icon.ico
UninstallDisplayIcon={app}\quickbuds.exe
UninstallDisplayName=QuickBuds
LicenseFile=..\..\LICENSE
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; The running app holds quickbuds.exe: the installer closes it first.
CloseApplications=force
RestartApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "quickbuds.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\QuickBuds"; Filename: "{app}\quickbuds.exe"
Name: "{autodesktop}\QuickBuds"; Filename: "{app}\quickbuds.exe"; Tasks: desktopicon

[Run]
; An install by hand offers to start the app. An update by the app (silent) starts the new version at once.
Filename: "{app}\quickbuds.exe"; Description: "{cm:LaunchProgram,QuickBuds}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\quickbuds.exe"; Parameters: "--after-update"; Flags: nowait postinstall skipifnotsilent

[UninstallRun]
; Settings › Start with Windows writes this value (desktop-tauri/src/app.rs). The uninstaller removes it.
Filename: "{sys}\reg.exe"; Parameters: "delete HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v QuickBuds /f"; Flags: runhidden; RunOnceId: "QuickBudsAutostart"
