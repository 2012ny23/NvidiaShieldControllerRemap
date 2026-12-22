; NvidiaShieldControllerRemap – Windows installer (Inno Setup 6)
;
; Build (see .github/workflows/release.yml):
;   pwsh scripts/fetch-windows-deps.ps1            ; downloads + verifies ViGEmBus/HidHide
;   iscc /DAppVersion=1.0.5 /DBinDir=<dir with nvidiashieldcontrollerremap.exe> /DDepsDir=build\windows-deps ^
;        installers\windows\NvidiaShieldControllerRemap.iss
;
; What it does, in order:
;   1. PrepareToInstall: stops an existing NvidiaShieldControllerRemap service (upgrade); installs ViGEmBus
;      and HidHide silently *only if they are not installed yet* (other tools may already use
;      them). A failure here aborts Setup before any NvidiaShieldControllerRemap file is copied.
;   2. Copies nvidiashieldcontrollerremap.exe; AfterInstall registers the Windows service (automatic start,
;      LocalSystem, SCM recovery actions) and starts it. The service whitelists its own,
;      installed path in HidHide at every start. If registration fails, the partial service
;      is removed and Setup aborts with rollback.
;   3. Uninstall: `nvidiashieldcontrollerremap uninstall-service` stops/deletes the service and removes only
;      the HidHide entries NvidiaShieldControllerRemap created; %ProgramData%\NvidiaShieldControllerRemap is deleted.
;      ViGEmBus/HidHide are left installed (shared drivers; see docs/installation.md).

#ifndef AppVersion
  #define AppVersion "1.0.5"
#endif
#ifndef BinDir
  #define BinDir "..\..\target\x86_64-pc-windows-msvc\release"
#endif
#ifndef DepsDir
  #define DepsDir "..\..\build\windows-deps"
#endif
#include DepsDir + "\deps.iss"

[Setup]
AppId={{8F3C2B1A-5D2E-4C7B-9A41-3E6D0B7C9F12}
AppName=NvidiaShieldControllerRemap
AppVersion={#AppVersion}
AppVerName=NvidiaShieldControllerRemap {#AppVersion}
AppPublisher=NvidiaShieldControllerRemap contributors
AppSupportURL=https://github.com/2012ny23/NvidiaShieldControllerRemap
DefaultDirName={autopf}\NvidiaShieldControllerRemap
DefaultGroupName=NvidiaShieldControllerRemap
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir=..\..\dist
OutputBaseFilename=NvidiaShieldControllerRemap-Setup-{#AppVersion}-x64
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
SetupMutex=NvidiaShieldControllerRemapSetupMutex
CloseApplications=yes
RestartApplications=no
UninstallDisplayName=NvidiaShieldControllerRemap
UninstallDisplayIcon={app}\nvidiashieldcontrollerremap.exe
LicenseFile=..\..\LICENSE
VersionInfoVersion={#AppVersion}
VersionInfoProductName=NvidiaShieldControllerRemap
#ifdef SignToolName
SignTool={#SignToolName}
SignedUninstaller=yes
#endif

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Files]
; Driver installers: extracted on demand in PrepareToInstall, never copied to {app}.
Source: "{#DepsDir}\{#ViGEmBusFile}"; Flags: dontcopy
Source: "{#DepsDir}\{#HidHideFile}"; Flags: dontcopy
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "..\..\docs\*.md"; DestDir: "{app}\docs"; Flags: ignoreversion
; Must stay last: registers and starts the service once the files are in place.
Source: "{#BinDir}\nvidiashieldcontrollerremap.exe"; DestDir: "{app}"; Flags: ignoreversion; AfterInstall: RegisterService

[Icons]
Name: "{group}\Test my controller"; Filename: "{sys}\control.exe"; Parameters: "joy.cpl"; Comment: "Shows the controllers that games see"
Name: "{group}\Controller status"; Filename: "{cmd}"; Parameters: "/K """"{app}\nvidiashieldcontrollerremap.exe"" summary"""; Comment: "Shows whether your SHIELD controller is working"

[UninstallRun]
Filename: "{app}\nvidiashieldcontrollerremap.exe"; Parameters: "uninstall-service"; Flags: runhidden waituntilterminated; RunOnceId: "RemoveNvidiaShieldControllerRemapService"

[UninstallDelete]
Type: filesandordirs; Name: "{commonappdata}\NvidiaShieldControllerRemap"

[Code]
var
  RebootNeeded: Boolean;

function ServiceInstalled(const Name: String): Boolean;
begin
  Result := RegKeyExists(HKLM, 'SYSTEM\CurrentControlSet\Services\' + Name);
end;

function RunDependency(const FileName, Params: String; IsMsi: Boolean; var Msg: String): Boolean;
var
  Code: Integer;
  Path: String;
  Ok: Boolean;
begin
  ExtractTemporaryFile(FileName);
  Path := ExpandConstant('{tmp}\') + FileName;
  if IsMsi then
    Ok := Exec(ExpandConstant('{sys}\msiexec.exe'), '/i "' + Path + '" ' + Params, '', SW_HIDE, ewWaitUntilTerminated, Code)
  else
    Ok := Exec(Path, Params, '', SW_HIDE, ewWaitUntilTerminated, Code);
  if not Ok then
  begin
    Msg := FileName + ' could not be started: ' + SysErrorMessage(Code);
    Result := False;
    exit;
  end;
  Log(Format('%s exited with code %d', [FileName, Code]));
  if (Code = 3010) or (Code = 1641) then
    RebootNeeded := True;
  Result := (Code = 0) or (Code = 3010) or (Code = 1641);
  if not Result then
    Msg := Format('%s failed (code %d). NvidiaShieldControllerRemap was not installed. Restart Windows and run Setup again.', [FileName, Code]);
end;

procedure StopOldService();
var
  Code, I: Integer;
begin
  if not ServiceInstalled('NvidiaShieldControllerRemap') then
    exit;
  Exec(ExpandConstant('{sys}\sc.exe'), 'stop NvidiaShieldControllerRemap', '', SW_HIDE, ewWaitUntilTerminated, Code);
  for I := 1 to 30 do
  begin
    Exec(ExpandConstant('{cmd}'), '/C sc query NvidiaShieldControllerRemap | find "STOPPED"', '', SW_HIDE, ewWaitUntilTerminated, Code);
    if Code = 0 then
      break;
    Sleep(500);
  end;
end;

// HidHide's installer runs its updater, which stops on an error window if the user's "Run" key
// does not exist (new Windows accounts). In a silent install nobody sees it, so Setup would hang.
// Writing and removing a value leaves the (empty) key in place.
procedure EnsureRunKeyExists();
var
  RunKey: String;
begin
  RunKey := 'Software\Microsoft\Windows\CurrentVersion\Run';
  if RegKeyExists(HKCU, RunKey) then
    exit;
  RegWriteStringValue(HKCU, RunKey, 'NvidiaShieldControllerRemapSetup', '');
  RegDeleteValue(HKCU, RunKey, 'NvidiaShieldControllerRemapSetup');
  Log('Created the missing per-user Run key.');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Msg: String;
begin
  Result := '';
  StopOldService();
  if not ServiceInstalled('{#ViGEmBusService}') then
  begin
    WizardForm.PreparingLabel.Caption := 'Installing ViGEmBus {#ViGEmBusVersion}...';
    if not RunDependency('{#ViGEmBusFile}', '{#ViGEmBusArgs}', {#ViGEmBusIsMsi} = 1, Msg) then
    begin
      Result := Msg;
      exit;
    end;
    RegWriteDWordValue(HKLM, 'Software\NvidiaShieldControllerRemap', 'InstalledViGEmBus', 1);
  end;
  if not ServiceInstalled('{#HidHideService}') then
  begin
    WizardForm.PreparingLabel.Caption := 'Installing HidHide {#HidHideVersion}...';
    EnsureRunKeyExists();
    if not RunDependency('{#HidHideFile}', '{#HidHideArgs}', {#HidHideIsMsi} = 1, Msg) then
    begin
      Result := Msg;
      exit;
    end;
    RegWriteDWordValue(HKLM, 'Software\NvidiaShieldControllerRemap', 'InstalledHidHide', 1);
    // HidHide's filter attaches to existing devices after a restart.
    RebootNeeded := True;
  end;
end;

procedure RegisterService();
var
  Code: Integer;
  Exe: String;
begin
  Exe := ExpandConstant('{app}\nvidiashieldcontrollerremap.exe');
  if (not Exec(Exe, 'install-service', '', SW_HIDE, ewWaitUntilTerminated, Code)) or (Code <> 0) then
  begin
    Exec(Exe, 'uninstall-service', '', SW_HIDE, ewWaitUntilTerminated, Code);
    RaiseException('The NvidiaShieldControllerRemap service could not be registered or started. ' +
      'Setup will be rolled back. Details: %ProgramData%\NvidiaShieldControllerRemap\logs\nvidiashieldcontrollerremap.log');
  end;
end;

function NeedRestart(): Boolean;
begin
  Result := RebootNeeded;
end;
