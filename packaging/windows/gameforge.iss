; Inno Setup script for the GameForge Windows installer.
;
; The release workflow compiles it after building GameForge:
;   iscc /DVersion=2.0.0 /DOutputName=gameforge-2.0.0-windows-x86_64-setup gameforge.iss
; It installs for the current user (no administrator rights needed), adds Start-menu
; shortcuts and an optional desktop shortcut, and registers an uninstaller.

#ifndef Version
  #define Version "0.0.0"
#endif
#ifndef OutputName
  #define OutputName "gameforge-setup"
#endif

[Setup]
; The AppId identifies GameForge to Windows across versions; never change it.
AppId={{1474779B-5211-43CF-BFA7-FB21479E7E75}
AppName=GameForge
AppVersion={#Version}
AppVerName=GameForge {#Version}
AppPublisher=Brandon Graeber
AppPublisherURL=https://github.com/Grubester2001/gameforge
AppSupportURL=https://github.com/Grubester2001/gameforge/issues
DefaultDirName={autopf}\GameForge
DefaultGroupName=GameForge
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename={#OutputName}
SetupIconFile=..\..\assets\icon.ico
UninstallDisplayIcon={app}\gameforge.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\..\target\release\gameforge.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\CHANGELOG.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE-MIT"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE-APACHE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\GameForge"; Filename: "{app}\gameforge.exe"
Name: "{group}\Uninstall GameForge"; Filename: "{uninstallexe}"
Name: "{autodesktop}\GameForge"; Filename: "{app}\gameforge.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\gameforge.exe"; Description: "{cm:LaunchProgram,GameForge}"; Flags: nowait postinstall skipifsilent
