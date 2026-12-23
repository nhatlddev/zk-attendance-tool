; zk-attendance-tool — Inno Setup 6 installer script (Phase 4 packaging).
;
; Build (from the repo root, after `cargo build --release -p zk-api -p zk-app`):
;   "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" packaging\windows\zk-attendance-tool.iss
; Override version / binary location / output dir from the command line:
;   ISCC.exe /DMyAppVersion=0.3.0 /DSourceDir=C:\path\to\binaries /Odist packaging\windows\zk-attendance-tool.iss
; The release workflow (.github/workflows/release.yml) does exactly this
; on version tags. NOTE: this script has not yet been compiled/tested on
; a real Windows machine by the maintainers — see packaging/README.md.
;
; Installs both binaries to Program Files. Runtime data (the SQLite
; database zk-attendance.db, created next to the working directory) is
; kept OUT of Program Files: the server shortcut starts zk-api with its
; working directory set to %ProgramData%\ZK Attendance Tool, which the
; installer creates writable for all users. Uninstalling removes the
; program but deliberately leaves that data directory (and your
; attendance database) in place.

#ifndef MyAppVersion
  #define MyAppVersion "0.2.0"
#endif
#ifndef SourceDir
  ; Default: cargo release output, relative to this script
  ; (packaging\windows\ -> repo root is ..\..).
  #define SourceDir "..\..\target\release"
#endif
#ifndef RepoDir
  #define RepoDir "..\.."
#endif

#define MyAppName "ZK Attendance Tool"
#define MyAppPublisher "zk-attendance-tool contributors"
#define MyAppURL "https://github.com/nhatlddev/zk-attendance-tool"
#define MyDataDir "{commonappdata}\ZK Attendance Tool"

[Setup]
AppId={{5EC04064-DD21-4F39-B0B8-B5E0D277C542}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}/issues
DefaultDirName={autopf}\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
LicenseFile={#RepoDir}\LICENSE
OutputBaseFilename=zk-attendance-tool-{#MyAppVersion}-windows-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
; Per-machine install (Program Files + ProgramData) needs elevation.
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayName={#MyAppName} {#MyAppVersion}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut for the desktop app"; GroupDescription: "Additional shortcuts:"; Flags: unchecked

[Dirs]
; Writable data directory: zk-api creates zk-attendance.db in its
; working directory, and Program Files is not writable for normal
; users. The server shortcut below points its working dir here.
Name: "{#MyDataDir}"; Permissions: users-modify

[Files]
Source: "{#SourceDir}\zk-api.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\zk-attendance-tool.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoDir}\CHANGELOG.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoDir}\docs\user-guide.md"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "{#RepoDir}\docs\deployment.md"; DestDir: "{app}\docs"; Flags: ignoreversion

[Icons]
; Server: working directory = ProgramData data dir, so the default
; ./zk-attendance.db lands somewhere writable and backed-up-able.
; It listens on http://127.0.0.1:8787 by default; for LAN access see
; docs\deployment.md (set ZK_API_BIND + create the first admin first).
Name: "{group}\ZK Attendance Server (dashboard)"; Filename: "{app}\zk-api.exe"; WorkingDir: "{#MyDataDir}"; Comment: "Start the zk-api server, then open http://127.0.0.1:8787/"
Name: "{group}\ZK Attendance Tool (desktop app)"; Filename: "{app}\zk-attendance-tool.exe"; WorkingDir: "{#MyDataDir}"; Comment: "Desktop GUI for scanning devices and tracing attendance"
Name: "{group}\User guide"; Filename: "{app}\docs\user-guide.md"
Name: "{group}\Deployment guide"; Filename: "{app}\docs\deployment.md"
Name: "{group}\Uninstall {#MyAppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\ZK Attendance Tool"; Filename: "{app}\zk-attendance-tool.exe"; WorkingDir: "{#MyDataDir}"; Tasks: desktopicon

[Run]
Filename: "{app}\zk-attendance-tool.exe"; Description: "Launch the desktop app now"; Flags: nowait postinstall skipifsilent unchecked
; The server is a console program; offer to start it too. First run:
; open http://127.0.0.1:8787/ and create the first admin account.
Filename: "{app}\zk-api.exe"; WorkingDir: "{#MyDataDir}"; Description: "Start the server now (then open http://127.0.0.1:8787/)"; Flags: nowait postinstall skipifsilent unchecked

[UninstallDelete]
; Program files are removed by the uninstaller automatically.
; The data directory {#MyDataDir} (attendance database) is
; intentionally NOT deleted — remove it manually if you really want
; to erase all attendance data.
