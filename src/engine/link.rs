//! Canzoni da un indirizzo web, con yt-dlp: un programma a parte, scaricato solo se l'utente lo chiede.
use super::{models, Ctx, Prog, Res};
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub struct Link {
    pub dir: PathBuf,
}
/// Vale solo un indirizzo http(s) normale: finisce sulla riga di comando di un altro programma.
pub fn valid(u: &str) -> bool {
    let r = u.strip_prefix("https://").or_else(|| u.strip_prefix("http://"));
    r.is_some_and(|r| r.contains('.') && !r.starts_with(['/', '.', '-']) && u.len() < 2000 && !u.chars().any(|c| c.is_whitespace() || c.is_control() || "\"'<>|^`\\".contains(c)))
}

/// Dal titolo di un video a titolo e artista.
pub fn names(title: &str, artist: &str, channel: &str) -> (String, String) {
    let mut t = String::new();
    let (mut depth, mut inner) = (0, String::new());
    for c in title.chars() {
        match c {
            '(' | '[' => {
                depth += 1;
                inner.clear();
            }
            ')' | ']' if depth > 0 => {
                depth -= 1;
                let l = inner.to_lowercase();
                // Restano le parentesi che fanno parte del titolo
                if !["official", "ufficiale", "video", "audio", "lyric", "testo", "karaoke", "hd", "4k", "remaster", "visual"].iter().any(|k| l.contains(k)) {
                    t += &format!("({inner})");
                }
            }
            c if depth > 0 => inner.push(c),
            c => t.push(c),
        }
    }
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ").replace(" – ", " - ").replace(" — ", " - ");
    let t = t.split(" | ").next().unwrap_or(&t).trim().to_string();
    let ch = channel.trim().trim_end_matches(" - Topic").trim_end_matches("VEVO").trim();
    match t.split_once(" - ") {
        Some((a, b)) if artist.is_empty() || a.trim().eq_ignore_ascii_case(artist) => (b.trim().into(), a.trim().into()),
        _ => (t, if artist.is_empty() { ch.into() } else { artist.into() }),
    }
}

impl Link {
    fn exe(&self) -> PathBuf {
        std::env::var_os("CSS_YTDLP").map(PathBuf::from).unwrap_or_else(|| self.dir.join("yt-dlp.exe"))
    }
    pub fn ready(&self) -> bool {
        self.exe().is_file()
    }
    /// Scarica l'ultima versione, con l'impronta pubblicata da GitHub.
    pub fn install(&self, p: Prog) -> Res<()> {
        if !cfg!(windows) {
            return Err("Il componente per i link si installa solo su Windows.".into());
        }
        let get = |repo: &str, file: &str| -> Res<(String, String, u64)> {
            let e = "GitHub non raggiungibile: controlla la connessione a Internet";
            let mut r = models::agent().get(format!("https://api.github.com/repos/{repo}/releases/latest")).header("Accept", "application/vnd.github+json").call().ctx(e)?;
            if r.status().as_u16() != 200 {
                return Err(format!("{e} (risposta {}).", r.status().as_u16()));
            }
            let v: Value = serde_json::from_str(&r.body_mut().read_to_string().ctx(e)?).ctx(e)?;
            let a = v["assets"].as_array().and_then(|a| a.iter().find(|a| a["name"] == file)).ok_or_else(|| format!("Manca {file} nell'ultima versione."))?;
            let url = a["browser_download_url"].as_str().unwrap_or("").to_string();
            let sha = a["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).unwrap_or("").to_lowercase();
            // È un programma da eseguire: senza impronta non si scarica
            if sha.len() != 64 || !url.starts_with(&format!("https://github.com/{repo}/releases/download/")) {
                return Err(format!("{file} non ha un'impronta verificabile: non lo installo."));
            }
            Ok((url, sha, a["size"].as_u64().unwrap_or(0)))
        };
        let (u, s, n) = get("yt-dlp/yt-dlp", "yt-dlp.exe")?;
        let new = self.dir.join("yt-dlp.nuovo");
        models::fetch(&u, &s, n, &new, "Scarico il componente per i link", &super::part(p, 0., 0.35))?;
        // YouTube richiede anche un interprete JavaScript
        if !self.dir.join("deno.exe").is_file() {
            let (u, s, n) = get("denoland/deno", "deno-x86_64-pc-windows-msvc.zip")?;
            let z = self.dir.join("deno.zip");
            models::fetch(&u, &s, n, &z, "Scarico il componente per i link", &super::part(p, 0.35, 0.97))?;
            super::voice::unzip(&z, &self.dir, |n| (n == "deno.exe").then(|| n.into()))?;
            let _ = std::fs::remove_file(z);
        }
        std::fs::rename(&new, self.exe()).ctx("Componente per i link")?;
        p(1., "Componente pronto")
    }
    pub fn uninstall(&self) -> Res<()> {
        for f in ["yt-dlp.exe", "deno.exe", "deno.zip", "yt-dlp.nuovo"] {
            let f = self.dir.join(f);
            if f.is_file() {
                std::fs::remove_file(f).ctx("Il componente non si elimina")?;
            }
        }
        Ok(())
    }
    fn old(&self) -> bool {
        std::fs::metadata(self.exe()).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_none_or(|d| d.as_secs() > 86_400)
    }

    /// Scarica l'audio di un indirizzo: (file, titolo, artista).
    pub fn fetch(&self, url: &str, p: Prog) -> Res<(PathBuf, String, String)> {
        if !valid(url) {
            return Err("L'indirizzo non è valido: deve cominciare con https://".into());
        }
        if !self.ready() {
            return Err("Prima serve il componente per i link.".into());
        }
        match self.once(url, p) {
            Err(e) if e != super::STOP && !e.starts_with("La canzone") && self.old() && cfg!(windows) => {
                // I siti cambiano spesso: si aggiorna il componente e si riprova una volta
                self.install(&super::part(p, 0., 0.3))?;
                self.once(url, &super::part(p, 0.3, 1.))
            }
            r => r,
        }
    }
    fn once(&self, url: &str, p: Prog) -> Res<(PathBuf, String, String)> {
        let tmp = self.dir.join("scaricati");
        clean(&tmp);
        std::fs::create_dir_all(&tmp).ctx("Cartella non scrivibile")?;
        p(0., "Apro il link")?;
        let mut c = Command::new(self.exe());
        c.args(["--ignore-config", "--no-playlist", "--newline", "--progress", "--no-mtime", "--no-part", "--windows-filenames", "--encoding", "utf-8"])
            .args(["--match-filters", "!is_live & duration <? 1200", "--max-filesize", "300M", "--fixup", "never", "--socket-timeout", "25"])
            // Solo formati che il programma sa leggere senza altri strumenti
            .args(["-f", "bestaudio[ext=m4a]/bestaudio[ext=mp3]/bestaudio[acodec^=mp4a]/best[ext=mp4]/bestaudio[ext=flac]/bestaudio[ext=wav]/bestaudio[ext=ogg]/best"])
            .args(["--progress-template", "download:@@ %(progress.downloaded_bytes)s %(progress.total_bytes,progress.total_bytes_estimate)s"])
            .args(["--print", "after_move:@T %(track,title)s", "--print", "after_move:@A %(artist,creator|)s", "--print", "after_move:@C %(channel,uploader|)s", "--print", "after_move:@F %(filepath)s"])
            .arg("-o")
            .arg(tmp.join("canzone.%(ext)s"))
            .args(["--", url]);
        let old = std::env::var_os("PATH").unwrap_or_default();
        c.env("PATH", std::env::join_paths(std::iter::once(self.dir.clone()).chain(std::env::split_paths(&old))).unwrap_or(old)).env("PYTHONUTF8", "1").env("PYTHONIOENCODING", "utf-8");
        let mut ch = super::voice::hide(&mut c).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ctx("Il componente per i link non parte")?;
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let pipes: Vec<Box<dyn std::io::Read + Send>> = [ch.stdout.take().map(|o| Box::new(o) as _), ch.stderr.take().map(|o| Box::new(o) as _)].into_iter().flatten().collect();
        for r in pipes {
            let tx = tx.clone();
            std::thread::spawn(move || {
                for l in BufReader::new(r).split(b'\n').map_while(Result::ok) {
                    let _ = tx.send(String::from_utf8_lossy(&l).trim().to_string());
                }
            });
        }
        drop(tx);
        let (mut t, mut a, mut c, mut f, mut err, mut skip, mut at) = (String::new(), String::new(), String::new(), None, String::new(), false, 0f32);
        loop {
            match rx.recv_timeout(std::time::Duration::from_millis(300)) {
                Ok(l) => {
                    let g = |x: &str| if x == "NA" { String::new() } else { x.to_string() };
                    if let Some(r) = l.strip_prefix("@@ ") {
                        let mut n = r.split(' ').map(|x| x.parse::<f32>().unwrap_or(0.));
                        let (d, tot) = (n.next().unwrap_or(0.), n.next().unwrap_or(0.));
                        if tot > 0. {
                            at = (d / tot).min(1.);
                        }
                    } else if let Some(r) = l.strip_prefix("@T ") {
                        t = g(r);
                    } else if let Some(r) = l.strip_prefix("@A ") {
                        a = g(r);
                    } else if let Some(r) = l.strip_prefix("@C ") {
                        c = g(r);
                    } else if let Some(r) = l.strip_prefix("@F ") {
                        f = Some(PathBuf::from(r));
                    } else if l.contains("does not pass filter") || l.contains("larger than max-filesize") {
                        skip = true;
                    } else if let Some(r) = l.strip_prefix("ERROR:") {
                        err = r.trim().into();
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => break,
            }
            if let Err(e) = p(at, if at > 0. { "Scarico la canzone" } else { "Apro il link" }) {
                super::voice::kill(&mut ch);
                return Err(e);
            }
        }
        let _ = ch.wait();
        if skip {
            return Err("La canzone dura più di 20 minuti, è una diretta o è troppo grande.".into());
        }
        let f = f.filter(|f| f.starts_with(&tmp) && f.is_file()).ok_or_else(|| {
            let l = err.to_lowercase();
            if l.contains("unsupported url") { "In questa pagina non trovo una canzone da scaricare.".to_string() }
            else if l.contains("private") || l.contains("unavailable") || l.contains("sign in") || l.contains("drm") { format!("Il sito non permette di scaricare questo contenuto. ({})", short(&err)) }
            else { format!("Il link non si apre. {}", short(&err)) }
        })?;
        let (t, a) = names(&t, a.split(',').next().unwrap_or("").trim(), &c);
        Ok((f, t, a))
    }
    pub fn done(&self) {
        clean(&self.dir.join("scaricati"));
    }
}
fn short(s: &str) -> String {
    s.split(". ").next().unwrap_or(s).chars().take(200).collect()
}
/// Toglie solo i file scaricati da qui.
fn clean(d: &Path) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with("canzone.") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn indirizzi() {
        assert!(valid("https://www.youtube.com/watch?v=abc_123-x&t=3s"));
        for u in ["ftp://a.it/x", "--exec=calc", "https://", "https://a.it/ x", "file:///c:/x", "https://a.it/\"&calc", "https://-a.it"] {
            assert!(!valid(u), "{u}");
        }
    }
    #[test]
    fn titoli() {
        let n = |t, a, c| names(t, a, c);
        assert_eq!(n("Tizio Caio - La mia canzone (Official Video) [4K]", "", "TizioVEVO"), ("La mia canzone".into(), "Tizio Caio".into()));
        assert_eq!(n("La mia canzone (Reprise)", "", "Tizio - Topic"), ("La mia canzone (Reprise)".into(), "Tizio".into()));
        assert_eq!(n("La mia canzone", "Tizio", "x"), ("La mia canzone".into(), "Tizio".into()));
    }
    /// Con yt-dlp vero: `CSS_YTDLP=... CSS_LINK=... cargo test link_vero -- --ignored`
    #[test]
    #[ignore]
    fn link_vero() {
        let d = tempfile::tempdir().unwrap();
        let l = Link { dir: d.path().into() };
        let (f, t, a) = l.fetch(&std::env::var("CSS_LINK").unwrap(), &|_, _| Ok(())).unwrap();
        eprintln!("{f:?} {t:?} {a:?} {}", crate::engine::codec::decode(&f).unwrap().0.len());
        assert!(l.fetch("https://example.com/", &|_, _| Ok(())).is_err());
        l.done();
        assert!(!f.exists());
    }
}
