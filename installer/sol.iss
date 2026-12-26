; Inno Setup installer for Sol on Windows.
; Built by CI with: ISCC.exe installer\sol.iss /DAppVersion=<version>
; Produces dist\Sol-<version>-Windows-x64-Setup.exe with a Start Menu shortcut (searchable in
; Windows Search), an optional desktop shortcut and an uninstaller.

#ifndef AppVersion
  #define AppVersion "0.6.1"
#endif

[Setup]
AppId={{6F2E8B71-5C4A-4B7E-9C2D-3A1F0D9B7E64}
AppName=Sol
AppVersion={#AppVersion}
AppVerName=Sol {#AppVersion}
AppPublisher=AntlersLabs
AppPublisherURL=https://github.com/AntlersLabs/sol
AppSupportURL=https://github.com/AntlersLabs/sol/issues
AppUpdatesURL=https://github.com/AntlersLabs/sol/releases
DefaultDirName={autopf}\Sol
DisableProgramGroupPage=yes
DefaultGroupName=Sol
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=Sol-{#AppVersion}-Windows-x64-Setup
SetupIconFile=..\assets\icons\sol.ico
UninstallDisplayIcon={app}\Sol.exe
UninstallDisplayName=Sol
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
; SignPath signing flow (scripts/windows-installer.ps1): with /DUninstallerDir=..., the first
; compile writes the unsigned engine/uninstaller there and stops; once signed and put back, a
; second compile embeds its signature so Setup's temporary self-copies and the installed
; uninstaller are signed too. Without UninstallerDir nothing changes (unsigned build).
#ifdef UninstallerDir
SignedUninstaller=yes
SignedUninstallerDir={#UninstallerDir}
#endif

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\sol.exe"; DestDir: "{app}"; DestName: "Sol.exe"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\icons\sol.ico"; DestDir: "{app}"; DestName: "Sol.ico"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Sol"; Filename: "{app}\Sol.exe"; WorkingDir: "{app}"; IconFilename: "{app}\Sol.ico"; Comment: "Sol — notes, to-dos and alarms"
Name: "{autodesktop}\Sol"; Filename: "{app}\Sol.exe"; WorkingDir: "{app}"; IconFilename: "{app}\Sol.ico"; Comment: "Sol — notes, to-dos and alarms"; Tasks: desktopicon

[Registry]
; Remove Sol's per-user startup entry when the app is uninstalled.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Sol"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\AntlersLabs.Sol"; ValueType: none; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\sol"; ValueType: none; Flags: uninsdeletekey

[Run]
Filename: "{app}\Sol.exe"; Description: "{cm:LaunchProgram,Sol}"; Flags: nowait postinstall skipifsilent
