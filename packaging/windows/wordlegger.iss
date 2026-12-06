[Setup]
AppId=io.github.paolosantucci.WordLegger
AppName=WordLegger (development)
AppVersion=0.1.0
DefaultDirName={localappdata}\Programs\WordLeggerDev
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=WordLegger-dev-x64
Compression=lzma2
SolidCompression=yes

[Files]
Source: "..\..\target\release\wordlegger.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\wordlegger-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\wordlegger-mcp.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\wordlegger-render-worker.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\WordLegger (development)"; Filename: "{app}\wordlegger.exe"
