//! obs-chat-hub v0.6.0 - penyelaras paket MPEG-TS.
//!
//! Hasil ingest dibagikan ke banyak consumer FFmpeg. Bila consumer yang lambat tertinggal, potongan
//! yang dibuang harus berupa kelipatan utuh paket TS (188 byte) agar demuxer tidak kehilangan sinkronisasi.

use bytes::Bytes;

pub const TS_PACKET: usize = 188;
const SYNC: u8 = 0x47;
/// 7 paket = 1316 byte, ukuran payload UDP-TS standar.
pub const CHUNK: usize = TS_PACKET * 7;
const MAX_BUFFER: usize = 1 << 20;

#[derive(Default)]
pub struct TsAligner {
    buf: Vec<u8>,
}

impl TsAligner {
    pub fn new() -> Self {
        Self::default()
    }

    /// Menerima potongan byte sembarang; mengembalikan potongan tetap `CHUNK` byte yang tiap paketnya
    /// diawali byte sinkron 0x47. Byte sampah di awal dilewati; kehilangan sinkron dipulihkan sendiri.
    pub fn push(&mut self, data: &[u8]) -> Vec<Bytes> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            if self.buf.len() < CHUNK {
                break;
            }
            let aligned = (0..CHUNK).step_by(TS_PACKET).all(|i| self.buf[i] == SYNC);
            if aligned {
                out.push(Bytes::copy_from_slice(&self.buf[..CHUNK]));
                self.buf.drain(..CHUNK);
            } else {
                // Geser satu byte sampai bertemu rangkaian sinkron yang valid.
                self.buf.drain(..1);
            }
        }
        if self.buf.len() > MAX_BUFFER {
            self.buf.clear();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(packets: usize) -> Vec<u8> {
        (0..packets).flat_map(|n| { let mut p = vec![n as u8; TS_PACKET]; p[0] = SYNC; p }).collect()
    }

    fn concat(chunks: &[Bytes]) -> Vec<u8> {
        chunks.iter().flat_map(|c| c.iter().copied()).collect()
    }

    #[test]
    fn splits_arbitrary_reads_into_whole_chunks_without_loss() {
        let data = stream(70);
        for step in [1, 7, 100, 188, 1000, 1316, 5000] {
            let mut a = TsAligner::new();
            let mut got = Vec::new();
            for part in data.chunks(step) {
                got.extend(a.push(part));
            }
            assert!(got.iter().all(|c| c.len() == CHUNK), "step {step}");
            assert_eq!(concat(&got), data[..got.len() * CHUNK].to_vec(), "step {step}: isi harus identik");
            assert_eq!(got.len(), 10, "70 paket = 10 potongan penuh (step {step})");
        }
    }

    #[test]
    fn skips_garbage_and_resyncs_after_lost_bytes() {
        let mut a = TsAligner::new();
        let mut input = vec![0x00, 0x11, 0x22];
        input.extend(stream(14));
        let got = a.push(&input);
        assert_eq!(got.len(), 2);
        assert!(got.iter().all(|c| (0..7).all(|i| c[i * TS_PACKET] == SYNC)));

        // Satu byte hilang di tengah aliran: setelah beberapa potongan sinkron kembali.
        let mut a = TsAligner::new();
        let mut data = stream(40);
        data.remove(5 * TS_PACKET + 50);
        let got = a.push(&data);
        assert!(!got.is_empty());
        assert!(got.iter().all(|c| c.len() == CHUNK && (0..7).all(|i| c[i * TS_PACKET] == SYNC)), "setiap potongan keluaran selalu selaras");
    }

    #[test]
    fn unsynced_junk_cannot_grow_the_buffer_forever() {
        let mut a = TsAligner::new();
        for _ in 0..50 {
            a.push(&vec![0u8; 100_000]);
        }
        assert!(a.buf.len() <= MAX_BUFFER + CHUNK);
    }
}
