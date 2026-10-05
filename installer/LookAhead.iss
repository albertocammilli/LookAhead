; Installatore di Look Ahead (Inno Setup 6). Non lanciarlo a mano: tools/build_exe.py prepara
; dist\LookAhead\ (PyInstaller, cartella) e build\logo.ico, poi compila questo file con
; /DAppVersion=x.y.z. Risultato: dist\LookAhead-Setup.exe.
;
; Installa solo per l'utente corrente, senza permessi di amministratore, in
; %LOCALAPPDATA%\Programs\Look Ahead. I dati (tempi, impostazioni) stanno in %APPDATA%\LookAhead:
; né l'installazione né la disinstallazione li toccano.

#ifndef AppVersion
  #define AppVersion "1.0.0"
#endif

[Setup]
; AppId fisso: le versioni nuove si installano sopra quella vecchia
AppId={{168a7144-fc7c-4b35-93eb-575c2400afe2}
AppName=Look Ahead
AppVersion={#AppVersion}
AppVerName=Look Ahead {#AppVersion}
AppPublisher=Look Ahead
DefaultDirName={autopf}\Look Ahead
DefaultGroupName=Look Ahead
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=LookAhead-Setup
SetupIconFile=..\build\logo.ico
UninstallDisplayIcon={app}\LookAhead.exe
UninstallDisplayName=Look Ahead
Compression=lzma2/ultra64
SolidCompression=yes
LZMANumBlockThreads=4
WizardStyle=modern
; se l'app è aperta durante un aggiornamento, la chiude (e non la riapre da sola)
CloseApplications=force
RestartApplications=no
ShowLanguageDialog=no

[Languages]
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[InstallDelete]
; niente DLL rimaste da una versione precedente
Type: filesandordirs; Name: "{app}\_internal"

[Files]
Source: "..\dist\LookAhead\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\Look Ahead"; Filename: "{app}\LookAhead.exe"
Name: "{autodesktop}\Look Ahead"; Filename: "{app}\LookAhead.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\LookAhead.exe"; Description: "{cm:LaunchProgram,Look Ahead}"; Flags: nowait postinstall skipifsilent
