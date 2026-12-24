//! Banco di prova da riga di comando: esegue una parte del motore su un file, oppure lo mostra nel
//! browser con `banco serve <porta> <cartella dati>` (interfaccia vera, motore vero, senza Tauri).
use singer::engine::*;
use std::path::Path;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::{mpsc, Arc, Mutex};
#[derive(Default)]
struct Page(Mutex<Vec<mpsc::Sender<String>>>);
impl Ui for Page {
    fn emit(&self, e: &str, v: serde_json::Value) {
        let m = serde_json::json!([e, v]).to_string();
        self.0.lock().unwrap().retain(|t| t.send(m.clone()).is_ok());
    }
}
fn serve(port: u16, dir: &Path) -> Res<()> {
    let page = Arc::new(Page::default());
    let st = studio::Studio::new(page.clone(), dir.join("conf"), dir.join("dati"), dir.join("canzoni"));
    // Solo da questo computer
    let l = std::net::TcpListener::bind(("127.0.0.1", port)).ctx("porta")?;
    eprintln!("http://127.0.0.1:{port}");
    for c in l.incoming().flatten() {
        let (page, st) = (page.clone(), st.clone());
        std::thread::spawn(move || -> std::io::Result<()> {
            let mut r = BufReader::new(c.try_clone()?);
            let mut w = c;
            let mut h = String::new();
            r.read_line(&mut h)?;
            let path = h.split(' ').nth(1).unwrap_or("/").to_string();
            let mut len = 0;
            loop {
                let mut l = String::new();
                if r.read_line(&mut l)? <= 2 {
                    break;
                }
                if let Some(v) = l.to_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap_or(0);
                }
            }
            let mut b = vec![0; len];
            r.read_exact(&mut b)?;
            if path == "/events" {
                let (t, x) = mpsc::channel();
                page.0.lock().unwrap().push(t);
                w.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n\r\n")?;
                for m in x {
                    w.write_all(format!("data: {m}\n\n").as_bytes())?;
                }
                return Ok(());
            }
            let (ty, body) = if path == "/film" {
                ("application/json", serde_json::to_vec(&match st.film(&b) { Ok(()) => serde_json::json!({ "ok": null }), Err(e) => serde_json::json!({ "error": e }) }).unwrap_or_default())
            } else if path == "/call" {
                let v: serde_json::Value = serde_json::from_slice(&b).unwrap_or_default();
                let r = st.call(v["cmd"].as_str().unwrap_or(""), v["args"].clone());
                ("application/json", serde_json::to_vec(&match r { Ok(v) => serde_json::json!({ "ok": v }), Err(e) => serde_json::json!({ "error": e }) }).unwrap_or_default())
            } else {
                let p = if path == "/" { "index.html".into() } else { path.trim_start_matches('/').replace("..", "") };
                let ty = match p.rsplit('.').next() { Some("html") => "text/html", Some("js") => "text/javascript", Some("css") => "text/css", Some("svg") => "image/svg+xml", Some("woff2") => "font/woff2", _ => "application/octet-stream" };
                (ty, std::fs::read(Path::new("ui").join(p)).unwrap_or_default())
            };
            w.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: {ty}\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes())?;
            w.write_all(&body)
        });
    }
    Ok(())
}
fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().collect();
    let p: Prog = &|f, s| { eprint!("\r{s} {:.0}%   ", f * 100.); Ok(()) };
    match a[1].as_str() {
        "serve" => return serve(a[2].parse().unwrap(), Path::new(&a[3])),
        "mdx" => {
            let m = separate::Mdx { n_fft: a[3].parse().unwrap(), dim_f: a[4].parse().unwrap(), dim_t: a[5].parse().unwrap(), gain: 1. };
            let net = onnx::Net::load(Path::new(&a[2]))?;
            let (x, _) = codec::decode(Path::new(&a[6]))?;
            let y = separate::run(&net, m, &x, false, p, "separo")?;
            codec::write_wav(Path::new(&a[7]), &y)?;
        }
        "clean" => {
            let (x, _) = codec::decode(Path::new(&a[2]))?;
            let y = denoise::clean(&x.mono(), a[4].parse().unwrap(), p)?;
            codec::write_wav(Path::new(&a[3]), &dsp::Stereo::from_mono(&y))?;
        }
        "eco" => {
            let x = codec::decode(Path::new(&a[2]))?.0.mono();
            let t = std::time::Instant::now();
            let y = echo::dry(&x, a[4].parse().unwrap(), p)?;
            println!("\n{:.1}s di voce in {:.2}s", x.len() as f32 / 44100., t.elapsed().as_secs_f32());
            codec::write_wav(Path::new(&a[3]), &dsp::Stereo::from_mono(&y))?;
        }
        // Gli accordi di un MIDI: dalle note e dal suono, uno accanto all'altro
        "accordi" => {
            let show = |c: &[chords::Chord]| c.iter().map(|c| format!("{:.1} {}{}", c.start, melody::NAMES[c.root as usize], c.kind)).collect::<Vec<_>>().join("  ");
            let f = Path::new(&a[2]);
            if midi::is_midi(f) {
                let m = midi::parse(&std::fs::read(f).ctx("file")?)?;
                let o = midi::Opts { melody: m.guess, harmony: m.harmony, ..Default::default() };
                let b = m.render(&o, 0, p)?.0.mono();
                let k = melody::key(&b, None);
                let (x, y) = (chords::find(&m.frames(&o), &k), chords::find(&chords::listen(&b, k.cents), &k));
                println!("\n{}\nnote:  {}\nsuono: {}", k.name(), show(&x), show(&y));
                let at = |c: &[chords::Chord], t: f64| c.iter().find(|c| t >= c.start && t < c.end).map(|c| (c.root, c.kind == "m"));
                let n = (m.dur * 10.) as usize;
                println!("d'accordo {:.0}%", 100. * (0..n).filter(|i| at(&x, *i as f64 / 10.) == at(&y, *i as f64 / 10.)).count() as f64 / n as f64);
            } else {
                let b = codec::decode(f)?.0.mono();
                let t = std::time::Instant::now();
                let k = melody::key(&b, None);
                println!("\n{} {:?}\n{}", k.name(), t.elapsed(), show(&chords::find(&chords::listen(&b, k.cents), &k)));
            }
        }
        "pitch" => {
            let (x, _) = codec::decode(Path::new(&a[2]))?;
            println!("{}", serde_json::to_string(&pitch::detect(&x.mono())?.midi).unwrap());
        }
        "testo" => {
            let (x, _) = codec::decode(Path::new(&a[3]))?;
            let m = x.mono();
            let c = pitch::detect(&m)?;
            let t = std::time::Instant::now();
            let mut w = lyrics::Whisper::load(Path::new(&a[2]))?;
            let (l, r) = w.song(&m, &c, a.get(4).map(|s| s.as_str()), p)?;
            println!("\nlingua {l}, {:.1}s", t.elapsed().as_secs_f32());
            for x in r { println!("{:.2}-{:.2} {}", x.start, x.end, x.words.iter().map(|w| format!("{}@{:.2}", w.text, w.start)).collect::<Vec<_>>().join(" ")); }
        }
        "stona" => {
            // Finge un cantante impreciso: ogni nota sbagliata a caso fino a 90 centesimi
            let x = codec::decode(Path::new(&a[2]))?.0.mono();
            let c = pitch::detect(&x)?;
            let mut n = melody::notes(&c);
            let mut z = 7u32;
            for q in n.iter_mut() {
                z = z.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                q.to = q.midi + (z as f32 / u32::MAX as f32 - 0.5) * 1.8;
            }
            let y = tune::shift(&x, &c, &tune::shifts(&c, &n, &tune::Tune { amount: 1., steady: 0., vibrato: 1., speed: 40., ..Default::default() }), 1.);
            codec::write_wav(Path::new(&a[3]), &dsp::Stereo::from_mono(&y))?;
        }
        "midi" => {
            let t = std::time::Instant::now();
            let m = midi::parse(&std::fs::read(&a[2]).unwrap())?;
            println!("{} | {} | {:.1}s {} bpm | melodia {:?} | controcanto {:?}", m.title, m.artist, m.dur, m.bpm, m.guess, m.harmony);
            for v in &m.voices { println!("  {:?} {} {}", v.part, v.name, v.notes); }
            for l in m.lyrics.iter().take(6) { println!("  {:.2} {}", l.start, l.text()); }
            let o = midi::Opts { melody: m.guess, harmony: m.harmony, ..Default::default() };
            for l in m.harmony(&o, 0) { println!("  linea: {:?}", melody::notes(&l).iter().map(|n| n.midi as i32).collect::<Vec<_>>()); }
            let (b, g, _) = m.render(&o, 0, p)?;
            codec::export(Path::new(&a[3]), &b, &Default::default())?;
            println!("resa in {:.1}s, {:.1} LUFS, guida {:?}", t.elapsed().as_secs_f32(), fx::loudness(&b), g.map(|g| fx::loudness(&g)));
        }
        // Ritorno del microfono in cuffia: strada presa e ritardo dichiarato
        "cuffia" => {
            struct Q;
            impl singer::engine::Ui for Q {
                fn emit(&self, e: &str, v: serde_json::Value) {
                    if e == "tick" || e == "audio-error" { println!("{e} {v}"); }
                }
            }
            let k = match a[2].as_str() { "normale" => audio::Speed::Plain, "esclusiva" => audio::Speed::Alone, _ => audio::Speed::Auto };
            let x = audio::Audio::new(std::sync::Arc::new(Q));
            println!("{:?}", audio::devices());
            println!("cuffia {:?}", x.output("", k));
            println!("microfono {:?}", x.input(Some(""), k));
            println!("strade {:?}", x.ways());
            x.monitor(1., 0., "sala");
            std::thread::sleep(std::time::Duration::from_secs(a[3].parse().unwrap()));
            x.record(0., 0, 120.);
            std::thread::sleep(std::time::Duration::from_millis(1500));
            println!("ripresa {:?}", x.stop_record().map(|t| (t.voice.len(), t.at, t.glitch)));
            // Riaprire la stessa strada non deve interrompere nulla
            let t = std::time::Instant::now();
            println!("di nuovo {:?} in {:?}", x.output("", k), t.elapsed());
            println!("chiuso {:?} {:?}", x.input(None, k), x.ways());
        }
        // Quante interruzioni mentre tutti i processori lavorano: strada veloce contro ascolto
        "scorta" => {
            struct Q(std::sync::Mutex<(u64, f64)>);
            impl singer::engine::Ui for Q {
                fn emit(&self, e: &str, v: serde_json::Value) {
                    if e == "tick" { *self.0.lock().unwrap() = (v["drops"].as_u64().unwrap_or(0), v["pos"].as_f64().unwrap_or(0.)); }
                    if e == "audio-error" { println!("{v}"); }
                }
            }
            let q = std::sync::Arc::new(Q(Default::default()));
            let x = audio::Audio::new(q.clone());
            let t = singer::engine::melody::tone(57., 44100 * 60);
            x.load(audio::Deck { t: [Some(std::sync::Arc::new(singer::engine::dsp::Stereo::from_mono(&t))), None, None, None], ..Default::default() });
            for k in [audio::Speed::Gentle, audio::Speed::Auto, audio::Speed::Gentle] {
                println!("{k:?}: {:?} {:?}", x.output("", k), x.ways()[0]);
                x.seek(1.);
                x.play();
                for load in [0, 8] {
                    let a = q.0.lock().unwrap().0;
                    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
                    let h: Vec<_> = (0..load).map(|_| std::thread::spawn(move || { let mut s = 0u64; while std::time::Instant::now() < end { for i in 0..20000u64 { s = s.wrapping_mul(31).wrapping_add(i); } } s })).collect();
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    h.into_iter().for_each(|h| { let _ = h.join(); });
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    let b = *q.0.lock().unwrap();
                    println!("  {load} fili al lavoro: {} interruzioni, posizione {:.2}", b.0 - a, b.1);
                }
                x.pause();
            }
        }
        "delay" => {
            let c = |p: &str| pitch::detect(&codec::decode(Path::new(p))?.0.mono());
            let (x, y) = (c(&a[2])?, c(&a[3])?);
            println!("{} {:?}", score::delay(&x, &y), score::score(&x, &y, (0., 1e9)));
        }
        "conv" => {
            let (x, t) = codec::decode(Path::new(&a[2]))?;
            eprintln!("{} campioni, {t:?}", x.len());
            codec::export(Path::new(&a[3]), &x, &t)?;
        }
        _ => return Err("?".into()),
    }
    Ok(())
}
