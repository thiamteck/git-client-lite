; Installer for one user. packaging\build.ps1 passes AppVersion and SourceDir.

[Setup]
; Never change AppId. Windows and winget find the installed app with it.
AppId={{6F0B7C52-3D0E-4C0B-9A57-2B8E1D64F3A9}
AppName=Git Client Lite
AppVersion={#AppVersion}
UninstallDisplayName=Git Client Lite
AppPublisher=thiamteck
AppPublisherURL=https://github.com/thiamteck/git-client-lite
VersionInfoVersion={#AppVersion}
PrivilegesRequired=lowest
DefaultDirName={autopf}\Git Client Lite
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
; Never close a running app: it can hold a commit message or run a Git command.
CloseApplications=no
ChangesAssociations=yes
SetupIconFile=app.ico
UninstallDisplayIcon={app}\git-client-lite.exe
OutputBaseFilename=git-client-lite-{#AppVersion}-x64-setup
WizardStyle=modern

[Tasks]
Name: contextmenu; Description: "Add ""Open Folder in Git Client Lite"" to the right-click menu"

[Files]
; The exe is first. If the app runs, setup stops before it changes a file.
Source: "{#SourceDir}\git-client-lite.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\*"; DestDir: "{app}"; Excludes: "*.exe,*.reg"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Git Client Lite"; Filename: "{app}\git-client-lite.exe"

[Registry]
Root: HKCU; Subkey: "Software\Classes\Directory\shell\GitClientLite"; ValueType: string; ValueData: "Open Folder in Git Client Lite"; Tasks: contextmenu; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Directory\shell\GitClientLite"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\git-client-lite.exe"; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\Directory\shell\GitClientLite\command"; ValueType: string; ValueData: """{app}\git-client-lite.exe"" ""%1"""; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\GitClientLite"; ValueType: string; ValueData: "Open Folder in Git Client Lite"; Tasks: contextmenu; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\GitClientLite"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\git-client-lite.exe"; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\GitClientLite\command"; ValueType: string; ValueData: """{app}\git-client-lite.exe"" ""%V"""; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\Drive\shell\GitClientLite"; ValueType: string; ValueData: "Open Folder in Git Client Lite"; Tasks: contextmenu; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Drive\shell\GitClientLite"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\git-client-lite.exe"; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\Drive\shell\GitClientLite\command"; ValueType: string; ValueData: """{app}\git-client-lite.exe"" ""%1"""; Tasks: contextmenu
; An upgrade without the task removes the entries.
Root: HKCU; Subkey: "Software\Classes\Directory\shell\GitClientLite"; ValueType: none; Tasks: not contextmenu; Flags: deletekey
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\GitClientLite"; ValueType: none; Tasks: not contextmenu; Flags: deletekey
Root: HKCU; Subkey: "Software\Classes\Drive\shell\GitClientLite"; ValueType: none; Tasks: not contextmenu; Flags: deletekey

[Run]
Filename: "{app}\git-client-lite.exe"; Description: "Start Git Client Lite"; Flags: nowait postinstall skipifsilent

[Code]
// Windows cannot delete a running program, so stop before the uninstall removes anything.
function InitializeUninstall: Boolean;
var
  Exe: String;
begin
  Result := True;
  Exe := ExpandConstant('{app}\git-client-lite.exe');
  if FileExists(Exe) then
    try
      TFileStream.Create(Exe, fmOpenReadWrite).Free;
    except
      Result := False;
      SuppressibleMsgBox('Git Client Lite is open. Close it, and then uninstall it again.', mbError, MB_OK, IDOK);
    end;
end;
