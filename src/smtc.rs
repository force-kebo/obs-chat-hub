//! Pembaca sesi media Windows (SMTC, System Media Transport Controls) untuk Now Playing.
//!
//! Membaca metadata yang dipublikasikan sistem (Spotify Desktop/Web, YouTube, YouTube Music di Chrome/Edge/PWA, dll.)
//! lewat API WinRT resmi `Windows.Media.Control`: tanpa Client ID, tanpa OAuth, tanpa syarat Premium. Hanya MEMBACA;
//! tidak mengirim perintah media, tidak menyentuh proses/jendela/game lain, tanpa hooking atau akses memori.
//!
//! Event-driven: satu thread menunggu (blocking, 0% CPU saat diam) event `SessionsChanged`/`CurrentSessionChanged`
//! (susun ulang langganan) dan `MediaPropertiesChanged`/`PlaybackInfoChanged`/`TimelinePropertiesChanged` per sesi.
//! Setiap event diredam 150 ms lalu data dibaca sekali. Thumbnail dibaca dan diberi tipe hanya saat lagu berganti.
//! Posisi diekstrapolasi oleh konsumen dari waktu pengukuran, jadi tidak ada panggilan Windows per frame/poll.

use std::sync::{Arc, Mutex};

use crate::nowplaying::SmtcData;

#[cfg(not(windows))]
pub fn start(data: Arc<Mutex<SmtcData>>) {
    let mut d = data.lock().unwrap_or_else(|e| e.into_inner());
    d.available = false;
    d.error = Some("Pembaca media Windows (SMTC) hanya tersedia di Windows; pakai sumber Spotify API (Advanced) di platform lain".into());
}

#[cfg(windows)]
pub fn start(data: Arc<Mutex<SmtcData>>) {
    let worker = data.clone();
    let spawned = std::thread::Builder::new().name("smtc".into()).spawn(move || win::run(worker));
    if let Err(e) = spawned {
        let mut d = data.lock().unwrap_or_else(|e| e.into_inner());
        d.available = false;
        d.error = Some(format!("gagal memulai pembaca SMTC: {e}"));
    }
}

#[cfg(windows)]
mod win {
    use std::collections::HashMap;
    use std::sync::mpsc::{channel, Sender};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use windows::Foundation::{EventRegistrationToken, TypedEventHandler};
    use windows::Media::Control::{
        CurrentSessionChangedEventArgs, GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionMediaProperties as Props,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status, MediaPropertiesChangedEventArgs,
        PlaybackInfoChangedEventArgs, SessionsChangedEventArgs, TimelinePropertiesChangedEventArgs,
    };
    use windows::Storage::Streams::DataReader;
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    use crate::nowplaying::{sniff_mime, Cover, SessionInfo, SmtcData, MAX_COVER_BYTES};

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Msg {
        /// Daftar sesi / sesi saat ini berubah: pasang ulang langganan.
        Rebuild,
        /// Metadata, status putar, atau timeline berubah: baca ulang data.
        Update,
    }

    struct Sub {
        session: Session,
        tokens: [EventRegistrationToken; 3],
    }

    fn fail(data: &Arc<Mutex<SmtcData>>, msg: String) {
        let mut d = data.lock().unwrap_or_else(|e| e.into_inner());
        d.available = false;
        d.error = Some(msg);
    }

    pub fn run(data: Arc<Mutex<SmtcData>>) {
        // WinRT butuh apartemen COM di thread ini. Gagal init (mis. sudah terinisialisasi) tidak fatal.
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let manager = match Manager::RequestAsync().and_then(|op| op.get()) {
            Ok(m) => m,
            Err(e) => return fail(&data, format!("SMTC tidak tersedia: {e}")),
        };
        let (tx, rx) = channel::<Msg>();

        let t1 = tx.clone();
        let h1 = TypedEventHandler::<Manager, SessionsChangedEventArgs>::new(move |_, _| {
            let _ = t1.send(Msg::Rebuild);
            Ok(())
        });
        let t2 = tx.clone();
        let h2 = TypedEventHandler::<Manager, CurrentSessionChangedEventArgs>::new(move |_, _| {
            let _ = t2.send(Msg::Rebuild);
            Ok(())
        });
        if let Err(e) = manager.SessionsChanged(&h1).and_then(|_| manager.CurrentSessionChanged(&h2)) {
            return fail(&data, format!("gagal berlangganan event SMTC: {e}"));
        }

        let mut subs: Vec<Sub> = Vec::new();
        let mut covers: HashMap<String, Cover> = HashMap::new();
        let mut ver = 0u64;
        let mut rebuild = true;
        loop {
            if rebuild {
                unsubscribe(&mut subs);
                subscribe(&manager, &tx, &mut subs);
            }
            refresh(&manager, &data, &mut covers, &mut ver);

            // Tunggu event berikutnya (blocking, tanpa polling), lalu redam rentetan event 150 ms.
            let Ok(first) = rx.recv() else { return };
            rebuild = first == Msg::Rebuild;
            for _ in 0..50 {
                match rx.recv_timeout(Duration::from_millis(150)) {
                    Ok(m) => rebuild |= m == Msg::Rebuild,
                    Err(_) => break,
                }
            }
        }
    }

    fn unsubscribe(subs: &mut Vec<Sub>) {
        for s in subs.drain(..) {
            let _ = s.session.RemoveMediaPropertiesChanged(s.tokens[0]);
            let _ = s.session.RemovePlaybackInfoChanged(s.tokens[1]);
            let _ = s.session.RemoveTimelinePropertiesChanged(s.tokens[2]);
        }
    }

    fn subscribe(manager: &Manager, tx: &Sender<Msg>, subs: &mut Vec<Sub>) {
        let Ok(list) = manager.GetSessions() else { return };
        for i in 0..list.Size().unwrap_or(0) {
            let Ok(s) = list.GetAt(i) else { continue };
            let (a, b, c) = (tx.clone(), tx.clone(), tx.clone());
            let ta = s.MediaPropertiesChanged(&TypedEventHandler::<Session, MediaPropertiesChangedEventArgs>::new(move |_, _| {
                let _ = a.send(Msg::Update);
                Ok(())
            }));
            let tb = s.PlaybackInfoChanged(&TypedEventHandler::<Session, PlaybackInfoChangedEventArgs>::new(move |_, _| {
                let _ = b.send(Msg::Update);
                Ok(())
            }));
            let tc = s.TimelinePropertiesChanged(&TypedEventHandler::<Session, TimelinePropertiesChangedEventArgs>::new(move |_, _| {
                let _ = c.send(Msg::Update);
                Ok(())
            }));
            if let (Ok(ta), Ok(tb), Ok(tc)) = (ta, tb, tc) {
                subs.push(Sub { session: s, tokens: [ta, tb, tc] });
            }
        }
    }

    fn filetime_now() -> i64 {
        let ns = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        (ns / 100) as i64 + 116_444_736_000_000_000
    }

    /// (posisi_ms, durasi_ms) pada saat ini; posisi sudah dikoreksi oleh umur pengukuran bila sedang memutar.
    fn timeline(s: &Session, playing: bool) -> (u64, u64) {
        let Ok(tl) = s.GetTimelineProperties() else { return (0, 0) };
        let start = tl.StartTime().map(|t| t.Duration).unwrap_or(0);
        let end = tl.EndTime().map(|t| t.Duration).unwrap_or(0);
        let pos = tl.Position().map(|t| t.Duration).unwrap_or(0);
        let dur_ms = ((end - start).max(0) / 10_000) as u64;
        let mut pos_ms = ((pos - start).max(0) / 10_000) as u64;
        if playing {
            let last = tl.LastUpdatedTime().map(|d| d.UniversalTime).unwrap_or(0);
            if last > 0 {
                let age = (filetime_now() - last).clamp(0, 6 * 3600 * 10_000_000);
                pos_ms += (age / 10_000) as u64;
            }
        }
        if dur_ms > 0 {
            pos_ms = pos_ms.min(dur_ms);
        }
        (pos_ms, dur_ms)
    }

    fn read_thumbnail(props: &Props) -> Option<Vec<u8>> {
        let stream = props.Thumbnail().ok()?.OpenReadAsync().ok()?.get().ok()?;
        let size = stream.Size().ok()? as usize;
        if size == 0 || size > MAX_COVER_BYTES {
            return None;
        }
        let reader = DataReader::CreateDataReader(&stream).ok()?;
        reader.LoadAsync(size as u32).ok()?.get().ok()?;
        let mut buf = vec![0u8; size];
        reader.ReadBytes(&mut buf).ok()?;
        Some(buf)
    }

    fn read_session(s: &Session, old: &HashMap<String, Cover>, next: &mut HashMap<String, Cover>, ver: &mut u64) -> Option<SessionInfo> {
        let app_id = s.SourceAppUserModelId().ok()?.to_string();
        let props = s.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
        let text = |r: windows::core::Result<windows::core::HSTRING>| r.map(|h| h.to_string()).unwrap_or_default();
        let (title, artist, album) = (text(props.Title()), text(props.Artist()), text(props.AlbumTitle()));
        let playing = s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).map(|st| st == Status::Playing).unwrap_or(false);
        let (position_ms, duration_ms) = timeline(s, playing);

        // Thumbnail: dibaca dan diberi tipe SEKALI per lagu (kunci = app + judul + artis + album).
        let key = format!("{app_id}\u{1}{title}\u{1}{artist}\u{1}{album}");
        let mut cover_key = String::new();
        if let Some(c) = old.get(&key) {
            next.insert(key.clone(), c.clone());
            cover_key = key;
        } else if let Some(bytes) = read_thumbnail(&props) {
            if let Some(mime) = sniff_mime(&bytes) {
                *ver += 1;
                next.insert(key.clone(), Cover { ver: *ver, mime, bytes: Arc::new(bytes) });
                cover_key = key;
            }
        }
        Some(SessionInfo { app_id, title, artist, album, playing, position_ms, duration_ms, measured: Instant::now(), cover_key })
    }

    fn refresh(manager: &Manager, data: &Arc<Mutex<SmtcData>>, covers: &mut HashMap<String, Cover>, ver: &mut u64) {
        let current_app = manager.GetCurrentSession().ok().and_then(|s| s.SourceAppUserModelId().ok()).map(|h| h.to_string());
        let mut sessions = Vec::new();
        let mut next: HashMap<String, Cover> = HashMap::new();
        if let Ok(list) = manager.GetSessions() {
            for i in 0..list.Size().unwrap_or(0) {
                if let Ok(s) = list.GetAt(i) {
                    if let Some(info) = read_session(&s, covers, &mut next, ver) {
                        sessions.push(info);
                    }
                }
            }
        }
        *covers = next.clone();
        let mut d = data.lock().unwrap_or_else(|e| e.into_inner());
        d.available = true;
        d.error = None;
        d.sessions = sessions;
        d.current_app = current_app;
        d.covers = next;
    }
}
