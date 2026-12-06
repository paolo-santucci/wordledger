#define AppId "io.github.paolosantucci.WordLegger"
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

[Setup]
AppId={#AppId}
AppName=WordLegger (development)
AppVersion={#AppVersion}
AppVerName=WordLegger (development) {#AppVersion}
DefaultDirName={localappdata}\Programs\WordLeggerDev
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=WordLegger-dev-{#AppVersion}-x64
Compression=lzma2
SolidCompression=yes
UninstallDisplayName=WordLegger (development)

[Files]
Source: "..\..\target\release\wordlegger.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\wordlegger-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\wordlegger-mcp.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\wordlegger-render-worker.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\WordLegger (development)"; Filename: "{app}\wordlegger.exe"
