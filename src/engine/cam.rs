//! Le immagini della webcam. L'interfaccia le comprime e le manda qui a blocchi; ogni fotogramma porta
//! il secondo del brano che si stava ascoltando quando è stato ripreso.
//!
//! File: `CSSCAM1\n`, larghezza e altezza (u16), formato (u8: 0 H.264, 1 JPEG), 3 byte liberi; poi per ogni
//! fotogramma: istante (f64), chiave (u8), lunghezza (u32), dati. Tutto little-endian.
use super::{Ctx, Res};
use openh264::{decoder::Decoder, formats::YUVSource};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"CSSCAM1\n";
const HEAD: usize = 16;

pub fn header(w: u16, h: u16, jpeg: bool) -> Vec<u8> {
    let mut b = MAGIC.to_vec();
    b.extend(w.to_le_bytes());
    b.extend(h.to_le_bytes());
    b.extend([jpeg as u8, 0, 0, 0]);
    b
}
/// Una registrazione in corso.
pub struct Tape {
    f: std::io::BufWriter<std::fs::File>,
    pub path: PathBuf,
    n: u64,
}
impl Tape {
    pub fn new(path: &Path, w: u16, h: u16, jpeg: bool) -> Res<Tape> {
        if !(160..=1920).contains(&w) || !(120..=1920).contains(&h) {
            return Err("La webcam manda immagini di una misura che non so usare.".into());
        }
        let mut f = std::io::BufWriter::new(std::fs::File::create(path).ctx("Le immagini della webcam non si salvano")?);
        f.write_all(&header(w, h, jpeg)).ctx("Le immagini della webcam non si salvano")?;
        Ok(Tape { f, path: path.into(), n: 0 })
    }
    /// Un blocco di fotogrammi già nel formato del file.
    pub fn push(&mut self, b: &[u8]) -> Res<()> {
        self.n += b.len() as u64;
        // Due ore a 8 Mbit/s: oltre c'è qualcosa che non va
        if self.n > 7_200_000_000 {
            return Err("Le immagini della webcam occupano troppo spazio.".into());
        }
        self.f.write_all(b).ctx("Le immagini della webcam non si salvano")
    }
    /// Chiude il file. Falso se non c'è neanche un fotogramma.
    pub fn end(mut self) -> Res<bool> {
        self.f.flush().ctx("Le immagini della webcam non si salvano")?;
        Ok(self.n > 13)
    }
}

/// Un'immagine RGB.
#[derive(Clone, Default)]
pub struct Shot {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}
pub struct Reel {
    f: std::fs::File,
    jpeg: bool,
    /// Istante, chiave, posizione, lunghezza
    at: Vec<(f64, bool, u64, u32)>,
    dec: Option<Decoder>,
    /// Ultimo fotogramma decodificato
    last: Option<usize>,
    img: Shot,
}
impl Reel {
    pub fn open(p: &Path) -> Res<Reel> {
        let mut f = std::fs::File::open(p).ctx("Mancano le immagini della webcam")?;
        let size = f.metadata().map_or(0, |m| m.len());
        let mut b = [0u8; HEAD];
        f.read_exact(&mut b).ctx("Le immagini della webcam sono rovinate")?;
        if &b[..8] != MAGIC {
            return Err("Le immagini della webcam sono rovinate.".into());
        }
        let mut at: Vec<(f64, bool, u64, u32)> = vec![];
        let mut pos = HEAD as u64;
        let mut r = std::io::BufReader::new(&mut f);
        let mut k = [0u8; 13];
        // Un file interrotto a metà vale fino all'ultimo fotogramma intero
        while r.read_exact(&mut k).is_ok() {
            let t = f64::from_le_bytes(k[..8].try_into().unwrap_or_default());
            let n = u32::from_le_bytes(k[9..].try_into().unwrap_or_default());
            pos += 13;
            if pos + n as u64 > size || !t.is_finite() || n > 20_000_000 {
                break;
            }
            // Il tempo non torna mai indietro
            let t = at.last().map_or(t, |l| t.max(l.0));
            at.push((t, k[8] != 0, pos, n));
            pos += n as u64;
            if r.seek_relative(n as i64).is_err() {
                break;
            }
        }
        if at.is_empty() {
            return Err("La webcam non ha registrato immagini.".into());
        }
        Ok(Reel { f, jpeg: b[12] == 1, at, dec: None, last: None, img: Shot::default() })
    }
    pub fn range(&self) -> (f64, f64) {
        (self.at[0].0, self.at[self.at.len() - 1].0)
    }
    fn read(&mut self, i: usize) -> Res<Vec<u8>> {
        let (_, _, p, n) = self.at[i];
        let mut b = vec![0; n as usize];
        self.f.seek(SeekFrom::Start(p)).and_then(|_| self.f.read_exact(&mut b)).ctx("Le immagini della webcam non si leggono")?;
        Ok(b)
    }
    /// L'immagine del secondo `t`. Niente se è lontano da tutto quello che è stato ripreso.
    pub fn at(&mut self, t: f64) -> Option<&Shot> {
        let i = self.at.partition_point(|a| a.0 <= t).saturating_sub(1);
        if (self.at[i].0 - t).abs() > 0.7 {
            return None;
        }
        if self.last != Some(i) {
            self.go(i);
        }
        (self.img.w > 0).then_some(&self.img)
    }
    fn go(&mut self, i: usize) {
        if self.jpeg {
            if let Some(m) = self.read(i).ok().and_then(|b| jpeg(&b)) {
                self.img = m;
            }
            self.last = Some(i);
            return;
        }
        let key = (0..=i).rev().find(|k| self.at[*k].1).unwrap_or(0);
        let from = match self.last {
            Some(l) if l < i && key <= l + 1 => l + 1,
            _ => { self.dec = None; key }
        };
        if self.dec.is_none() {
            self.dec = Decoder::new().ok();
        }
        for k in from..=i {
            let Ok(b) = self.read(k) else { continue };
            // Un fotogramma guasto si salta: resta l'immagine di prima
            if let Some(Ok(Some(y))) = self.dec.as_mut().map(|d| d.decode(&b)) {
                if k == i || self.img.w == 0 {
                    let (w, h) = y.dimensions();
                    self.img.px.resize(w * h * 3, 0);
                    (self.img.w, self.img.h) = (w, h);
                    y.write_rgb8(&mut self.img.px);
                }
            }
        }
        self.last = Some(i);
    }
}
fn jpeg(b: &[u8]) -> Option<Shot> {
    use zune_jpeg::{zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions}, JpegDecoder};
    let mut d = JpegDecoder::new_with_options(ZCursor::new(b), DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB));
    let px = d.decode().ok()?;
    let (w, h) = d.dimensions()?;
    (px.len() == w * h * 3).then_some(Shot { w, h, px })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use openh264::{encoder::{Encoder, EncoderConfig, IntraFramePeriod}, formats::{RgbSliceU8, YUVBuffer}, OpenH264API};
    pub fn record(t: f64, key: bool, b: &[u8]) -> Vec<u8> {
        let mut o = t.to_le_bytes().to_vec();
        o.push(key as u8);
        o.extend((b.len() as u32).to_le_bytes());
        o.extend(b);
        o
    }
    /// Un video finto: il grigio cresce con il tempo.
    pub fn fake(p: &Path, from: f64, n: usize) {
        let (w, h) = (320usize, 240usize);
        let mut e = Encoder::with_api_config(OpenH264API::from_source(), EncoderConfig::new().skip_frames(false).intra_frame_period(IntraFramePeriod::from_num_frames(30))).unwrap();
        let mut t = Tape::new(p, w as u16, h as u16, false).unwrap();
        for i in 0..n {
            let px = vec![(40 + 2 * (i % 90)) as u8; w * h * 3];
            let b = e.encode(&YUVBuffer::from_rgb8_source(RgbSliceU8::new(&px, (w, h)))).unwrap();
            t.push(&record(from + i as f64 / 30., i % 30 == 0, &b.to_vec())).unwrap();
        }
        assert!(t.end().unwrap());
    }
    #[test]
    fn rilegge_la_webcam() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("1.cam");
        fake(&p, 5., 90);
        // Un file troncato si legge fino a dove arriva
        let mut b = std::fs::read(&p).unwrap();
        b.truncate(b.len() - 3);
        std::fs::write(&p, b).unwrap();
        let mut r = Reel::open(&p).unwrap();
        assert_eq!(r.at.len(), 89);
        let grey = |r: &mut Reel, t: f64| r.at(t).map(|s| s.px[s.px.len() / 2 / 3 * 3] as i32);
        // In avanti, saltando, e tornando indietro
        for (t, want) in [(5., 40), (5.5, 70), (7., 160), (5.2, 52), (4.6, 40)] {
            let g = grey(&mut r, t).unwrap();
            assert!((g - want).abs() < 8, "{t}: {g} invece di {want}");
        }
        assert!(r.at(3.).is_none() && r.at(9.5).is_none());
        std::fs::write(&p, "altro").unwrap();
        assert!(Reel::open(&p).is_err());
    }
}
