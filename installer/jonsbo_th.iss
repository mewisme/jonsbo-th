; Inno Setup 6+ script. Build: ISCC /DAppVersion=0.1.0 installer\jonsbo_th.iss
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
DisableProgramGroupPage=yes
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
Source: "..\NOTICE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\pawnio\LICENSE"; DestDir: "{app}"; DestName: "LICENSE-IntelMSR-LGPL-2.1"; Flags: ignoreversion
Source: "LICENSE-Slint-Royalty-free-2.0.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Tasks]
Name: "gui_signin"; Description: "Open the Jonsbo TH tray icon when I sign in to Windows"; GroupDescription: "Startup:"

[Icons]
Name: "{commonprograms}\Jonsbo TH\Jonsbo TH Settings"; Filename: "{app}\jonsbo-th-gui.exe"

[Run]
Filename: "{app}\jonsbo-th-service.exe"; Parameters: "install"; Flags: runhidden waituntilterminated; StatusMsg: "Registering service..."
Filename: "{app}\jonsbo-th-service.exe"; Parameters: "start"; Flags: runhidden waituntilterminated; StatusMsg: "Starting service..."
Filename: "{app}\jonsbo-th-gui.exe"; Parameters: "--autostart on"; Flags: runhidden waituntilterminated; Tasks: gui_signin; StatusMsg: "Registering the sign-in task..."
Filename: "{app}\jonsbo-th-gui.exe"; Parameters: "--autostart off"; Flags: runhidden waituntilterminated; Tasks: not gui_signin
Filename: "{app}\jonsbo-th-gui.exe"; Parameters: "--minimized"; Description: "Open Jonsbo TH in the tray now"; Flags: nowait postinstall skipifsilent runascurrentuser

[UninstallRun]
Filename: "{app}\jonsbo-th-gui.exe"; Parameters: "--autostart off"; Flags: runhidden waituntilterminated; RunOnceId: "RemoveSignInTask"
Filename: "{sys}\taskkill.exe"; Parameters: "/IM jonsbo-th-gui.exe /F"; Flags: runhidden waituntilterminated; RunOnceId: "CloseGui"
Filename: "{app}\jonsbo-th-service.exe"; Parameters: "uninstall"; Flags: runhidden waituntilterminated; RunOnceId: "RemoveService"

[Code]
var
  DriverPage: TOutputMsgWizardPage;

function PawnIoInstalled: Boolean;
begin
  Result := RegKeyExists(HKLM, 'SYSTEM\CurrentControlSet\Services\PawnIO');
end;

procedure InitializeWizard;
begin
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
  { The GUI may be running in the tray; its files cannot be replaced while it runs. }
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/IM jonsbo-th-gui.exe /F', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Sleep(1500);
  Result := '';
end;
