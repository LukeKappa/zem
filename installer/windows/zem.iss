#ifndef MyAppVersion
  #define MyAppVersion "0.1.0"
#endif

#ifndef MyAppExePath
  #define MyAppExePath "..\..\target\x86_64-pc-windows-msvc\release\zem.exe"
#endif

#ifndef MyOutputDir
  #define MyOutputDir "..\..\dist"
#endif

[Setup]
AppId={{D9A6F7E2-4B83-4C1F-9E2A-7B51C8D3E4A1}
AppName=Zem
AppVersion={#MyAppVersion}
AppVerName=Zem {#MyAppVersion}
AppPublisher=LukeKappa
AppPublisherURL=https://github.com/LukeKappa/zem
AppSupportURL=https://github.com/LukeKappa/zem/issues
AppUpdatesURL=https://github.com/LukeKappa/zem/releases
DefaultDirName={autopf}\Zem
DefaultGroupName=Zem
AllowNoIcons=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir={#MyOutputDir}
OutputBaseFilename=zem-setup-x86_64
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\zem.exe
CloseApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#MyAppExePath}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Zem"; Filename: "{app}\zem.exe"
Name: "{group}\{cm:UninstallProgram,Zem}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Zem"; Filename: "{app}\zem.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\zem.exe"; Description: "{cm:LaunchProgram,Zem}"; Flags: nowait postinstall skipifsilent
