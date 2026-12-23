#define AppId "io.github.paolosantucci.WordLedger"
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef ReleaseStatus
  #define ReleaseStatus "unreleased"
#endif

[Setup]
AppId={#AppId}
AppName=WordLedger ({#ReleaseStatus})
AppVersion={#AppVersion}
AppVerName=WordLedger ({#ReleaseStatus}) {#AppVersion}
DefaultDirName={localappdata}\Programs\WordLedger
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=WordLedger-{#ReleaseStatus}-{#AppVersion}-x64
Compression=lzma2
SolidCompression=yes
UninstallDisplayName=WordLedger ({#ReleaseStatus})
SetupIconFile=wordledger.ico
UninstallDisplayIcon={app}\wordledger.ico

[Languages]
Name: "italian"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Files]
Source: "wordledger.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\wordledger.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\wordledger-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\wordledger-mcp.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\target\release\wordledger-render-worker.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\apps\gui\assets\fonts\NotoSansCJK-OFL.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\WordLedger ({#ReleaseStatus})"; Filename: "{app}\wordledger.exe"; IconFilename: "{app}\wordledger.ico"
