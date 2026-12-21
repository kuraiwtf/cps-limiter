; Installateur Windows (Inno Setup 6), par utilisateur : aucun droit
; administrateur requis.
;
;   iscc /DAppVersion=1.2.3 packaging\windows\installer.iss

#ifndef AppVersion
  #error AppVersion manquant : iscc /DAppVersion=1.2.3 installer.iss
#endif
#ifndef ExePath
  #define ExePath "..\..\target\release\cps-limiter.exe"
#endif

[Setup]
; Ne jamais changer AppId : il relie les mises à jour à la version installée.
AppId={{7E0B6B0C-3C52-4C39-9E0B-5B1C8E6B5D21}
AppName=CPS Limiter
AppVersion={#AppVersion}
AppVerName=CPS Limiter {#AppVersion}
AppPublisher=kuraiwtf
AppPublisherURL=https://github.com/kuraiwtf/cps-limiter
VersionInfoVersion={#AppVersion}
DefaultDirName={autopf}\CPS Limiter
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; Mutex d'instance unique (src/windows/platform.rs) : demande de quitter
; l'application avant d'installer ou de désinstaller.
AppMutex=Local\cps-limiter
SetupIconFile=cps-limiter.ico
UninstallDisplayIcon={app}\cps-limiter.exe
LicenseFile=..\..\LICENSE
WizardStyle=modern
OutputDir=..\..\target\installer
OutputBaseFilename=cps-limiter-setup

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#ExePath}"; DestDir: "{app}"; DestName: "cps-limiter.exe"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\CPS Limiter"; Filename: "{app}\cps-limiter.exe"
Name: "{autodesktop}\CPS Limiter"; Filename: "{app}\cps-limiter.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\cps-limiter.exe"; Description: "{cm:LaunchProgram,CPS Limiter}"; Flags: nowait postinstall skipifsilent

[Code]
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';

// L'application gère elle-même son démarrage automatique : on retire l'entrée,
// sauf si elle lance une autre copie (version portable).
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Command: String;
begin
  if (CurUninstallStep = usUninstall)
    and RegQueryStringValue(HKEY_CURRENT_USER, RunKey, 'CPS Limiter', Command)
    and (Pos(Lowercase(ExpandConstant('{app}\cps-limiter.exe')), Lowercase(Command)) > 0) then
    RegDeleteValue(HKEY_CURRENT_USER, RunKey, 'CPS Limiter');
end;
