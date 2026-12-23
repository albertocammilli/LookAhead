; Installatore di LookAhead (app nativa Rust + Slint, Inno Setup 6).
; Avviare con: powershell -ExecutionPolicy Bypass -File installer\build_setup.ps1
; Risultato: dist\LookAhead-Setup.exe.
;
; Installa solo per l'utente corrente (senza permessi di amministratore) in
; %LOCALAPPDATA%\Programs\LookAhead (chi aggiorna resta nella cartella che aveva). I dati locali stanno in %APPDATA%\it.lookahead.app:
; né l'installazione né la disinstallazione li toccano.

#ifndef AppVersion
  #define AppVersion "0.3.0"
#endif

[Setup]
; AppId fisso: le versioni nuove si installano sopra quella vecchia
AppId={{168a7144-fc7c-4b35-93eb-575c2400afe2}
AppName=LookAhead
AppVersion={#AppVersion}
AppVerName=LookAhead {#AppVersion}
AppPublisher=LookAhead
DefaultDirName={autopf}\LookAhead
DefaultGroupName=LookAhead
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=LookAhead-Setup
#if FileExists("logo.ico")
SetupIconFile=logo.ico
#endif
UninstallDisplayIcon={app}\LookAhead.exe
UninstallDisplayName=LookAhead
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
; rimuove eventuali vecchi file PyInstaller da una versione precedente
Type: filesandordirs; Name: "{app}\_internal"
; fino alla 0.2.8 il nome era "Look Ahead": senza questo resterebbero due collegamenti
Type: files; Name: "{autoprograms}\Look Ahead.lnk"
Type: files; Name: "{autodesktop}\Look Ahead.lnk"

[Files]
Source: "..\lookahead\target\release\lookahead.exe"; DestDir: "{app}"; DestName: "LookAhead.exe"; Flags: ignoreversion
Source: "..\lookahead\native\LICENSE-icone-wca.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\LookAhead"; Filename: "{app}\LookAhead.exe"; IconFilename: "{app}\LookAhead.exe"
Name: "{autodesktop}\LookAhead"; Filename: "{app}\LookAhead.exe"; IconFilename: "{app}\LookAhead.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\LookAhead.exe"; Description: "{cm:LaunchProgram,LookAhead}"; Flags: nowait postinstall skipifsilent
