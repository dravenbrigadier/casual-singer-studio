//! Il motore: ogni modulo lavora su audio a 44,1 kHz in virgola mobile.
pub mod audio;
pub mod cam;
pub mod chords;
pub mod codec;
pub mod denoise;
pub mod dsp;
pub mod echo;
pub mod fx;
pub mod link;
pub mod lyrics;
pub mod melody;
pub mod midi;
pub mod models;
pub mod onnx;
pub mod pitch;
pub mod project;
pub mod score;
pub mod separate;
pub mod studio;
pub mod tune;
pub mod update;
pub mod video;
pub mod voice;
#[cfg(windows)]
pub mod wasapi;

pub type Res<T> = Result<T, String>;
/// Frequenza di lavoro di tutto il programma.
pub const SR: usize = 44_100;

/// Avanzamento di un lavoro (0..1). Restituisce un errore quando l'utente annulla.
pub type Prog<'a> = &'a (dyn Fn(f32, &str) -> Res<()> + Sync);
pub const STOP: &str = "Annullato.";

/// Eventi verso l'interfaccia.
pub trait Ui: Send + Sync {
    fn emit(&self, event: &str, payload: serde_json::Value);
}

/// Una parte dell'avanzamento: da `a` a `b` di quello principale.
pub fn part<'a>(p: Prog<'a>, a: f32, b: f32) -> impl Fn(f32, &str) -> Res<()> + Sync + 'a {
    move |f, s| p(a + (b - a) * f.clamp(0., 1.), s)
}

pub trait Ctx<T> {
    /// Aggiunge a un errore che cosa si stava facendo.
    fn ctx(self, what: &str) -> Res<T>;
}
impl<T, E: std::fmt::Display> Ctx<T> for Result<T, E> {
    fn ctx(self, what: &str) -> Res<T> {
        self.map_err(|e| format!("{what}: {e}"))
    }
}
