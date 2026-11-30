; Inno Setup 6 script. Build: ISCC /DAppVersion=0.1.0 installer\jonsbo_th.iss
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
AppPublisherURL=https://mewis.me
DefaultDirName={autopf}\JonsboTH
DisableProgramGroupPage=yes
UsedUserAreasWarning=no
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=jonsbo_th-{#AppVersion}-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayIcon={app}\jonsbo-th-gui.exe
SetupIconFile=..\assets\logo\icon.ico
LicenseFile=license.txt

[Files]
Source: "{#BinDir}\jonsbo-th-service.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BinDir}\jonsbo-th-gui.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE-MIT"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE-APACHE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\pawnio\LICENSE"; DestDir: "{app}"; DestName: "LICENSE-IntelMSR-LGPL-2.1"; Flags: ignoreversion
Source: "LICENSE-Slint-Royalty-free-2.0.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{commonprograms}\Jonsbo TH\Jonsbo TH Settings"; Filename: "{app}\jonsbo-th-gui.exe"; Check: ShortcutsForAllUsers
Name: "{userprograms}\Jonsbo TH\Jonsbo TH Settings"; Filename: "{app}\jonsbo-th-gui.exe"; Check: not ShortcutsForAllUsers

[Run]
Filename: "{app}\jonsbo-th-service.exe"; Parameters: "install"; Flags: runhidden waituntilterminated; StatusMsg: "Registering service..."
Filename: "{app}\jonsbo-th-service.exe"; Parameters: "start"; Flags: runhidden waituntilterminated; StatusMsg: "Starting service..."

[UninstallRun]
Filename: "{app}\jonsbo-th-service.exe"; Parameters: "uninstall"; Flags: runhidden waituntilterminated; RunOnceId: "RemoveService"

[Code]
var
  DriverPage: TOutputMsgWizardPage;
  ScopePage: TInputOptionWizardPage;

{ The program and service are always installed machine-wide: a LocalSystem service must never
  run from a user-writable folder. This choice only decides who gets the Start Menu shortcut. }
function ShortcutsForAllUsers: Boolean;
begin
  Result := ScopePage.Values[0];
end;

function PawnIoInstalled: Boolean;
begin
  Result := RegKeyExists(HKLM, 'SYSTEM\CurrentControlSet\Services\PawnIO');
end;

procedure InitializeWizard;
begin
  ScopePage := CreateInputOptionPage(wpSelectDir, 'Start Menu shortcut',
    'Who should get the Jonsbo TH Settings shortcut?',
    'The program and the background service are installed for all users of this PC (the service runs as LocalSystem and needs administrator rights). This choice only controls the Start Menu shortcut.',
    True, False);
  ScopePage.Add('All users (recommended)');
  ScopePage.Add('Only me (' + GetUserNameString + ')');
  ScopePage.Values[0] := True;
  if not PawnIoInstalled then
  begin
    DriverPage := CreateOutputMsgPage(wpLicense, 'PawnIO driver not found',
      'Jonsbo TH needs the PawnIO driver to read the CPU temperature.',
      'PawnIO is a signed third-party driver and is not bundled with this installer.' + #13#10#13#10 +
      'Install it from https://pawnio.eu or run in a terminal:' + #13#10 +
      '    winget install namazso.PawnIO' + #13#10#13#10 +
      'You can continue now: the service will report "driver missing" and start reading automatically once PawnIO is installed.');
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  { Upgrade: stop a running service so files can be replaced. Failure (not installed) is fine. }
  Exec(ExpandConstant('{sys}\sc.exe'), 'stop JonsboTH', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Sleep(1500);
  Result := '';
end;
