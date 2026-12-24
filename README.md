<p align="center"><img src="docs/banner.jpg" alt="Casual Singer Studio" width="100%"></p>

<p align="center">
  <img src="https://img.shields.io/badge/versione-1.0.0-f0483e?style=for-the-badge&labelColor=260d18" alt="Versione 0.5.2">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-7d5c8f?style=for-the-badge&labelColor=260d18" alt="Windows 10 e 11">
  <img src="https://img.shields.io/badge/Rust-Tauri%202-7d5c8f?style=for-the-badge&labelColor=260d18&logo=rust&logoColor=white" alt="Rust e Tauri 2">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licenza-MIT-7d5c8f?style=for-the-badge&labelColor=260d18" alt="Licenza MIT"></a>
</p>

<p align="center">
  <a href="https://github.com/dravenbrigadier/casual-singer-studio/releases/latest"><b>Scarica l'ultima versione</b></a> ·
  <a href="#come-si-usa">Come si usa</a> ·
  <a href="#funzioni">Funzioni</a> ·
  <a href="#limiti-noti">Limiti noti</a> ·
  <a href="README.en.md">English</a>
</p>

---

Scegli una canzone, il programma toglie il cantante, tu canti in cuffia. Quando ti fermi, la tua voce è già intonata, ripulita e mixata con la base. Tutto gira sul tuo computer: nessun account, nessun file inviato fuori.

<table>
<tr>
<td width="50%"><img src="docs/schermate/01-registra.jpg" alt="Registrazione con il testo a tempo"><p align="center"><sub><b>Canta</b>: testo a tempo, melodia da seguire e la tua voce in oro</sub></p></td>
<td width="50%"><img src="docs/schermate/02-intonazione.jpg" alt="Editor delle note"><p align="center"><sub><b>Intonazione</b>: ogni nota si può spostare a mano</sub></p></td>
</tr>
<tr>
<td><img src="docs/schermate/03-cori.jpg" alt="Cori"><p align="center"><sub><b>Cori</b>: sette voci dentro la tonalità</sub></p></td>
<td><img src="docs/schermate/04-mix.jpg" alt="Mix"><p align="center"><sub><b>Mix</b>: sposti ogni voce sul palco, oppure premi «Fai tu, IA»</sub></p></td>
</tr>
<tr>
<td><img src="docs/schermate/07-duetto.jpg" alt="Duetto con gli accordi"><p align="center"><sub><b>Duetto</b>: ogni riga ha il colore di chi la canta, con gli accordi sopra le parole</sub></p></td>
<td><img src="docs/schermate/08-progressi.jpg" alt="I progressi"><p align="center"><sub><b>Progressi</b>: i voti nel tempo e le note che riescono meglio</sub></p></td>
</tr>
</table>

Le canzoni nelle immagini sono inventate.

## Come si usa

1. **Installa** `CasualSingerStudio-Setup-<versione>.exe`. Non servono permessi di amministratore. Windows può avvisare che l'autore è sconosciuto, perché il programma non è firmato: *Ulteriori informazioni*, poi *Esegui comunque*.
2. **Nuova canzone**: scegli un file. La prima volta si scaricano i modelli IA necessari.
3. In **Canta** apri *Cuffia e microfono* e premi *Misura*, una volta per ogni cuffia: così la voce cade a tempo con la base.
4. Premi il tasto rosso e canta. Premilo di nuovo per fermare.
5. Ritocca se vuoi, poi **Mix**, *Esporta la canzone*.

Tasti: barra spaziatrice ascolta e ferma, `R` registra, `Home` torna all'inizio, frecce avanti e indietro di 5 secondi.

## Funzioni

### Canzone
- Separazione con le reti MDX-Net di Ultimate Vocal Remover. In qualità alta ne lavorano due e il risultato è la media.
- *Conserva i cori* toglie solo la voce principale.
- **La tua voce in cuffia** a bassa latenza (WASAPI, senza driver aggiuntivi), con riverbero mentre canti.
- **Karaoke MIDI** (`.mid`, `.kar`): testo e melodia già nel file, velocità regolabile, cambio di tonalità senza perdite.
- **Controcanto dal MIDI**: la linea per vocoder e armonizzatore (canale 5) cantata con la tua voce.
- **Da un link**, con un componente facoltativo basato su yt-dlp.
- Tonalità, accordatura e battiti al minuto riconosciuti da soli.
- **Accordi** sopra le parole, nella tonalità scelta. Si ricavano dalla base o dalle note del MIDI e si correggono a mano.
- Testo trascritto a tempo con Whisper large-v3 turbo, incollato e allineato, o importato da LRC.

### Registrazione
- Volumi separati per base, cantante originale, propria voce e cori.
- Sincronia calcolata dagli istanti reali in cui l'audio esce e rientra, più il ritardo misurato dell'apparecchio.
- Riprese illimitate. Si può ripartire da qualsiasi punto e unire le frasi cantate meglio.
- **Duetto**: ogni riga a uno dei due, o a tutti e due. Ognuno registra quando vuole ascoltando l'altro, con un voto a testa.
- **Webcam**: ti filma mentre canti, solo se la accendi. Le immagini restano sul computer e finiscono nel video karaoke.
- **Controcanto cantato da te**: una seconda voce sopra la prima, seguendo la linea del MIDI, una terza o una sesta.
- **Testo sulla TV**: testo, melodia e voto a schermo intero su un secondo schermo.
- **Serata**: coda delle canzoni, più cantanti e classifica.
- **Video karaoke** in MP4, con la voce o con la sola base.
- **Una sola frase da rifare**: rincorsa, si ricanta il tratto, il resto della ripresa non cambia.
- **Allenamento** sulle frasi riuscite peggio: girano da sole, anche rallentate senza cambiare tonalità, con un voto a ogni giro.
- **I tuoi progressi**: i voti nel tempo, le note più difficili, fin dove arriva la voce.
- **Tonalità su misura**: misurata l'estensione della voce, consiglia di quanto spostare la base di ogni canzone.
- Punteggio da 0 a 100 su intonazione, tempo e note cantate. Cantare un'ottava sopra o sotto vale uguale.

### Voce
- Intonazione sulla melodia dell'originale, sulla scala o sui semitoni, da naturale a effetto robot.
- Rumore di fondo ridotto con una rete neurale; eco della stanza asciugata in pochi secondi dal processore, senza modelli da scaricare.
- Equilibrio avvicinato a quello della voce originale, dinamica, sibilanti, riverbero, eco a tempo.
- **Stili pronti** (Intima, Ballata, Radio, Dal vivo, Anni 80, Telefono), anche diversi nei ritornelli.
- Modello della propria voce (RVC) da 5-10 minuti di registrazioni.

### Master
- Volume finale calibrato in LUFS secondo ITU-R BS.1770, picchi sotto -1 dB.
- MP3 a 320 kbit/s, FLAC, WAV.

## Requisiti

| | |
|---|---|
| Sistema | Windows 10 o 11 a 64 bit, con WebView2 (già presente in Windows 11) |
| Scheda video | facoltativa: con una DirectX 12 la separazione è molto più rapida |
| Disco | 130 MB il programma, 820 MB tutti i modelli |
| Modello della voce | scheda NVIDIA, circa 9 GB liberi |
| Cuffia | meglio col filo o USB: le Bluetooth hanno molto ritardo e un microfono povero |

## Limiti noti

- Gli accordi sono maggiori, minori e di settima. Negli arrangiamenti molto pieni qualcuno può essere sbagliato: *Correggi* serve a quello.
- La trascrizione dà i tempi delle righe; dentro la riga le parole si distribuiscono secondo le sillabe e le parti cantate, quindi sono approssimate.
- Su canzoni con la voce molto effettata o molti cori la melodia ricavata può contenere errori: in quel caso segui la *Tonalità*.
- Il modello della voce si addestra con [Applio](https://github.com/IAHispano/Applio), che si scarica a parte.
- VoiceFixer e Resemble Enhance non sono inclusi: servirebbero altri componenti Python. La pulizia usa DeepFilterNet3.

## Dove finiscono i file

- Canzoni e riprese: `Musica\Casual Singer Studio`, una cartella ciascuna.
- Modelli: `%LOCALAPPDATA%\Casual Singer Studio`.
- La disinstallazione lascia le canzoni e, se non chiedi altro, anche modelli e impostazioni.

## Diritti

Il programma serve a cantare per conto proprio. I diritti delle canzoni restano dei loro autori. Da un link scarica solo ciò che hai il diritto di usare: YouTube, per esempio, non permette di scaricare i contenuti senza autorizzazione. Inoltre, prima di pubblicare una cover controlla le regole della piattaforma. Addestra modelli solo con la tua voce, o con quella di chi ti ha dato il permesso.

## Compilare

Su Windows: Rust 1.92 o successivo, strumenti C++ e LLVM, poi `build.bat`. Accanto all'eseguibile servono `onnxruntime.dll` e `DirectML.dll` del pacchetto `onnxruntime-directml` 1.24.4 e, per i MIDI, il banco GeneralUser GS con il nome `suoni.sf2`.

Da Linux: `tools/windows.sh` compila per Windows, `installer/CasualSingerStudio.nsi` crea l'installer. `cargo run --no-default-features --example banco -- serve 8765 dati` apre l'interfaccia nel browser con il motore vero.

```
src/engine/   motore: separazione, intonazione, pulizia, testo, punteggio, mix, audio
src/main.rs   finestra Tauri
ui/           interfaccia
assets/       modelli piccoli incorporati e guida del componente della voce
```

## Licenza

MIT, Stefano Alessandri. I componenti di terzi sono in [LICENZE-TERZI.md](LICENZE-TERZI.md).
