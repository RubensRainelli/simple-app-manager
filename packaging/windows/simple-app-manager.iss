; Personal and Educational Free License (PEF License / PEFL)
; Version 1.0 - 2026-05-26
; Copyright (c) 2026 Rubens Rainelli
;
; Inno Setup 6 script for Simple App Manager (Windows x86_64).

#ifndef AppVersion
  #define AppVersion "0.3.1"
#endif

[Setup]
AppId={{B7F4D8C2-9A3E-4F1D-8E6A-3C2D5F9B7A1E}}
AppName=Simple App Manager
AppVersion={#AppVersion}
AppVerName=Simple App Manager {#AppVersion}
AppPublisher=Rubens Rainelli
AppPublisherURL=https://github.com/RubensRainelli/simple-app-manager
AppSupportURL=https://github.com/RubensRainelli/simple-app-manager/issues
AppUpdatesURL=https://github.com/RubensRainelli/simple-app-manager/releases
DefaultDirName={autopf}\Simple App Manager
DefaultGroupName=Simple App Manager
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog commandline
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern
Compression=lzma2/ultra64
SolidCompression=yes
SetupIconFile=..\..\assets\simple-app-manager.ico
UninstallDisplayIcon={app}\simple-app-manager.exe
UninstallDisplayName=Simple App Manager
LicenseFile=..\..\LICENSE
CloseApplications=yes
RestartApplications=no
OutputDir=..\..\dist
OutputBaseFilename=SimpleAppManager-windows-x86_64-setup

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "italian"; MessagesFile: "compiler:Languages\Italian.isl"

[CustomMessages]
english.AdditionalIconsGroup=Additional shortcuts:
english.CreateDesktopIcon=Create a &desktop shortcut
english.StartupGroup=Startup:
english.AutoStartOnLogin=Start Simple App Manager automatically when signing in to Windows
english.LaunchProgram=Launch %1

italian.AdditionalIconsGroup=Collegamenti aggiuntivi:
italian.CreateDesktopIcon=Crea un'icona sul &desktop
italian.StartupGroup=Avvio automatico:
italian.AutoStartOnLogin=Avvia Simple App Manager automaticamente all'accesso a Windows
italian.LaunchProgram=Avvia %1

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIconsGroup}"; Flags: unchecked
Name: "autostart"; Description: "{cm:AutoStartOnLogin}"; GroupDescription: "{cm:StartupGroup}"; Flags: unchecked

[Files]
Source: "..\..\target\release\simple-app-manager.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE.it"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\NOTICE.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\NOTICE_IT.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\PRIVACY.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Simple App Manager"; Filename: "{app}\simple-app-manager.exe"
Name: "{autodesktop}\Simple App Manager"; Filename: "{app}\simple-app-manager.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "SimpleAppManager"; ValueData: """{app}\simple-app-manager.exe"""; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\simple-app-manager.exe"; Description: "{cm:LaunchProgram,Simple App Manager}"; Flags: nowait postinstall skipifsilent
