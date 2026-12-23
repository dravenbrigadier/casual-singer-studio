//! Le canzoni su disco: una cartella ciascuna, con audio e `brano.json`.
use super::{codec, dsp::Stereo, fx::Mix, lyrics::Line, midi, melody::Key, melody::Note, score::Score, tune::Choir, tune::Tune, Ctx, Res};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Take {
    pub id: u32,
    pub name: String,
    pub when: u64,
    /// Secondo del brano in cui comincia il file
    pub at: f64,
    /// Durata in secondi
    pub len: f64,
    /// Correzione a mano, in millisecondi (positivo = anticipa la voce)
    pub nudge: f32,
    /// Tonalità della base al momento della ripresa
    pub transpose: i32,
    pub clipped: bool,
    pub score: Option<Score>,
    /// Note modificate a mano
    pub notes: Vec<Note>,
    /// Chi canta, se la ripresa è di una serata
    #[serde(skip_serializing_if = "String::is_empty")]
    pub singer: String,
}
/// La serata: chi deve cantare, chi ha cantato, e i nomi già usati.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Party {
    pub queue: Vec<Turn>,
    pub done: Vec<Turn>,
    pub names: Vec<String>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Turn {
    pub id: u32,
    pub song: String,
    pub title: String,
    pub singer: String,
    /// Voto, quando ha cantato e la canzone ha la melodia
    pub score: Option<u32>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Timbre {
    pub model: String,
    /// 0..1: quanto il risultato somiglia al modello
    pub amount: f32,
}
/// Che cosa sceglie da sola l'IA dopo una ripresa. Quello che è stato deciso a mano non si tocca più.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Auto {
    pub denoise: bool,
    pub dereverb: bool,
    /// Equilibrio, compressore, livello, sibilanti e aria
    pub shape: bool,
}
impl Default for Auto {
    fn default() -> Self {
        Auto { denoise: true, dereverb: true, shape: true }
    }
}
/// Le scelte di lavorazione da usare anche per le altre canzoni.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Plan {
    pub auto: Auto,
    pub mix: Mix,
    pub tune: Tune,
}
impl Plan {
    pub fn of(s: &Song) -> Plan {
        Plan { auto: s.auto.clone(), mix: s.mix.clone(), tune: s.tune.clone() }
    }
    /// I volumi dipendono dalla canzone: restano i suoi.
    pub fn put(&self, s: &mut Song) {
        s.auto = self.auto.clone();
        s.tune = self.tune.clone();
        s.mix = Mix { voice_db: s.mix.voice_db, base_db: s.mix.base_db, choir_db: s.mix.choir_db, ..self.mix.clone() };
    }
}
/// Il controcanto cantato da chi canta: un solo file lungo quanto il brano, che si riempie a tratti.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Second {
    /// Cambia a ogni registrazione
    pub rev: u64,
    /// Tratti registrati, in secondi
    pub spans: Vec<[f64; 2]>,
    /// Tonalità della base quando è stato cantato
    pub transpose: i32,
    /// Quanto intonarlo sulla linea, da 0 a 1
    pub amount: f32,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Song {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub when: u64,
    pub dur: f64,
    pub key: Key,
    pub bpm: f32,
    /// C'è la voce originale (falso per le basi già pronte)
    pub guide: bool,
    pub transpose: i32,
    /// Scelte per le canzoni MIDI (assente per le altre)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub midi: Option<midi::Opts>,
    pub lang: String,
    pub lyrics: Vec<Line>,
    pub takes: Vec<Take>,
    pub active: u32,
    pub tune: Tune,
    pub mix: Mix,
    pub choirs: Vec<Choir>,
    pub timbre: Timbre,
    pub auto: Auto,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub second: Option<Second>,
    /// Com'era prima dell'ultima registrazione: il file è `seconda.prima.flac`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub second_prev: Option<Second>,
    /// L'ultima registrazione si può annullare
    pub second_undo: bool,
    /// Linea da seguire: "midi1".., "terza+", "terza-", "sesta-", "libera"; vuota = la più adatta
    pub second_line: String,
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Nome di cartella valido su Windows.
pub fn slug(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_alphanumeric() || " -_'".contains(c) { c } else { ' ' }).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let t: String = t.chars().take(60).collect();
    let t = t.trim().trim_end_matches('.').to_string();
    let bad = ["con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "lpt1", "lpt2", "lpt3"];
    if t.is_empty() || bad.contains(&t.to_lowercase().as_str()) { format!("Canzone {t}").trim().into() } else { t }
}

pub struct Library {
    pub root: PathBuf,
}
impl Library {
    pub fn dir(&self, id: &str) -> Res<PathBuf> {
        // L'identificativo è il nome della cartella: niente percorsi
        if id.is_empty() || id.contains(['/', '\\', ':']) || id == "." || id == ".." {
            return Err("Canzone non valida.".into());
        }
        Ok(self.root.join(id))
    }
    pub fn list(&self) -> Vec<Song> {
        let mut v: Vec<Song> = std::fs::read_dir(&self.root).into_iter().flatten().flatten().filter_map(|e| self.open(&e.file_name().to_string_lossy()).ok()).collect();
        v.sort_by_key(|s| std::cmp::Reverse(s.when));
        v
    }
    pub fn open(&self, id: &str) -> Res<Song> {
        let b = std::fs::read(self.dir(id)?.join("brano.json")).ctx("Canzone non trovata")?;
        let mut s: Song = serde_json::from_slice(&b).ctx("Il file della canzone è rovinato")?;
        s.id = id.into();
        // Le canzoni aggiunte prima che il programma sapesse aggiustare i nomi
        (s.title, s.artist) = (midi::mend(&s.title), midi::mend(&s.artist));
        Ok(s)
    }
    pub fn save(&self, s: &Song) -> Res<()> {
        let b = serde_json::to_vec(s).ctx("Salvataggio")?;
        codec::write_atomic(&self.dir(&s.id)?.join("brano.json"), |w| std::io::Write::write_all(w, &b))
    }
    pub fn create(&self, title: &str, artist: &str) -> Res<(String, PathBuf)> {
        std::fs::create_dir_all(&self.root).ctx("La cartella delle canzoni non è scrivibile")?;
        let base = slug(&if artist.is_empty() { title.to_string() } else { format!("{artist} - {title}") });
        for n in 1..500 {
            let id = if n == 1 { base.clone() } else { format!("{base} {n}") };
            let d = self.root.join(&id);
            match std::fs::create_dir(&d) {
                Ok(()) => {
                    std::fs::create_dir_all(d.join("riprese")).ctx("La cartella delle canzoni non è scrivibile")?;
                    return Ok((id, d));
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(format!("La cartella delle canzoni non è scrivibile: {e}")),
            }
        }
        Err("Troppe canzoni con lo stesso nome.".into())
    }
    /// Elimina solo i file che appartengono al programma.
    pub fn delete(&self, id: &str) -> Res<()> {
        let d = self.dir(id)?;
        if !d.join("brano.json").is_file() {
            return Err("Canzone non trovata.".into());
        }
        for sub in ["riprese", "."] {
            for e in std::fs::read_dir(d.join(sub)).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n == "melodia.json" || n == "brano.mid" || n.ends_with(".flac") || n.ends_with(".parziale") || n.ends_with(".lavorata.txt") {
                    std::fs::remove_file(e.path()).ctx("La canzone non si elimina")?;
                }
            }
        }
        // Per ultimo: se un file è bloccato la canzone resta in elenco e si può riprovare
        std::fs::remove_file(d.join("brano.json")).ctx("La canzone non si elimina")?;
        let _ = std::fs::remove_dir(d.join("riprese"));
        let _ = std::fs::remove_dir(d);
        Ok(())
    }
    pub fn second_path(&self, id: &str) -> Res<PathBuf> {
        Ok(self.dir(id)?.join("riprese").join("seconda.flac"))
    }
    pub fn take_path(&self, id: &str, take: u32) -> Res<PathBuf> {
        Ok(self.dir(id)?.join("riprese").join(format!("{take}.flac")))
    }
}

pub fn read(p: &Path) -> Res<Stereo> {
    codec::decode(p).map(|x| x.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cartelle() {
        assert_eq!(slug("AC/DC: Live?"), "AC DC Live");
        assert_eq!(slug("nul"), "Canzone nul");
        let d = tempfile::tempdir().unwrap();
        let l = Library { root: d.path().join("a") };
        let (a, p) = l.create("Prova", "").unwrap();
        let (b, _) = l.create("Prova", "").unwrap();
        assert_eq!((a.as_str(), b.as_str()), ("Prova", "Prova 2"));
        l.save(&Song { id: a.clone(), title: "Prova".into(), ..Default::default() }).unwrap();
        std::fs::write(p.join("appunti.txt"), "miei").unwrap();
        assert_eq!(l.list().len(), 1);
        assert!(l.open("../a").is_err());
        l.delete(&a).unwrap();
        assert!(p.join("appunti.txt").exists(), "i file dell'utente restano");
        assert!(l.list().is_empty());
    }
}
