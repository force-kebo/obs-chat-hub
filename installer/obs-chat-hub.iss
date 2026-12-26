; obs-chat-hub - installer sekali klik (Inno Setup 6)
; Build: jalankan installer\build-release.ps1 (otomatis menyusun paket lalu memanggil ISCC dan mengirim /DAppVersion
; dari Cargo.toml, jadi nomor versi hanya ada di satu tempat).
; Manual: ISCC.exe /DAppVersion="0.7.0" /DStageDir="C:\jalur\dist\obs-chat-hub-0.7.0" /DOutDir="C:\jalur\dist" installer\obs-chat-hub.iss
;
; Paket hanya berisi: exe release (hasil optimasi), skin, skrip OBS, dokumentasi, config awal.
; Folder data pengguna (config, suara, tema, log) TIDAK pernah ditimpa atau dihapus saat update.

#define AppName "obs-chat-hub"
#define AppPublisher "Nutssyolo"
; Versi dikirim oleh build-release.ps1 (/DAppVersion=...). Nilai di bawah hanya cadangan untuk ISCC manual
; tanpa /DAppVersion; samakan dengan Cargo.toml.
#ifndef AppVersion
  #define AppVersion "0.7.0"
#endif
#ifndef StageDir
  #define StageDir "..\dist\obs-chat-hub-" + AppVersion
#endif
#ifndef OutDir
  #define OutDir "..\dist"
#endif

[Setup]
AppId={{6D1C7B52-3A0E-4C57-9B1F-2E8A4F0C9D31}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}
AppCopyright=Copyright (c) 2026 Nutssyolo
VersionInfoVersion={#AppVersion}.0
VersionInfoProductVersion={#AppVersion}.0
VersionInfoCompany={#AppPublisher}
VersionInfoProductName={#AppName}
VersionInfoDescription={#AppName} setup
VersionInfoCopyright=Copyright (c) 2026 Nutssyolo
DefaultDirName={autopf}\{#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir={#OutDir}
OutputBaseFilename=obs-chat-hub-setup-{#AppVersion}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\obs-chat-hub.exe

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Buat pintasan di Desktop"; Flags: unchecked
Name: "obsscript"; Description: "Salin skrip peluncur ke folder scripts OBS Studio"

[InstallDelete]
; Skin bukan data pengguna: dibersihkan agar tidak ada sisa file versi lama. Tema pribadi ada di data\themes.
Type: filesandordirs; Name: "{app}\skin"
Type: filesandordirs; Name: "{app}\obs-scripts"
Type: filesandordirs; Name: "{app}\docs"

[Dirs]
Name: "{app}\data"; Flags: uninsneveruninstall
Name: "{app}\data\sounds"; Flags: uninsneveruninstall
Name: "{app}\data\themes"; Flags: uninsneveruninstall
Name: "{app}\data\logs"; Flags: uninsneveruninstall

[Files]
Source: "{#StageDir}\obs-chat-hub.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\skin\*"; DestDir: "{app}\skin"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#StageDir}\obs-scripts\*"; DestDir: "{app}\obs-scripts"; Flags: ignoreversion
Source: "{#StageDir}\docs\*"; DestDir: "{app}\docs"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#StageDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\CHANGELOG.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\THIRD_PARTY_NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
; Config awal: hanya dibuat jika belum ada, dan tidak ikut terhapus saat uninstall.
Source: "{#StageDir}\data\config.json"; DestDir: "{app}\data"; Flags: onlyifdoesntexist uninsneveruninstall

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\obs-chat-hub.exe"; WorkingDir: "{app}"
Name: "{autoprograms}\{#AppName} - folder data"; Filename: "{app}\data"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\obs-chat-hub.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\obs-chat-hub.exe"; WorkingDir: "{app}"; Description: "Jalankan obs-chat-hub sekarang"; Flags: nowait postinstall skipifsilent unchecked

[Code]
const
  NL = #13#10;
  LauncherName = 'obs-chat-hub-launcher.lua';
  ExeToken = '@OBS_CHAT_HUB_EXE@';
  RegKey = 'Software\obs-chat-hub';

var
  ObsPage: TInputDirWizardPage;
  ObsScriptTarget: String;
  ObsFallbackUsed: Boolean;

{ ---------- Deteksi OBS ---------- }

function LooksLikeObs(const Dir: String): Boolean;
begin
  Result := (Trim(Dir) <> '') and FileExists(AddBackslash(Trim(Dir)) + 'bin\64bit\obs64.exe');
end;

function DetectObsDir(): String;
var
  S: String;
begin
  Result := '';
  if RegQueryStringValue(HKLM64, 'SOFTWARE\OBS Studio', '', S) and LooksLikeObs(S) then
  begin
    Result := S;
    Exit;
  end;
  if RegQueryStringValue(HKCU, 'SOFTWARE\OBS Studio', '', S) and LooksLikeObs(S) then
  begin
    Result := S;
    Exit;
  end;
  S := ExpandConstant('{commonpf64}\obs-studio');
  if LooksLikeObs(S) then
  begin
    Result := S;
    Exit;
  end;
  S := ExpandConstant('{commonpf32}\obs-studio');
  if LooksLikeObs(S) then
  begin
    Result := S;
    Exit;
  end;
  S := ExpandConstant('{commonpf32}\Steam\steamapps\common\OBS Studio');
  if LooksLikeObs(S) then
    Result := S;
end;

function IsProcessRunning(const ImageName: String): Boolean;
var
  Code: Integer;
begin
  Result := Exec(ExpandConstant('{cmd}'),
    '/C tasklist /FI "IMAGENAME eq ' + ImageName + '" /NH | find /I "' + ImageName + '" >nul',
    '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

function CanWriteTo(const Dir: String): Boolean;
var
  Probe: String;
begin
  Result := False;
  if not DirExists(Dir) then
    Exit;
  Probe := AddBackslash(Dir) + '.obs-chat-hub-write-test';
  if SaveStringToFile(Probe, 'x', False) then
  begin
    DeleteFile(Probe);
    Result := True;
  end;
end;

{ ---------- Halaman wizard: lokasi OBS ---------- }

procedure InitializeWizard();
begin
  ObsPage := CreateInputDirPage(wpSelectTasks,
    'Lokasi OBS Studio',
    'Di mana OBS Studio terpasang?',
    'Skrip peluncur akan disalin ke folder scripts OBS. Ubah folder jika OBS Anda terpasang di tempat lain, ' +
    'atau kosongkan kolom untuk memakai folder cadangan.',
    False, '');
  ObsPage.Add('Folder instalasi OBS Studio (berisi bin\64bit\obs64.exe):');
  ObsPage.Values[0] := DetectObsDir();
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := (PageID = ObsPage.ID) and (not WizardIsTaskSelected('obsscript'));
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if CurPageID = ObsPage.ID then
  begin
    if (Trim(ObsPage.Values[0]) <> '') and (not LooksLikeObs(ObsPage.Values[0])) then
    begin
      MsgBox('Folder itu bukan instalasi OBS Studio (bin\64bit\obs64.exe tidak ditemukan).' + NL +
             'Pilih folder yang benar, atau kosongkan kolom untuk memakai folder cadangan.', mbError, MB_OK);
      Result := False;
      Exit;
    end;
    if IsProcessRunning('obs64.exe') then
      MsgBox('OBS Studio sedang berjalan.' + NL +
             'Skrip tetap disalin, tetapi tutup lalu buka OBS lagi sebelum menambahkan skrip di Tools > Scripts.',
             mbInformation, MB_OK);
  end;
end;

{ ---------- Tutup aplikasi lama sebelum menimpa file ---------- }

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Result := '';
  if IsProcessRunning('obs-chat-hub.exe') then
  begin
    Exec(ExpandConstant('{cmd}'),
      '/C curl.exe -s -m 3 -X POST -H "Content-Type: application/json" -d "{}" http://127.0.0.1:3939/api/shutdown >nul 2>nul',
      '', SW_HIDE, ewWaitUntilTerminated, Code);
    Sleep(1500);
    if IsProcessRunning('obs-chat-hub.exe') then
      Exec(ExpandConstant('{cmd}'), '/C taskkill /IM obs-chat-hub.exe /F >nul 2>nul', '', SW_HIDE, ewWaitUntilTerminated, Code);
  end;
end;

{ ---------- Salin skrip Lua ke folder scripts OBS ---------- }

procedure InstallObsScript();
var
  Src, Dest, Dir, Exe: String;
  Raw: AnsiString;
  Content: String;
begin
  ObsScriptTarget := '';
  ObsFallbackUsed := False;
  if not WizardIsTaskSelected('obsscript') then
    Exit;

  Src := ExpandConstant('{app}\obs-scripts\') + LauncherName;
  if not LoadStringFromFile(Src, Raw) then
    Exit;
  Content := String(Raw);

  { Tanam path exe terpasang (garis miring biasa agar aman di string Lua). }
  Exe := ExpandConstant('{app}\obs-chat-hub.exe');
  StringChangeEx(Exe, '\', '/', True);
  StringChangeEx(Content, ExeToken, Exe, True);

  { Utama: folder scripts bawaan OBS. Butuh hak tulis (jalankan installer sebagai administrator). }
  if LooksLikeObs(ObsPage.Values[0]) then
  begin
    Dir := AddBackslash(Trim(ObsPage.Values[0])) + 'data\obs-plugins\frontend-tools\scripts';
    if CanWriteTo(Dir) then
      ObsScriptTarget := Dir;
  end;

  { Cadangan: folder pengguna, selalu bisa ditulis. }
  if ObsScriptTarget = '' then
  begin
    Dir := ExpandConstant('{userappdata}\obs-studio\scripts');
    ForceDirectories(Dir);
    ObsScriptTarget := Dir;
    ObsFallbackUsed := True;
  end;

  Dest := AddBackslash(ObsScriptTarget) + LauncherName;
  if SaveStringToFile(Dest, Content, False) then
    RegWriteStringValue(HKA, RegKey, 'ObsScript', Dest)
  else
    ObsScriptTarget := '';
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    InstallObsScript();
end;

procedure CurPageChanged(CurPageID: Integer);
var
  Info: String;
begin
  if CurPageID <> wpFinished then
    Exit;
  Info := NL + NL + 'Panel kontrol: http://127.0.0.1:3939/skin/' + NL +
          'Folder data Anda: ' + ExpandConstant('{app}\data');
  if ObsScriptTarget <> '' then
  begin
    Info := Info + NL + NL + 'Skrip OBS disalin ke:' + NL + AddBackslash(ObsScriptTarget) + LauncherName +
            NL + 'Di OBS: Tools > Scripts > tanda + > pilih file tersebut.';
    if ObsFallbackUsed then
      Info := Info + NL + '(Folder cadangan dipakai karena folder scripts OBS tidak bisa ditulis. ' +
              'Jalankan installer sebagai administrator untuk menyalin ke folder OBS.)';
  end
  else if WizardIsTaskSelected('obsscript') then
    Info := Info + NL + NL + 'Skrip OBS gagal disalin. File ada di: ' + ExpandConstant('{app}\obs-scripts');
  WizardForm.FinishedLabel.Caption := WizardForm.FinishedLabel.Caption + Info;
end;

{ ---------- Uninstall: data pengguna dipertahankan kecuali Anda memilih menghapus ---------- }

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Script: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    if RegQueryStringValue(HKA, RegKey, 'ObsScript', Script) and (Script <> '') then
      DeleteFile(Script);
    RegDeleteKeyIncludingSubkeys(HKA, RegKey);
  end;
  if CurUninstallStep = usPostUninstall then
  begin
    if (not UninstallSilent) and DirExists(ExpandConstant('{app}\data')) then
      if MsgBox('Hapus juga data Anda (config, suara, tema, log) di:' + NL + ExpandConstant('{app}\data') + ' ?',
                mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
        DelTree(ExpandConstant('{app}\data'), True, True, True);
  end;
end;
