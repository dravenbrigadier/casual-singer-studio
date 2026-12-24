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
| [OpenH264](https://github.com/cisco/openh264), tramite openh264-rs | compressione e lettura dei video, compilata dai sorgenti | BSD a 2 clausole, Cisco Systems (testo sotto) |
| [rust-motion-aacenc](https://github.com/sjkim1127/rust-motion) | audio AAC dei video | MIT oppure Apache 2.0; tabelle in MPL 2.0 |
| [zune-jpeg](https://github.com/etemesi254/zune-image) | immagini della webcam, quando manca H.264 | MIT, Apache 2.0 oppure zlib |
| [fontdue](https://github.com/mooman219/fontdue), [mp4](https://github.com/alfg/mp4-rust) | scritte e file MP4 | MIT |
| [Symphonia](https://github.com/pdeljanov/Symphonia) | lettura dei file audio | MPL 2.0 |
| [Tauri](https://tauri.app/) e le librerie Rust in `Cargo.toml` | finestra e motore | MIT oppure Apache 2.0, salvo dove indicato |
| Caratteri Red Hat Display e Red Hat Text | interfaccia | SIL Open Font License 1.1 |

Gli avvisi di ONNX Runtime e la licenza di GeneralUser GS sono in `licenze/`, quelli dei caratteri in `ui/fonts/`.

I sorgenti completi, con le versioni esatte in `Cargo.lock`, permettono di ricompilare il programma con una versione diversa di LAME.

### Licenza di OpenH264

```
Copyright (c) 2013, Cisco Systems
All rights reserved.

Redistribution and use in source and binary forms, with or without modification,
are permitted provided that the following conditions are met:

* Redistributions of source code must retain the above copyright notice, this
  list of conditions and the following disclaimer.

* Redistributions in binary form must reproduce the above copyright notice, this
  list of conditions and the following disclaimer in the documentation and/or
  other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR
ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
(INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON
ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

## Scaricati su richiesta

| Componente | Uso | Origine e condizioni |
|---|---|---|
| UVR-MDX-NET Inst HQ 3, Voc FT, KARA 2 | separazione della voce | [Ultimate Vocal Remover](https://github.com/Anjok07/ultimatevocalremovergui), modelli del progetto UVR |
| Whisper large-v3 turbo | trascrizione | MIT, OpenAI; conversione ONNX di [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (Apache 2.0) |
| [yt-dlp](https://github.com/yt-dlp/yt-dlp) | canzoni da un link | Unlicense |
| [Deno](https://github.com/denoland/deno) | richiesto da yt-dlp per YouTube | MIT |
| [Applio](https://github.com/IAHispano/Applio) 3.7.2, PyTorch, uv | modello della voce (RVC) | MIT, BSD, MIT oppure Apache 2.0; vedi anche le condizioni d'uso di Applio |
