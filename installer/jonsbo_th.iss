; Inno Setup 6+ script (also builds with 7). Build: ISCC /DAppVersion=0.1.0 installer\jonsbo_th.iss
; The PawnIO driver is NOT bundled; the installer only checks for it and links to the official source.
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef BinDir
  #define BinDir "..\target\release"
#endif

[Setup]
AppId={{7E1D3C52-6B0E-4C5C-9D3A-4A9A5B6B2F10}
AppName=Jonsbo TH
AppVersion={#AppVersion}
AppPublisher=Mew
AppPublisherURL=https://github.com/mewisme
DefaultDirName={autopf}\JonsboTH
DisableDirPage=yes
UsePreviousAppDir=no
CloseApplications=force
RestartApplications=no
CloseApplicationsFilter=*.exe
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=jonsbo-th_{#AppVersion}_windows_amd64_setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayIcon={app}\jonsbo-th.exe
SetupIconFile=..\assets\logo\icon.ico
LicenseFile=license.txt

[Files]
Source: "{#BinDir}\jonsbo-th.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\NOTICE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\pawnio\LICENSE"; DestDir: "{app}"; DestName: "LICENSE-IntelMSR-LGPL-2.1"; Flags: ignoreversion
Source: "LICENSE-Slint-Royalty-free-2.0.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[InstallDelete]
; Left over from versions that shipped a service and a separate window.
Type: files; Name: "{app}\jonsbo-th-service.exe"
Type: files; Name: "{app}\jonsbo-th-gui.exe"
Type: files; Name: "{app}\startup-error.log"

[Tasks]
Name: "gui_signin"; Description: "Open the Jonsbo TH tray icon when I sign in to Windows"; GroupDescription: "Startup:"

[Icons]
Name: "{commonprograms}\Jonsbo TH\Jonsbo TH Settings"; Filename: "{app}\jonsbo-th.exe"

[Run]
Filename: "{app}\jonsbo-th.exe"; Parameters: "--minimized"; Description: "Open Jonsbo TH in the tray now"; Flags: nowait postinstall skipifsilent runascurrentuser; Check: AutostartStepSucceeded

[Code]
const
  SERVICE_NAME = 'JonsboTH';
  TASK_NAME = 'Jonsbo TH GUI';
  SC_ERR_NOT_EXIST = 1060;
  WIN_ERR_ACCESS_DENIED = 5;
  ATTR_REPARSE_POINT = $400;
  WAIT_STEPS = 60;          { 60 x 250 ms = 15 s }

var
  DriverPage: TOutputMsgWizardPage;
  AutostartFailed: Boolean;

function OpenMutexW(dwDesiredAccess: Cardinal; bInheritHandle: Boolean; lpName: String): Cardinal;
  external 'OpenMutexW@kernel32.dll stdcall';
function CloseHandle(hObject: Cardinal): Boolean;
  external 'CloseHandle@kernel32.dll stdcall';
function GetFileAttributesW(lpFileName: String): Cardinal;
  external 'GetFileAttributesW@kernel32.dll stdcall';

function PawnIoInstalled: Boolean;
begin
  Result := RegKeyExists(HKLM, 'SYSTEM\CurrentControlSet\Services\PawnIO');
end;

{ True while a process holds the named mutex. A refused open also means "held": the
  previous service created it at a higher integrity level. }
function MutexHeld(const Name: String): Boolean;
var
  H: Cardinal;
begin
  H := OpenMutexW($00100000, False, Name);
  if H <> 0 then
  begin
    CloseHandle(H);
    Result := True;
  end
  else
    Result := DLLGetLastError = WIN_ERR_ACCESS_DENIED;
end;

function AppIsRunning: Boolean;
begin
  Result := MutexHeld('Global\JonsboTH.Instance') or MutexHeld('Local\JonsboTH.Gui');
end;

function IsReparsePoint(const Path: String): Boolean;
var
  A: Cardinal;
begin
  A := GetFileAttributesW(Path);
  Result := (A <> $FFFFFFFF) and ((A and ATTR_REPARSE_POINT) <> 0);
end;

{ ---- the service of earlier versions: stop and remove it, never run its executable ---- }

function ServiceExists: Boolean;
var
  Code: Integer;
begin
  Result := Exec(ExpandConstant('{sys}\sc.exe'), 'query ' + SERVICE_NAME, '', SW_HIDE,
    ewWaitUntilTerminated, Code) and (Code <> SC_ERR_NOT_EXIST);
end;

function ServiceStopped: Boolean;
var
  Code: Integer;
begin
  Result := Exec(ExpandConstant('{cmd}'), '/C sc.exe query ' + SERVICE_NAME + ' | find "STOPPED" >nul',
    '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

{ Returns '' on success, otherwise the reason. }
function RemoveOldService: String;
var
  Code, I: Integer;
begin
  Result := '';
  if not ServiceExists then
    Exit;
  if not ServiceStopped then
  begin
    { 1062 (not active) is fine; a stop already pending is not sent twice. }
    Exec(ExpandConstant('{sys}\sc.exe'), 'stop ' + SERVICE_NAME, '', SW_HIDE, ewWaitUntilTerminated, Code);
    for I := 1 to WAIT_STEPS do
    begin
      if ServiceStopped then
        Break;
      Sleep(250);
    end;
    if not ServiceStopped then
    begin
      Result := 'The previous Jonsbo TH service did not stop within 15 seconds.' + #13#10 +
        'Stop the "JonsboTH" service (or restart Windows) and run Setup again.';
      Exit;
    end;
  end;
  { 1072 (already marked for deletion) is waited out like a normal delete. }
  Exec(ExpandConstant('{sys}\sc.exe'), 'delete ' + SERVICE_NAME, '', SW_HIDE, ewWaitUntilTerminated, Code);
  for I := 1 to WAIT_STEPS do
  begin
    if not ServiceExists then
      Exit;
    Sleep(250);
  end;
  Result := 'The previous Jonsbo TH service could not be removed.' + #13#10 +
    'Close the Services and Task Manager windows and run Setup again.';
end;

{ ---- sign-in task ---- }

{ Removes the task by name. A task that is not there is success. }
function RemoveSignInTask(var Reason: String): Boolean;
var
  Service, Folder: Variant;
begin
  Result := True;
  Reason := '';
  try
    Service := CreateOleObject('Schedule.Service');
    Service.Connect();
    Folder := Service.GetFolder('\');
    Folder.DeleteTask(TASK_NAME, 0);
  except
    Reason := GetExceptionMessage;
    Result := Pos('80070002', Reason) > 0;
  end;
end;

function AutostartStepSucceeded: Boolean;
begin
  Result := not AutostartFailed;
end;

function GetCustomSetupExitCode: Integer;
begin
  if AutostartFailed then
    Result := 1
  else
    Result := 0;
end;

{ ---- wizard events ---- }

procedure InitializeWizard;
begin
  if not PawnIoInstalled then
  begin
    DriverPage := CreateOutputMsgPage(wpLicense, 'PawnIO driver not found',
      'Jonsbo TH needs the PawnIO driver to read the CPU temperature.',
      'PawnIO is a signed third-party driver and is not bundled with this installer.' + #13#10#13#10 +
      'Install it from https://pawnio.eu or run in a terminal:' + #13#10 +
      '    winget install namazso.PawnIO' + #13#10#13#10 +
      'You can continue now: the app will report "driver missing" and start reading automatically once PawnIO is installed.' + #13#10 +
      '(Showing the CPU usage instead needs no driver.)');
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Expected: String;
begin
  Expected := ExpandConstant('{autopf}\JonsboTH');
  if CompareText(RemoveBackslashUnlessRoot(WizardDirValue), Expected) <> 0 then
  begin
    Result := 'Jonsbo TH installs only to ' + Expected + ' (a protected folder), because it runs with administrator rights.';
    Exit;
  end;
  if IsReparsePoint(ExpandConstant('{autopf}')) or IsReparsePoint(Expected) then
  begin
    Result := Expected + ' is a link; refusing to install into it.';
    Exit;
  end;
  { Upgrade from the service-based releases. }
  Result := RemoveOldService;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Code: Integer;
  Arg: String;
begin
  if CurStep = ssPostInstall then
  begin
    if WizardIsTaskSelected('gui_signin') then
      Arg := '--autostart on'
    else
      Arg := '--autostart off';
    if (not Exec(ExpandConstant('{app}\jonsbo-th.exe'), Arg, '', SW_HIDE, ewWaitUntilTerminated, Code)) or (Code <> 0) then
    begin
      AutostartFailed := True;
      SuppressibleMsgBox('Setup could not change the sign-in task (' + Arg + ').' + #13#10 +
        'Jonsbo TH is installed; you can switch "Open this app at sign-in" in its settings.',
        mbError, MB_OK, IDOK);
    end;
  end;
end;

function InitializeUninstall: Boolean;
var
  Reason: String;
begin
  Result := True;
  if AppIsRunning then
  begin
    SuppressibleMsgBox('Jonsbo TH is running. Quit it from its tray icon and run the uninstaller again.',
      mbError, MB_OK, IDOK);
    Result := False;
    Exit;
  end;
  { Done before anything is removed, so the task never points at a deleted program. }
  if not RemoveSignInTask(Reason) then
  begin
    SuppressibleMsgBox('The sign-in task could not be removed (' + Reason + '). Nothing was uninstalled.',
      mbError, MB_OK, IDOK);
    Result := False;
  end;
end;
