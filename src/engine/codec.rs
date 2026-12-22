//! Lettura (mp3, m4a, flac, wav, ogg, …) e scrittura (wav, flac, mp3).
use super::{dsp::resample, dsp::Stereo, Ctx, Res, SR};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use symphonia::core::{audio::SampleBuffer, codecs::DecoderOptions, errors::Error as SErr, formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions, meta::StandardTagKey, probe::Hint};

#[derive(Default, Clone, Debug)]
pub struct Tags {
    pub title: String,
    pub artist: String,
}

/// Decodifica un file intero, a 44,1 kHz stereo.
pub fn decode(path: &Path) -> Res<(Stereo, Tags)> {
    let f = std::fs::File::open(path).ctx("Il file non si apre")?;
    let mut hint = Hint::new();
    if let Some(e) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(e);
    }
    let bad = "Formato audio non riconosciuto. Vanno bene MP3, M4A/AAC, FLAC, WAV, AIFF, OGG Vorbis";
    let mut p = symphonia::default::get_probe()
        .format(&hint, MediaSourceStream::new(Box::new(f), Default::default()), &FormatOptions { enable_gapless: true, ..Default::default() }, &MetadataOptions::default())
        .ctx(bad)?;
    let mut tags = Tags::default();
    let mut take = |m: &symphonia::core::meta::MetadataRevision| {
        for t in m.tags() {
            match t.std_key {
                Some(StandardTagKey::TrackTitle) => tags.title = t.value.to_string(),
                Some(StandardTagKey::Artist) => tags.artist = t.value.to_string(),
                _ => {}
            }
        }
    };
    if let Some(m) = p.metadata.get().as_ref().and_then(|m| m.current()) {
        take(m);
    }
    if let Some(m) = p.format.metadata().current() {
        take(m);
    }
    let mut fmt = p.format;
    let tr = fmt.tracks().iter().find(|t| t.codec_params.sample_rate.is_some()).or(fmt.default_track()).ok_or("Il file non contiene audio.")?;
    let id = tr.id;
    let mut dec = symphonia::default::get_codecs().make(&tr.codec_params, &DecoderOptions::default()).ctx(bad)?;
    let (mut l, mut r, mut rate) = (vec![], vec![], 0u32);
    let mut buf: Option<SampleBuffer<f32>> = None;
    let mut errors = 0;
    loop {
        let pk = match fmt.next_packet() {
            Ok(p) => p,
            Err(SErr::IoError(_)) | Err(SErr::ResetRequired) => break,
            Err(e) => return Err(format!("Lettura interrotta: {e}")),
        };
        if pk.track_id() != id {
            continue;
        }
        match dec.decode(&pk) {
            Ok(a) => {
                let spec = *a.spec();
                if rate == 0 {
                    rate = spec.rate;
                }
                let need = a.capacity() as u64;
                if buf.as_ref().is_none_or(|b| b.capacity() < need as usize * spec.channels.count()) {
                    buf = Some(SampleBuffer::new(need, spec));
                }
                let Some(b) = buf.as_mut() else { continue };
                b.copy_interleaved_ref(a);
                let c = spec.channels.count().max(1);
                for f in b.samples().chunks_exact(c) {
                    let (mut x, mut y) = (f[0], if c > 1 { f[1] } else { f[0] });
                    // 5.1: il canale centrale contiene spesso la voce
                    if c >= 3 {
                        x += 0.707 * f[2];
                        y += 0.707 * f[2];
                    }
                    l.push(x);
                    r.push(y);
                }
            }
            Err(SErr::DecodeError(_)) if errors < 200 => errors += 1,
            Err(e) => return Err(format!("Il file è danneggiato: {e}")),
        }
    }
    if l.len() < 1000 || rate == 0 {
        return Err("Il file non contiene audio leggibile.".into());
    }
    let rate = rate as usize;
    Ok((Stereo::new(resample(&l, rate, SR), resample(&r, rate, SR)), tags))
}

/// WAV a 32 bit in virgola mobile: il formato di lavoro del progetto.
pub fn write_wav(path: &Path, s: &Stereo) -> Res<()> {
    write_atomic(path, |w| {
        w.write_all(&wav_header(s.len(), 2, 32, SR as u32))?;
        let mut b = Vec::with_capacity(1 << 16);
        for (l, r) in s.l.iter().zip(&s.r) {
            b.extend_from_slice(&l.to_le_bytes());
            b.extend_from_slice(&r.to_le_bytes());
            if b.len() >= 1 << 16 {
                w.write_all(&b)?;
                b.clear();
            }
        }
        w.write_all(&b)
    })
}

pub fn wav_header(frames: usize, ch: u16, bits: u16, rate: u32) -> Vec<u8> {
    let data = (frames * ch as usize * bits as usize / 8) as u32;
    let mut h = Vec::with_capacity(44);
    h.extend_from_slice(b"RIFF");
    h.extend_from_slice(&(36 + data).to_le_bytes());
    h.extend_from_slice(b"WAVEfmt ");
    h.extend_from_slice(&16u32.to_le_bytes());
    h.extend_from_slice(&(if bits == 32 { 3u16 } else { 1 }).to_le_bytes());
    h.extend_from_slice(&ch.to_le_bytes());
    h.extend_from_slice(&rate.to_le_bytes());
    h.extend_from_slice(&(rate * ch as u32 * bits as u32 / 8).to_le_bytes());
    h.extend_from_slice(&(ch * bits / 8).to_le_bytes());
    h.extend_from_slice(&bits.to_le_bytes());
    h.extend_from_slice(b"data");
    h.extend_from_slice(&data.to_le_bytes());
    h
}

/// Legge un WAV scritto da `write_wav` (veloce); gli altri passano da `decode`.
pub fn read_wav(path: &Path) -> Res<Stereo> {
    let mut f = std::fs::File::open(path).ctx("Manca un file del progetto")?;
    let mut h = [0u8; 44];
    f.read_exact(&mut h).ctx("File audio incompleto")?;
    if &h[..4] != b"RIFF" || h[20] != 3 || h[22] != 2 || u32::from_le_bytes([h[24], h[25], h[26], h[27]]) != SR as u32 {
        return decode(path).map(|x| x.0);
    }
    f.seek(SeekFrom::Start(44)).ctx("File audio incompleto")?;
    let mut b = vec![];
    f.read_to_end(&mut b).ctx("File audio incompleto")?;
    let mut s = Stereo { l: Vec::with_capacity(b.len() / 8), r: Vec::with_capacity(b.len() / 8) };
    for c in b.chunks_exact(8) {
        s.l.push(f32::from_le_bytes([c[0], c[1], c[2], c[3]]));
        s.r.push(f32::from_le_bytes([c[4], c[5], c[6], c[7]]));
    }
    Ok(s)
}

/// Scrive accanto e sostituisce solo a lavoro finito.
pub fn write_atomic(path: &Path, f: impl FnOnce(&mut std::io::BufWriter<std::fs::File>) -> std::io::Result<()>) -> Res<()> {
    let tmp = path.with_extension("parziale");
    let r = (|| {
        let mut w = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        f(&mut w)?;
        w.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r.map_err(|e| format!("Non riesco a scrivere {}: {e}", path.display()))
}

fn i16s(s: &Stereo) -> Vec<i16> {
    // Dither triangolare: evita la distorsione dei passaggi piano
    let mut z = 0x2545_f491u32;
    let mut rnd = || {
        z ^= z << 13;
        z ^= z >> 17;
        z ^= z << 5;
        z as f32 / u32::MAX as f32
    };
    let mut o = Vec::with_capacity(s.len() * 2);
    for (l, r) in s.l.iter().zip(&s.r) {
        for v in [l, r] {
            let d = rnd() - rnd();
            o.push((v * 32767. + if *v == 0. { 0. } else { d }).round().clamp(-32768., 32767.) as i16);
        }
    }
    o
}

fn flac(d: &[i32], ch: usize, bits: usize) -> Res<Vec<u8>> {
    use flacenc::{component::BitRepr, error::Verify};
    let e = |x: &dyn std::fmt::Debug| format!("Codifica FLAC non riuscita: {x:?}");
    let c = flacenc::config::Encoder::default().into_verified().map_err(|x| e(&x))?;
    let st = flacenc::encode_with_fixed_block_size(&c, flacenc::source::MemSource::from_samples(d, ch, bits, SR), c.block_size).map_err(|x| e(&x))?;
    let mut o = flacenc::bitsink::ByteSink::new();
    st.write(&mut o).map_err(|x| e(&x))?;
    let mut b = o.as_slice().to_vec();
    // Il blocco minimo non deve contare l'ultimo, più corto: alcuni lettori rifiutano il file
    if b.len() > 12 {
        b.copy_within(10..12, 8);
    }
    Ok(b)
}

/// Formato di lavoro del progetto: FLAC a 16 bit, mono per la voce.
/// (Oltre i 16 bit il codificatore non comprime e produce file enormi.)
pub fn keep(path: &Path, s: &Stereo) -> Res<()> {
    let b = if s.l == s.r {
        flac(&i16s(s).into_iter().step_by(2).map(i32::from).collect::<Vec<_>>(), 1, 16)?
    } else {
        flac(&i16s(s).into_iter().map(i32::from).collect::<Vec<_>>(), 2, 16)?
    };
    write_atomic(path, |w| w.write_all(&b))
}

/// Esporta nel formato indicato dall'estensione: wav, flac o mp3 (320 kbit/s).
pub fn export(path: &Path, s: &Stereo, tags: &Tags) -> Res<()> {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
        "wav" => {
            let d = i16s(s);
            write_atomic(path, |w| {
                w.write_all(&wav_header(s.len(), 2, 16, SR as u32))?;
                d.iter().try_for_each(|v| w.write_all(&v.to_le_bytes()))
            })
        }
        "flac" => {
            write_atomic(path, |w| w.write_all(&flac(&i16s(s).into_iter().map(i32::from).collect::<Vec<_>>(), 2, 16).map_err(std::io::Error::other)?))
        }
        "mp3" => {
            use mp3lame_encoder::{Builder, DualPcm, FlushNoGap, Id3Tag};
            let e = |e: &dyn std::fmt::Display| format!("Codifica MP3 non riuscita: {e}");
            let mut b = Builder::new().ok_or("Codifica MP3 non disponibile.")?;
            b.set_num_channels(2).map_err(|x| e(&x))?;
            b.set_sample_rate(SR as u32).map_err(|x| e(&x))?;
            b.set_brate(mp3lame_encoder::Birtate::Kbps320).map_err(|x| e(&x))?;
            b.set_quality(mp3lame_encoder::Quality::Best).map_err(|x| e(&x))?;
            let _ = b.set_id3_tag(Id3Tag { title: tags.title.as_bytes(), artist: tags.artist.as_bytes(), album: b"", album_art: &[], year: b"", comment: b"Casual Singer Studio" });
            let mut enc = b.build().map_err(|x| e(&x))?;
            let d = i16s(s);
            let (l, r): (Vec<i16>, Vec<i16>) = d.chunks_exact(2).map(|c| (c[0], c[1])).unzip();
            let mut out = Vec::with_capacity(mp3lame_encoder::max_required_buffer_size(l.len()) + 7200);
            for (a, b) in l.chunks(1152 * 64).zip(r.chunks(1152 * 64)) {
                out.reserve(mp3lame_encoder::max_required_buffer_size(a.len()));
                let n = enc.encode(DualPcm { left: a, right: b }, out.spare_capacity_mut()).map_err(|x| e(&x))?;
                // SAFETY: il codificatore ha appena scritto `n` byte nella capacità libera
                unsafe { out.set_len(out.len() + n) };
            }
            out.reserve(7200);
            let n = enc.flush::<FlushNoGap>(out.spare_capacity_mut()).map_err(|x| e(&x))?;
            // SAFETY: come sopra
            unsafe { out.set_len(out.len() + n) };
            write_atomic(path, |w| w.write_all(&out))
        }
        _ => Err("Scegli un nome che finisca con .mp3, .flac o .wav".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::dsp::rms;
    #[test]
    fn scrive_e_rilegge() {
        let d = tempfile::tempdir().unwrap();
        let x: Vec<f32> = (0..88200).map(|i| (i as f32 * 0.05).sin() * 0.4).collect();
        let s = Stereo::new(x.clone(), x.iter().map(|v| v * 0.5).collect());
        for e in ["wav", "flac", "mp3"] {
            let p = d.path().join(format!("a.{e}"));
            export(&p, &s, &Tags { title: "Prova".into(), artist: "Io".into() }).unwrap();
            let (y, t) = decode(&p).unwrap_or_else(|x| panic!("{e}: {x}"));
            assert!((y.len() as i64 - 88200).abs() < 2500, "{e} {}", y.len());
            assert!((rms(&y.l) - rms(&s.l)).abs() < 0.01, "{e}");
            assert!((rms(&y.r) - rms(&s.r)).abs() < 0.01, "{e}");
            if e == "mp3" {
                assert_eq!(t.title, "Prova");
            }
        }
        // Voce rumorosa con attacchi improvvisi: nessun campione perso
        let p = d.path().join("p.flac");
        let mut z = 1u32;
        let n: Vec<f32> = (0..200_000).map(|i| { z = z.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (z as f32 / u32::MAX as f32 - 0.5) * if i % 30_000 < 9_000 { 1.6 } else { 0.001 } }).collect();
        keep(&p, &Stereo::from_mono(&n)).unwrap();
        let y = decode(&p).unwrap().0.l;
        assert_eq!(y.len(), n.len());
        assert!(y.iter().zip(&n).all(|(a, b)| (a - b).abs() < 1e-4));
        for t in [s.clone(), Stereo::from_mono(&x)] {
            keep(&p, &t).unwrap();
            let y = decode(&p).unwrap().0;
            assert_eq!(y.len(), t.len());
            assert!(y.r.iter().zip(&t.r).all(|(a, b)| (a - b).abs() < 1e-4));
            assert!(std::fs::metadata(&p).unwrap().len() < 88200 * 4);
        }
        let p = d.path().join("p.wav");
        write_wav(&p, &s).unwrap();
        assert_eq!(read_wav(&p).unwrap().l, s.l);
    }
}
