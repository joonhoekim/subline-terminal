; The per-user setup.exe, which tools/package-windows.sh builds:
;
;     ISCC /DAppVersion=0.1.0 /DBinDir=<release folder> /DNotices=<file> tools\windows-setup.iss
;
; It does what tools/windows-install.ps1 does, and is removed from Settings > Apps. AppName names
; the folder, the Start menu entry and the uninstall entry, so a test builds a product of its own.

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
VersionInfoVersion={#AppVersion}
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
en.Running={#AppName} is running. Removing it closes its windows and ends every session in them.%n%nGo on?
ko.Running={#AppName}이 돌고 있습니다. 지우면 창이 닫히고 그 안의 세션이 모두 끝납니다.%n%n계속할까요?

[Tasks]
Name: "desktopicon"; Description: "{cm:DesktopShortcut}"; Flags: unchecked

[Files]
Source: "{#BinDir}\subline-terminal.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BinDir}\subline-terminalw.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BinDir}\subline-terminald.exe"; DestDir: "{app}"; Flags: ignoreversion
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
    Query := Query + ' OR Name = ''subline-terminal.exe'' OR Name = ''subline-terminalw.exe''';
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

procedure CurStepChanged(CurStep: TSetupStep);
var
  Code: Integer;
begin
  if CurStep = ssInstall then
    PrepareFolder(ExpandConstant('{app}'));
  if CurStep = ssPostInstall then begin
    SetOnPath(ExpandConstant('{app}'), True);
    // A daemon with no sessions gives way to the new one; one with sessions stays.
    if GetArrayLength(Running(ExpandConstant('{app}'), True)) > 0 then
      Exec(ExpandConstant('{app}\subline-terminal.exe'), 'upgrade', '', SW_HIDE, ewWaitUntilTerminated, Code);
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
