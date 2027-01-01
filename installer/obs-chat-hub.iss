; obs-chat-hub - installer sekali klik (Inno Setup 6)
; Build: jalankan installer\build-release.ps1 (otomatis menyusun paket lalu memanggil ISCC dan mengirim /DAppVersion
; dari Cargo.toml, jadi nomor versi hanya ada di satu tempat).
; Manual: ISCC.exe /DAppVersion="0.8.5" /DStageDir="C:\jalur\dist\obs-chat-hub-0.8.5" /DOutDir="C:\jalur\dist" installer\obs-chat-hub.iss
;
; Paket hanya berisi: exe release (hasil optimasi), skin, skrip Lua OBS (scripts\), dokumentasi, config awal.
; Folder data pengguna (config, suara, tema, log) TIDAK pernah ditimpa atau dihapus saat update.
; Semua *.lua SELALU dipasang ke {app}\scripts (tanpa [Tasks]). Task "obsscript" hanya salinan tambahan ke
; %APPDATA%\obs-studio\basic\scripts, dan dilewati tanpa error bila folder %APPDATA%\obs-studio tidak ada.

#define AppName "obs-chat-hub"
#define AppPublisher "Nutssyolo"
; Versi dikirim oleh build-release.ps1 (/DAppVersion=...). Nilai di bawah hanya cadangan untuk ISCC manual
; tanpa /DAppVersion; samakan dengan Cargo.toml.
#ifndef AppVersion
  #define AppVersion "0.8.5"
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
; Tercentang secara default. Dilewati (tanpa error) jika %APPDATA%\obs-studio tidak ada. Lihat InstallObsScript.
Name: "obsscript"; Description: "Salin skrip Lua ke OBS Studio (%APPDATA%\obs-studio\basic\scripts) jika OBS terdeteksi"

[InstallDelete]
; Skin bukan data pengguna: dibersihkan agar tidak ada sisa file versi lama. Tema pribadi ada di data\themes.
Type: filesandordirs; Name: "{app}\skin"
Type: filesandordirs; Name: "{app}\scripts"
; Folder lama (v0.7.0 dan sebelumnya).
Type: filesandordirs; Name: "{app}\obs-scripts"
Type: filesandordirs; Name: "{app}\docs"

[Dirs]
Name: "{app}\data"; Flags: uninsneveruninstall
Name: "{app}\data\sounds"; Flags: uninsneveruninstall
Name: "{app}\data\themes"; Flags: uninsneveruninstall
Name: "{app}\data\logs"; Flags: uninsneveruninstall

[Files]
Source: "{#StageDir}\obs-chat-hub.exe"; DestDir: "{app}"; Flags: ignoreversion
; Seluruh skin\ (termasuk now-playing.html/.css/.js, spotify.js, obs-script.*) ikut lewat baris ini.
Source: "{#StageDir}\skin\*"; DestDir: "{app}\skin"; Flags: ignoreversion recursesubdirs createallsubdirs
; Wajib: semua *.lua selalu masuk {app}\scripts, tanpa Tasks, apa pun pilihan pengguna.
Source: "{#StageDir}\scripts\*.lua"; DestDir: "{app}\scripts"; Flags: ignoreversion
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
  // File hasil salinan di folder scripts OBS; kosong jika tidak disalin.
  ObsScriptTarget: String;
  // Alasan salinan dilewati (ditampilkan di halaman akhir).
  ObsCopyNote: String;

function IsProcessRunning(const ImageName: String): Boolean;
var
  Code: Integer;
begin
  Result := Exec(ExpandConstant('{cmd}'),
    '/C tasklist /FI "IMAGENAME eq ' + ImageName + '" /NH | find /I "' + ImageName + '" >nul',
    '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

// ---------- Tutup aplikasi lama sebelum menimpa file ----------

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

// ---------- Salin skrip Lua ke %APPDATA%\obs-studio\basic\scripts (opsional, aman dilewati) ----------
// Skrip SELALU sudah ada di folder scripts di dalam folder aplikasi (bagian Files, tanpa Tasks).
// Prosedur ini hanya salinan tambahan.

procedure InstallObsScript();
var
  Src, Dest, ObsRoot, Dir, Exe: String;
  Raw: AnsiString;
  Content: String;
begin
  ObsScriptTarget := '';
  ObsCopyNote := '';
  if not WizardIsTaskSelected('obsscript') then
    Exit;

  ObsRoot := ExpandConstant('{userappdata}\obs-studio');
  if not DirExists(ObsRoot) then
  begin
    ObsCopyNote := 'Folder ' + ObsRoot + ' tidak ditemukan (OBS belum terpasang, versi portabel, atau di drive lain), ' +
                   'jadi salinan ke OBS dilewati. Ini bukan kesalahan.';
    Exit;
  end;

  Src := ExpandConstant('{app}\scripts\') + LauncherName;
  if not LoadStringFromFile(Src, Raw) then
  begin
    ObsCopyNote := 'File skrip tidak terbaca di ' + Src + ', jadi salinan ke OBS dilewati.';
    Exit;
  end;
  Content := String(Raw);

  // OBS sedang berjalan: minta keputusan. Mode senyap tidak boleh bertanya, jadi dilewati.
  if IsProcessRunning('obs64.exe') then
  begin
    if WizardSilent() then
    begin
      ObsCopyNote := 'OBS Studio sedang berjalan, jadi salinan ke OBS dilewati (mode senyap).';
      Exit;
    end;
    if MsgBox('OBS Studio (obs64.exe) sedang berjalan.' + NL + NL +
              'Menyalin skrip saat OBS terbuka aman, tetapi OBS baru memuatnya setelah ditutup lalu dibuka lagi.' + NL + NL +
              'Ya = tetap salin ke OBS.' + NL +
              'Tidak = lewati (skrip tetap ada di folder aplikasi).',
              mbConfirmation, MB_YESNO or MB_DEFBUTTON2) <> IDYES then
    begin
      ObsCopyNote := 'Salinan ke OBS dilewati atas pilihan Anda karena OBS sedang berjalan.';
      Exit;
    end;
  end;

  // Tanam path exe terpasang (garis miring biasa agar aman di string Lua).
  Exe := ExpandConstant('{app}\obs-chat-hub.exe');
  StringChangeEx(Exe, '\', '/', True);
  StringChangeEx(Content, ExeToken, Exe, True);

  Dir := ObsRoot + '\basic\scripts';
  if not ForceDirectories(Dir) then
  begin
    ObsCopyNote := 'Folder ' + Dir + ' tidak bisa dibuat, jadi salinan ke OBS dilewati.';
    Exit;
  end;
  Dest := AddBackslash(Dir) + LauncherName;
  if SaveStringToFile(Dest, Content, False) then
  begin
    ObsScriptTarget := Dest;
    RegWriteStringValue(HKA, RegKey, 'ObsScript', Dest);
  end
  else
    ObsCopyNote := 'Gagal menulis ' + Dest + ', jadi salinan ke OBS dilewati.';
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
          'Folder data Anda: ' + ExpandConstant('{app}\data') + NL + NL +
          'Skrip Lua OBS (selalu terpasang):' + NL + ExpandConstant('{app}\scripts\') + LauncherName;
  if ObsScriptTarget <> '' then
    Info := Info + NL + NL + 'Salinan untuk OBS:' + NL + ObsScriptTarget
  else if ObsCopyNote <> '' then
    Info := Info + NL + NL + 'Catatan: ' + ObsCopyNote;
  Info := Info + NL + NL + 'Di OBS: Tools > Scripts > tanda + > pilih file skrip tersebut ' +
          '(menyalin file saja belum mendaftarkannya di OBS). Atau pakai tombol "Copy Lua Script Path" di panel kontrol.';
  WizardForm.FinishedLabel.Caption := WizardForm.FinishedLabel.Caption + Info;
end;

// ---------- Uninstall: data pengguna dipertahankan kecuali Anda memilih menghapus ----------

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Script: String;
  Remove: Boolean;
begin
  if CurUninstallStep = usUninstall then
  begin
    if RegQueryStringValue(HKA, RegKey, 'ObsScript', Script) and (Script <> '') and FileExists(Script) then
    begin
      Remove := True;
      if IsProcessRunning('obs64.exe') then
      begin
        // OBS terbuka: bisa saja skrip sedang dimuat. Senyap = jangan hapus; interaktif = tanya (bawaan: biarkan).
        if UninstallSilent then
          Remove := False
        else
          Remove := MsgBox('OBS Studio (obs64.exe) sedang berjalan dan mungkin memakai skrip:' + NL + Script + NL + NL +
                           'Ya = hapus file skrip itu sekarang.' + NL +
                           'Tidak = biarkan (hapus sendiri nanti setelah OBS ditutup).',
                           mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES;
      end;
      if Remove then
        DeleteFile(Script);
    end;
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
