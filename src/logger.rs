//! obs-chat-hub v0.2.0 - logger async: satu baris JSON per pesan ke
//! `data/logs/chat_log_YYYY-MM-DD.jsonl` (append). Task terpisah, sehingga disk yang lambat
//! tidak menghambat jalur real-time.

use std::path::PathBuf;

use chrono::{Local, NaiveDate};
use tokio::fs::{File, OpenOptions};
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::models::ChatMessage;

/// Berhenti sendiri setelah semua `Sender` di-drop dan antrean habis (flush bersih saat shutdown).
pub fn start_chat_logger(mut rx: mpsc::Receiver<ChatMessage>, dir: PathBuf) -> JoinHandle<()> {
    tokio::spawn(async move {
        let _ = tokio::fs::create_dir_all(&dir).await;
        let mut current: Option<(NaiveDate, File)> = None;

        while let Some(msg) = rx.recv().await {
            let line = match serde_json::to_string(&msg) {
                Ok(l) => l,
                Err(e) => {
                    eprintln!("[logger] gagal serialisasi: {e}");
                    continue;
                }
            };

            let today = Local::now().date_naive();
            if current.as_ref().map(|(d, _)| *d) != Some(today) {
                let path = dir.join(format!("chat_log_{}.jsonl", today.format("%Y-%m-%d")));
                match OpenOptions::new().create(true).append(true).open(&path).await {
                    Ok(f) => current = Some((today, f)),
                    Err(e) => {
                        eprintln!("[logger] gagal membuka {}: {e}", path.display());
                        current = None;
                        continue;
                    }
                }
            }

            if let Some((_, file)) = current.as_mut() {
                let mut buf = line.into_bytes();
                buf.push(b'\n');
                if let Err(e) = file.write_all(&buf).await {
                    eprintln!("[logger] gagal menulis: {e}");
                    current = None;
                } else if let Err(e) = file.flush().await {
                    eprintln!("[logger] gagal flush: {e}");
                }
            }
        }

        if let Some((_, mut file)) = current {
            let _ = file.flush().await;
        }
    })
}
