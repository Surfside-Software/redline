[Setup]
AppId=com.surfside.Redline
AppName=Redline
AppVersion={#AppVersion}
AppPublisher=Surfside Software
AppPublisherURL=https://github.com/Surfside-Software/redline
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\Redline
DisableDirPage=yes
DisableProgramGroupPage=yes
CloseApplications=no
WizardStyle=modern
SetupIconFile=..\..\assets\redline.ico
UninstallDisplayIcon={app}\redline.exe
OutputDir=..\..\setup
OutputBaseFilename=Redline-Setup
Compression=lzma2
SolidCompression=yes

[Files]
Source: "..\..\dist\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{userprograms}\Redline"; Filename: "{app}\redline.exe"; WorkingDir: "{app}"

[Run]
Filename: "{app}\redline.exe"; Description: "Open Redline"; Flags: postinstall nowait skipifsilent
