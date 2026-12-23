-- obs-chat-hub-launcher.lua  (v0.6.0)
-- Menjalankan obs-chat-hub.exe saat OBS dibuka dan menutupnya saat OBS ditutup.
-- Pasang lewat: OBS > Tools > Scripts > tombol "+" > pilih file ini. Khusus Windows.
--
-- Lokasi exe dicari otomatis (urutan): 1) path yang ditanam installer, 2) folder skrip ini,
-- 3) folder induk skrip ini. Bisa juga diisi manual di panel skrip.
-- Penutupan: permintaan halus ke aplikasi (log dan session cache tersimpan, proses FFmpeg multistream
-- ditutup), lalu taskkill paksa jika aplikasi belum berhenti dalam beberapa detik.
-- Multistream (opsional): saat streaming OBS dimulai/dihentikan, skrip ini dapat memerintahkan aplikasi
-- menjalankan atau menghentikan semua target multistream.

obs = obslua

local EXE_NAME = "obs-chat-hub.exe"
-- Diganti oleh installer dengan path exe terpasang. Jika masih berbentuk token, diabaikan.
local BAKED_EXE = "@OBS_CHAT_HUB_EXE@"
local API = "http://127.0.0.1:3939"
local SHUTDOWN_URL = API .. "/api/shutdown"

local exe_path = ""
local auto_start = true
local auto_stop = true
local ms_auto_start = false
local ms_auto_stop = true

local function log(level, msg)
  obs.script_log(level, msg)
end

local function file_exists(path)
  if path == nil or path == "" then
    return false
  end
  local f = io.open(path, "rb")
  if f then
    f:close()
    return true
  end
  return false
end

local function detect_exe()
  local candidates = {}
  if BAKED_EXE:sub(1, 1) ~= "@" then
    table.insert(candidates, BAKED_EXE)
  end
  local dir = script_path()
  table.insert(candidates, dir .. EXE_NAME)
  table.insert(candidates, dir .. "../" .. EXE_NAME)
  for _, path in ipairs(candidates) do
    if file_exists(path) then
      return path
    end
  end
  return ""
end

local function is_running()
  local p = io.popen('tasklist /FI "IMAGENAME eq ' .. EXE_NAME .. '" /NH 2>nul')
  if not p then
    return false
  end
  local out = p:read("*a") or ""
  p:close()
  return out:lower():find(EXE_NAME, 1, true) ~= nil
end

local function start_server()
  if not file_exists(exe_path) then
    log(obs.LOG_WARNING, "Lokasi " .. EXE_NAME .. " belum diatur atau file tidak ditemukan.")
    return
  end
  if is_running() then
    log(obs.LOG_INFO, EXE_NAME .. " sudah berjalan.")
    return
  end
  local win_path = exe_path:gsub("/", "\\")
  local dir = win_path:match("^(.*)\\[^\\]*$") or "."
  -- Jalankan di folder exe agar folder skin dan data ditemukan.
  os.execute('start "obs-chat-hub" /MIN /D "' .. dir .. '" "' .. win_path .. '"')
  log(obs.LOG_INFO, "Menjalankan " .. win_path)
end

local function stop_server()
  if not is_running() then
    return
  end
  -- 1) Permintaan halus (curl.exe tersedia di Windows 10/11).
  os.execute('curl.exe -s -m 3 -X POST -H "Content-Type: application/json" -d "{}" ' .. SHUTDOWN_URL .. " >nul 2>nul")
  for _ = 1, 4 do
    if not is_running() then
      log(obs.LOG_INFO, EXE_NAME .. " ditutup dengan halus.")
      return
    end
    os.execute("ping -n 2 127.0.0.1 >nul") -- jeda sekitar 1 detik
  end
  -- 2) Paksa jika masih berjalan.
  os.execute("taskkill /IM " .. EXE_NAME .. " /F >nul 2>nul")
  log(obs.LOG_INFO, EXE_NAME .. " dihentikan paksa.")
end

-- Memanggil API lokal tanpa menunggu (tidak membekukan OBS).
local function api_post(path)
  os.execute('start "" /B curl.exe -s -m 5 -X POST -H "Content-Type: application/json" -d "{}" ' .. API .. path .. " >nul 2>nul")
end

local function on_frontend_event(event)
  if event == obs.OBS_FRONTEND_EVENT_STREAMING_STARTED and ms_auto_start then
    api_post("/api/multistream/start-all")
  elseif event == obs.OBS_FRONTEND_EVENT_STREAMING_STOPPED and ms_auto_stop then
    api_post("/api/multistream/stop-all")
  end
end

function script_description()
  return "Menjalankan dan menghentikan obs-chat-hub.exe otomatis bersama OBS.\n"
    .. "Panel: http://127.0.0.1:3939/skin/"
end

function script_properties()
  local props = obs.obs_properties_create()
  obs.obs_properties_add_path(
    props, "exe_path", "Lokasi " .. EXE_NAME,
    obs.OBS_PATH_FILE, "Executable (*.exe)", nil
  )
  obs.obs_properties_add_bool(props, "auto_start", "Jalankan otomatis saat OBS dibuka")
  obs.obs_properties_add_bool(props, "auto_stop", "Hentikan otomatis saat OBS ditutup")
  obs.obs_properties_add_bool(props, "ms_auto_start", "Multistream: Start All saat streaming OBS dimulai")
  obs.obs_properties_add_bool(props, "ms_auto_stop", "Multistream: Stop All saat streaming OBS berhenti")
  obs.obs_properties_add_button(props, "btn_start", "Start server", function()
    start_server()
    return false
  end)
  obs.obs_properties_add_button(props, "btn_stop", "Stop server", function()
    stop_server()
    return false
  end)
  return props
end

function script_defaults(settings)
  obs.obs_data_set_default_bool(settings, "auto_start", true)
  obs.obs_data_set_default_bool(settings, "auto_stop", true)
  obs.obs_data_set_default_bool(settings, "ms_auto_start", false)
  obs.obs_data_set_default_bool(settings, "ms_auto_stop", true)
  obs.obs_data_set_default_string(settings, "exe_path", detect_exe())
end

local function read_settings(settings)
  exe_path = obs.obs_data_get_string(settings, "exe_path")
  if exe_path == "" then
    exe_path = detect_exe()
  end
  auto_start = obs.obs_data_get_bool(settings, "auto_start")
  auto_stop = obs.obs_data_get_bool(settings, "auto_stop")
  ms_auto_start = obs.obs_data_get_bool(settings, "ms_auto_start")
  ms_auto_stop = obs.obs_data_get_bool(settings, "ms_auto_stop")
end

function script_update(settings)
  read_settings(settings)
end

function script_load(settings)
  read_settings(settings)
  obs.obs_frontend_add_event_callback(on_frontend_event)
  if auto_start then
    start_server()
  end
end

function script_unload()
  obs.obs_frontend_remove_event_callback(on_frontend_event)
  if auto_stop then
    stop_server()
  end
end
