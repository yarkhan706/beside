; Beside's installer for Windows. Build it with build.ps1, which passes Version.
; It installs for one person, so it needs no administrator.

#ifndef Version
  #error Run build.ps1
#endif
#define AdbUrl "https://dl.google.com/android/repository/platform-tools-latest-windows.zip"
#define AdbTerms "https://developer.android.com/studio/terms"

[Setup]
AppId={{6E0B7C58-3B0D-4E0C-9F43-5D1C1A7B2E90}
AppName=Beside
AppVersion={#Version}
AppVerName=Beside {#Version}
AppPublisher=yarkhan706
AppPublisherURL=https://yarkhan706.github.io/beside/
AppSupportURL=https://github.com/yarkhan706/beside/issues
VersionInfoVersion={#Version}
DefaultDirName={autopf}\Beside
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
WizardStyle=modern dynamic
SetupIconFile=..\windows\icon.ico
UninstallDisplayIcon={app}\beside.exe
; Google packs its tools as a .zip, which only "full" can open.
ArchiveExtraction=full
OutputDir=build
OutputBaseFilename=Beside-Setup

[Tasks]
Name: "desktop"; Description: "Add Beside to the desktop"; Flags: unchecked

[Files]
Source: "..\windows\target\next\release\beside.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\NOTICE"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\windows\assets\scrcpy-LICENSE.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "build\third-party.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
; Google does not let others pass its tools on, so each person gets them from Google.
Source: "{#AdbUrl}"; DestName: "platform-tools.zip"; DestDir: "{app}"; ExternalSize: 18_000_000; Check: WantsAdb; \
  Flags: external download extractarchive recursesubdirs ignoreversion

[Icons]
Name: "{autoprograms}\Beside"; Filename: "{app}\beside.exe"; AppUserModelID: "Beside.App"
Name: "{autodesktop}\Beside"; Filename: "{app}\beside.exe"; AppUserModelID: "Beside.App"; Tasks: desktop

[Registry]
; Beside adds this itself, for its notifications.
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\Beside.App"; Flags: dontcreatekey uninsdeletekey

[Run]
Filename: "{app}\beside.exe"; Description: "Open Beside"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}\platform-tools"

[Code]
const
  QuitWait = 1500;

var
  AdbPage: TInputOptionWizardPage;

function HasAdb: Boolean;
begin
  { The same places where Beside looks: Adb::locate in windows/src/adb.rs. }
  Result := FileExists(ExpandConstant('{app}\adb.exe'))
    or FileExists(ExpandConstant('{app}\platform-tools\adb.exe'))
    or FileExists(AddBackslash(GetEnv('ANDROID_HOME')) + 'platform-tools\adb.exe');
end;

function WantsAdb: Boolean;
begin
  Result := AdbPage.Values[0];
end;

procedure OpenLink(Sender: TObject; const Link: String; LinkType: TSysLinkType);
var
  Code: Integer;
begin
  ShellExecAsOriginalUser('open', Link, '', '', SW_SHOWNORMAL, ewNoWait, Code);
end;

procedure InitializeWizard;
var
  Terms: TNewLinkLabel;
begin
  AdbPage := CreateInputOptionPage(wpSelectDir, 'Connecting to your phone',
    'Beside uses adb, a free tool from Google, to reach your phone.',
    'Google does not allow us to include adb, but this installer can download it from Google for you (about 8 MB).',
    True, False);
  AdbPage.Add('Download adb. I have read and accept Google''s terms.');
  AdbPage.Add('Don''t download it. I will add adb myself.');
  Terms := TNewLinkLabel.Create(AdbPage);
  Terms.Parent := AdbPage.Surface;
  Terms.Caption := '<a href="{#AdbTerms}">Read Google''s terms (Android SDK License Agreement)</a>';
  Terms.OnLinkClick := @OpenLink;
  AdbPage.CheckListBox.Height := ScaleY(70);
  Terms.Top := AdbPage.CheckListBox.Top + AdbPage.CheckListBox.Height + ScaleY(8);
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := (PageID = AdbPage.ID) and HasAdb;
end;

function NextButtonClick(PageID: Integer): Boolean;
begin
  Result := (PageID <> AdbPage.ID) or (AdbPage.SelectedValueIndex >= 0);
  if not Result then
    MsgBox('Please choose one of the two options.', mbInformation, MB_OK);
end;

{ A running Beside and its adb would keep their files locked. }
procedure StopBeside;
var
  Code: Integer;
begin
  if FileExists(ExpandConstant('{app}\beside.exe')) then
    if Exec(ExpandConstant('{app}\beside.exe'), '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code) then
      Sleep(QuitWait);
  if FileExists(ExpandConstant('{app}\platform-tools\adb.exe')) then
    Exec(ExpandConstant('{app}\platform-tools\adb.exe'), 'kill-server', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  StopBeside;
  Result := '';
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Kept: String;
begin
  if Step = usUninstall then
    StopBeside;
  Kept := AddBackslash(GetEnv('USERPROFILE')) + '.beside';
  if (Step = usPostUninstall) and DirExists(Kept) and not UninstallSilent then
    if MsgBox('Also delete Beside''s settings and notification history from this PC?' + #13#10
      + 'Files you received stay in your Downloads folder.', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
    begin
      DeleteFile(Kept + '\settings.txt');
      DeleteFile(Kept + '\phone.txt');
      DeleteFile(Kept + '\history.bin');
      RemoveDir(Kept);
    end;
end;
