#define AppId "io.github.paolosantucci.WordLegger"
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef ReleaseStatus
  #define ReleaseStatus "unreleased"
#endif

[Setup]
AppId={#AppId}
AppName=WordLegger ({#ReleaseStatus})
AppVersion={#AppVersion}
AppVerName=WordLegger ({#ReleaseStatus}) {#AppVersion}
DefaultDirName={localappdata}\Programs\WordLegger
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=WordLegger-{#ReleaseStatus}-{#AppVersion}-x64
Compression=lzma2
SolidCompression=yes
UninstallDisplayName=WordLegger ({#ReleaseStatus})
SetupIconFile=wordlegger.ico
UninstallDisplayIcon={app}\wordlegger.ico

[Languages]
Name: "italian"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Files]
Source: "wordlegger.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\wordlegger.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\wordlegger-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\wordlegger-mcp.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\wordlegger-render-worker.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\apps\gui\assets\fonts\NotoSansCJK-OFL.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\WordLegger ({#ReleaseStatus})"; Filename: "{app}\wordlegger.exe"; IconFilename: "{app}\wordlegger.ico"
