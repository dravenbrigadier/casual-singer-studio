# Componenti di terzi

Casual Singer Studio è distribuito con licenza MIT. Contiene o scarica i componenti elencati qui, ognuno con la sua licenza.

## Nel programma

| Componente | Uso | Licenza |
|---|---|---|
| [ONNX Runtime](https://github.com/microsoft/onnxruntime) 1.24.4 | esecuzione dei modelli IA | MIT, Microsoft |
| [DirectML](https://github.com/microsoft/DirectML) | uso della scheda video | Microsoft Software License Terms, ridistribuibile con le applicazioni |
| Microsoft Visual C++ Runtime | librerie richieste da ONNX Runtime | Microsoft Software License Terms, ridistribuibile con le applicazioni |
| [SwiftF0](https://pypi.org/project/swift-f0/) | riconoscimento delle note | MIT, Lars Nieradzik |
| [DeepFilterNet3](https://github.com/Rikorose/DeepFilterNet) | pulizia della voce | MIT oppure Apache 2.0, Hendrik Schröter |
| [LAME](https://lame.sourceforge.io/) 3.100 | esportazione MP3 | LGPL 2 |
| [Signalsmith Stretch](https://github.com/Signalsmith-Audio/signalsmith-stretch) | cambio di tonalità della base | MIT, Geraint Luff |
| [GeneralUser GS](https://www.schristiancollins.com/generaluser) 2.0.3 | suoni per i MIDI | GeneralUser GS License 2.0, S. Christian Collins |
| [RustySynth](https://github.com/sinshu/rustysynth) | sintetizzatore MIDI | MIT, Nobuaki Tanaka |
| Freeverb, di Jezar at Dreampoint | algoritmo di riverbero, riscritto in Rust | pubblico dominio |
| [Symphonia](https://github.com/pdeljanov/Symphonia) | lettura dei file audio | MPL 2.0 |
| [Tauri](https://tauri.app/) e le librerie Rust in `Cargo.toml` | finestra e motore | MIT oppure Apache 2.0, salvo dove indicato |
| Caratteri National Park, Courier Prime, Covered By Your Grace | interfaccia | SIL Open Font License 1.1 |

Gli avvisi di ONNX Runtime e la licenza di GeneralUser GS sono in `licenze/`, quelli dei caratteri in `ui/fonts/`.

I sorgenti completi, con le versioni esatte in `Cargo.lock`, permettono di ricompilare il programma con una versione diversa di LAME.

## Scaricati su richiesta

| Componente | Uso | Origine e condizioni |
|---|---|---|
| UVR-MDX-NET Inst HQ 3, Voc FT, KARA 2 | separazione della voce | [Ultimate Vocal Remover](https://github.com/Anjok07/ultimatevocalremovergui), modelli del progetto UVR |
| Reverb HQ | riduzione dell'eco | FoxJoy, distribuito da Ultimate Vocal Remover |
| Whisper large-v3 turbo | trascrizione | MIT, OpenAI; conversione ONNX di [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (Apache 2.0) |
| [yt-dlp](https://github.com/yt-dlp/yt-dlp) | canzoni da un link | Unlicense |
| [Deno](https://github.com/denoland/deno) | richiesto da yt-dlp per YouTube | MIT |
| [Applio](https://github.com/IAHispano/Applio) 3.7.2, PyTorch, uv | modello della voce (RVC) | MIT, BSD, MIT oppure Apache 2.0; vedi anche le condizioni d'uso di Applio |
