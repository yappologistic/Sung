; The installer for Windows, made by packaging/windows.sh with Inno Setup 6. It installs for one
; person and asks for no administrator.
; https://jrsoftware.org/ishelp/

[Setup]
AppId=io.github.yappologistic.sung-next
AppName=Sung
AppVersion={#Version}
AppVerName=Sung {#Version}
AppPublisher=Sung
AppPublisherURL=https://github.com/yappologistic/Sung
VersionInfoVersion={#Version}
MinVersion=10.0.17763
ArchitecturesAllowed={#Machine}
ArchitecturesInstallIn64BitMode={#Machine}
PrivilegesRequired=lowest
DefaultDirName={autopf}\Sung
DisableProgramGroupPage=yes
DisableReadyPage=yes
; A player that runs is asked to end below. One that does not is ended.
CloseApplications=force
RestartApplications=no
SetupIconFile=sung.ico
UninstallDisplayIcon={app}\Sung.exe
WizardStyle=modern dynamic
Compression=lzma2/ultra64
SolidCompression=yes
LZMAUseSeparateProcess=yes
OutputDir={#Out}
OutputBaseFilename={#Name}

[InstallDelete]
; What an earlier version had and this one has not must not stay between its libraries.
Type: filesandordirs; Name: "{app}\helpers"

[Files]
Source: "{#Folder}\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion

[Icons]
; Windows knows the player by this name: in the taskbar, and beside its media keys.
Name: "{autoprograms}\Sung"; Filename: "{app}\Sung.exe"; AppUserModelID: "io.github.yappologistic.sung-next"

[Registry]
; Sung writes the name for its notifications there by itself.
Root: HKCU; Subkey: "Software\Classes\AppUserModelId\io.github.yappologistic.sung-next"; Flags: dontcreatekey uninsdeletekey

[Run]
Filename: "{app}\Sung.exe"; Description: "{cm:LaunchProgram,Sung}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; What can be fetched again. The library, the settings and passwords stay.
Type: filesandordirs; Name: "{localappdata}\Sung"
Type: filesandordirs; Name: "{userappdata}\Sung\modules"

[Code]
{ Has a player that runs save everything and end. }
procedure EndSung();
var
  Code: Integer;
  Program: String;
begin
  Program := ExpandConstant('{app}\Sung.exe');
  if FileExists(Program) then
    Exec(Program, '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  EndSung();
  Result := '';
end;

function InitializeUninstall(): Boolean;
begin
  EndSung();
  Result := True;
end;
