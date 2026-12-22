; The per-user setup.exe, which tools/package-windows.sh builds:
;
;     ISCC /DAppVersion=0.1.0 /DBinDir=<release folder> /DNotices=<file> tools\windows-setup.iss
;
; It does what tools/windows-install.ps1 does, and is removed from Settings > Apps. AppName names
; the folder, the Start menu entry and the uninstall entry, so a test builds a product of its own.
;
; Before anything is replaced the daemon running is asked what it is. One that cannot hand its
; sessions to this version stops the install, which replaced nothing, unless the user has it
; ended: a setup that shows no message boxes does not end it. A setup after which the daemon
; could not give way says so in a message box and in its log; it ends as any other.

#ifndef AppName
  #define AppName "subline-terminal"
#endif
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef Root
  #define Root AddBackslash(SourcePath) + ".."
#endif
#ifndef BinDir
  #define BinDir Root + "\target\release"
#endif
#ifndef OutputDir
  #define OutputDir Root + "\target"
#endif
#ifndef OutputBase
  #define OutputBase AppName + "-windows-" + AppVersion + "-setup"
#endif

[Setup]
AppId={#AppName}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Joonhoe Kim
; The numbers only: a version between releases is 0.2.0-dev, which a file's version cannot be.
VersionInfoVersion={#Copy(AppVersion, 1, Pos("-", AppVersion + "-") - 1)}
DefaultDirName={localappdata}\Programs\{#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ChangesEnvironment=yes
; Tells Explorer to draw the icons again: it keeps the one it drew for a path before.
ChangesAssociations=yes
LicenseFile={#Root}\LICENSE
OutputDir={#OutputDir}
OutputBaseFilename={#OutputBase}
Compression=lzma2/max
SolidCompression=yes
; ConPTY and AF_UNIX sockets.
MinVersion=10.0.17763
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern
; Restart Manager would end the daemon and every session in it; the running programs are moved
; aside instead (PrepareFolder).
CloseApplications=no
RestartApplications=no
SetupMutex={#AppName}-setup
SetupIconFile={#Root}\crates\terminal\icon\subline-terminal.ico
UninstallDisplayIcon={app}\subline-terminalw.exe
SetupLogging=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ko"; MessagesFile: "compiler:Languages\Korean.isl"

[CustomMessages]
en.DesktopShortcut=Create a desktop shortcut
ko.DesktopShortcut=바탕 화면에 바로 가기 만들기
en.ShortName=Install the short command name slt
ko.ShortName=짧은 명령 이름 slt 설치
en.Running={#AppName} is running. Removing it closes its windows and ends every session in them.%n%nGo on?
ko.Running={#AppName}이 돌고 있습니다. 지우면 창이 닫히고 그 안의 세션이 모두 끝납니다.%n%n계속할까요?
en.Incompatible=The subline-terminald running cannot hand its sessions to this version: it is from before the first published protocol. Installing ends that daemon, and its sessions end with it.%n%nInstall, and end them?
ko.Incompatible=돌고 있는 subline-terminald는 이 버전에 세션을 넘기지 못합니다. 처음 공개한 프로토콜보다 앞선 빌드입니다. 설치하면 그 데몬이 끝나고 세션도 함께 끝납니다.%n%n설치하고 세션을 끝낼까요?
en.NothingInstalled=Nothing was installed: the subline-terminald running cannot hand its sessions to this version. It and the windows open on it go on as they are. Installing ends that daemon, and its sessions end with it.
ko.NothingInstalled=아무것도 설치하지 않았습니다. 돌고 있는 subline-terminald는 이 버전에 세션을 넘기지 못합니다. 그 데몬과 거기에 열린 창은 그대로 돕니다. 설치하면 그 데몬이 끝나고 세션도 함께 끝납니다.
en.NotGivenWay=Installed, but the running daemon did not give way to the new one. "subline-terminal daemon restart" in a terminal says why.
ko.NotGivenWay=설치했지만 돌고 있는 데몬이 새 데몬으로 바뀌지 않았습니다. 터미널에서 "subline-terminal daemon restart"를 실행하면 이유를 알려 줍니다.

[Tasks]
Name: "desktopicon"; Description: "{cm:DesktopShortcut}"; Flags: unchecked
Name: "shortname"; Description: "{cm:ShortName}"

[Files]
Source: "{#BinDir}\subline-terminal.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BinDir}\subline-terminal.exe"; DestDir: "{app}"; DestName: "slt.exe"; Flags: ignoreversion; Tasks: shortname
Source: "{#BinDir}\subline-terminalw.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BinDir}\subline-terminald.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BinDir}\subline-terminal-gateway.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
#ifdef Notices
Source: "{#Notices}"; DestDir: "{app}"; DestName: "THIRD-PARTY-NOTICES.txt"; Flags: ignoreversion
#endif

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\subline-terminalw.exe"; WorkingDir: "{%USERPROFILE}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\subline-terminalw.exe"; WorkingDir: "{%USERPROFILE}"; Tasks: desktopicon

[Run]
Filename: "{app}\subline-terminalw.exe"; WorkingDir: "{%USERPROFILE}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\*.old"
Type: dirifempty; Name: "{app}"

[Code]
function ExpandEnvironmentStrings(Src: String; Dst: String; Size: DWord): DWord;
  external 'ExpandEnvironmentStringsW@kernel32.dll stdcall';
function GetTickCount: DWord; external 'GetTickCount@kernel32.dll stdcall';

function Expanded(S: String): String;
var
  N: DWord;
begin
  SetLength(Result, 4096);
  N := ExpandEnvironmentStrings(S, Result, 4096);
  if (N = 0) or (N > 4096) then
    Result := S
  else
    SetLength(Result, N - 1);
  Result := RemoveBackslashUnlessRoot(Trim(Result));
end;

// The processes of the programs run from Dir, by path: a build elsewhere is not one of them.
function Running(Dir: String; DaemonOnly: Boolean): TArrayOfString;
var
  Locator, Wmi, Found, Process: Variant;
  Query, Path: String;
  I, N: Integer;
begin
  N := 0;
  SetArrayLength(Result, 0);
  Query := 'SELECT ProcessId, ExecutablePath FROM Win32_Process WHERE Name = ''subline-terminald.exe''';
  if not DaemonOnly then
    Query := Query + ' OR Name = ''subline-terminal.exe'' OR Name = ''subline-terminalw.exe'' OR Name = ''slt.exe'' OR Name = ''subline-terminal-gateway.exe''';
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    Wmi := Locator.ConnectServer('.', 'root\CIMV2');
    Found := Wmi.ExecQuery(Query);
    for I := 0 to Found.Count - 1 do begin
      Process := Found.ItemIndex(I);
      Path := '';
      if not VarIsNull(Process.ExecutablePath) then
        Path := Process.ExecutablePath;
      if CompareText(ExtractFileDir(Path), Dir) <> 0 then
        continue;
      SetArrayLength(Result, N + 1);
      Result[N] := IntToStr(Process.ProcessId);
      N := N + 1;
    end;
  except
    Log('The processes were not listed: ' + GetExceptionMessage);
  end;
end;

// A running program cannot be overwritten, but it can be renamed.
procedure MoveAside(Dir, Exe: String);
var
  From: String;
begin
  From := AddBackslash(Dir) + Exe + '.exe';
  if FileExists(From) and not RenameFile(From, AddBackslash(Dir) + Exe + '.' + IntToStr(GetTickCount) + '.old') then
    Log('Not moved aside: ' + From);
end;

// What an earlier install moved aside goes once nothing runs it.
procedure PrepareFolder(Dir: String);
var
  Find: TFindRec;
begin
  if FindFirst(AddBackslash(Dir) + '*.old', Find) then
    try
      repeat
        DeleteFile(AddBackslash(Dir) + Find.Name);
      until not FindNext(Find);
    finally
      FindClose(Find);
    end;
  MoveAside(Dir, 'subline-terminal');
  MoveAside(Dir, 'subline-terminalw');
  MoveAside(Dir, 'subline-terminald');
  MoveAside(Dir, 'subline-terminal-gateway');
  MoveAside(Dir, 'slt');
end;

function PathEntries(var Raw: String): TArrayOfString;
var
  Rest: String;
  N, At: Integer;
begin
  SetArrayLength(Result, 0);
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', Raw) then
    Raw := '';
  Rest := Raw;
  N := 0;
  while Rest <> '' do begin
    At := Pos(';', Rest);
    if At = 0 then
      At := Length(Rest) + 1;
    if Trim(Copy(Rest, 1, At - 1)) <> '' then begin
      SetArrayLength(Result, N + 1);
      Result[N] := Copy(Rest, 1, At - 1);
      N := N + 1;
    end;
    Delete(Rest, 1, At);
  end;
end;

// The user's PATH is read and written as written, %USERPROFILE% and all.
procedure SetOnPath(Dir: String; Wanted: Boolean);
var
  Raw, Joined: String;
  Entries: TArrayOfString;
  I: Integer;
  Found: Boolean;
begin
  Entries := PathEntries(Raw);
  Found := False;
  Joined := '';
  for I := 0 to GetArrayLength(Entries) - 1 do
    if CompareText(Expanded(Entries[I]), RemoveBackslashUnlessRoot(Dir)) = 0 then
      Found := True
    else begin
      if Joined <> '' then
        Joined := Joined + ';';
      Joined := Joined + Entries[I];
    end;
  if Wanted then begin
    if Found then
      exit;
    if Joined <> '' then
      Joined := Joined + ';';
    Joined := Joined + Dir;
  end else if not Found then
    exit;
  if not RegWriteExpandStringValue(HKCU, 'Environment', 'Path', Joined) then
    Log('PATH was not written');
end;

// How `subline-terminal daemon status` ends, by the daemon running.
const
  NoDaemon = 10;
  Incompatible = 12;

var
  // What the daemon running was found to be before anything was replaced, when it could be
  // asked.
  DaemonAsked: Boolean;
  DaemonKind: Integer;

// The daemon running is asked what it is, through the subline-terminal about to be installed:
// nothing is changed. One that cannot hand its sessions over stops the install, which has
// replaced nothing, unless the user has it ended.
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  DaemonAsked := False;
  DaemonKind := 0;
  try
    ExtractTemporaryFile('subline-terminal.exe');
    DaemonAsked := Exec(ExpandConstant('{tmp}\subline-terminal.exe'), 'daemon status', '', SW_HIDE, ewWaitUntilTerminated, DaemonKind);
  except
    Log('The daemon running was not asked what it is: ' + GetExceptionMessage);
  end;
  if DaemonAsked then
    Log('daemon status ended with ' + IntToStr(DaemonKind))
  else
    Log('The daemon running was not asked what it is');
  if DaemonAsked and (DaemonKind = Incompatible)
    and (SuppressibleMsgBox(CustomMessage('Incompatible'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) <> IDYES) then
    Result := CustomMessage('NothingInstalled');
end;

// A daemon that can give way does when it has no sessions, and stays as it is with them; one
// that cannot hand its sessions over is ended, its sessions with it, and this version's started.
// A daemon that could not be asked is taken for one that can give way, when one runs from Dir.
procedure DaemonAfterInstall(Dir: String);
var
  Words: String;
  Code: Integer;
begin
  if DaemonAsked and (DaemonKind = NoDaemon) then
    exit;
  if not DaemonAsked and (GetArrayLength(Running(Dir, True)) = 0) then
    exit;
  Words := 'daemon restart';
  if DaemonAsked and (DaemonKind = Incompatible) then
    Words := 'daemon restart --end-sessions';
  if Exec(AddBackslash(Dir) + 'subline-terminal.exe', Words, '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0) then
    exit;
  Log('The running daemon did not give way: ' + Words + ' ended with ' + IntToStr(Code));
  SuppressibleMsgBox(CustomMessage('NotGivenWay'), mbError, MB_OK, IDOK);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssInstall then
    PrepareFolder(ExpandConstant('{app}'));
  if CurStep = ssPostInstall then begin
    SetOnPath(ExpandConstant('{app}'), True);
    DaemonAfterInstall(ExpandConstant('{app}'));
  end;
end;

function InitializeUninstall: Boolean;
begin
  Result := (GetArrayLength(Running(ExpandConstant('{app}'), False)) = 0) or UninstallSilent
    or (MsgBox(CustomMessage('Running'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Pids: TArrayOfString;
  I, Code: Integer;
  Start: DWord;
begin
  if CurUninstallStep <> usUninstall then
    exit;
  // With its tree: the daemon's shells and what runs in them would outlive it.
  Pids := Running(ExpandConstant('{app}'), False);
  for I := 0 to GetArrayLength(Pids) - 1 do
    Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /T /PID ' + Pids[I], '', SW_HIDE, ewWaitUntilTerminated, Code);
  Start := GetTickCount;
  while (GetArrayLength(Running(ExpandConstant('{app}'), False)) > 0) and (GetTickCount - Start < 5000) do
    Sleep(200);
  SetOnPath(ExpandConstant('{app}'), False);
end;
