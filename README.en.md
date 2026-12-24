<p align="center"><img src="docs/banner.jpg" alt="Casual Singer Studio" width="100%"></p>

<p align="center"><a href="https://github.com/dravenbrigadier/casual-singer-studio/releases/latest"><b>Download the latest version</b></a> · <a href="README.md">Italiano</a></p>

---

**[Download the latest version](https://github.com/dravenbrigadier/casual-singer-studio/releases/latest)** for Windows 10 and 11.

Pick a song, the program removes the singer, you sing with headphones on. When you stop, your voice is already tuned, cleaned and mixed with the backing track. Everything runs on your computer. The interface is in Italian.

<img src="docs/schermate/01-registra.jpg" alt="Recording page with timed lyrics" width="100%">

Songs shown in the pictures are invented.

## Features

- **Backing track** from any song (MP3, M4A, FLAC, WAV, AIFF, OGG) with Ultimate Vocal Remover's MDX-Net models, optionally keeping the backing vocals. Key, tuning and tempo are detected.
- **Hear yourself** with low latency (WASAPI, no extra driver) and reverb while you sing.
- **MIDI karaoke** (`.mid`, `.kar`): lyrics and melody come from the file, adjustable speed, lossless key change.
- **Second voice from the MIDI**: the vocoder/harmonizer part (channel 5) sung with your own voice.
- **From a link**, through an optional yt-dlp component. Only download what you have the right to use.
- **Timed lyrics**: Whisper transcription, pasted text aligned to the voice, LRC import and export.
- **Headphone recording** aligned to the track using the real output and capture instants, plus a one-time device delay measurement.
- **Score** from 0 to 100 against the original melody, and automatic merge of the best phrases from several takes.
- **Sing your own second voice** over the first, following the MIDI line, a third or a sixth.
- **Lyrics on the TV**: words, melody and score full screen on a second display.
- **Party mode**: a queue of songs, several singers and a ranking.
- **Karaoke video** (MP4, Full HD), with your voice or the backing track only.
- **Practice** the weakest phrases on a loop, slowed down at the same pitch, with a mark for every lap. **Redo a single phrase** without touching the rest of the take.
- **Duets**: every line goes to one singer or both; each records whenever they like while hearing the other, and gets their own mark.
- **Chords** above the words, following the chosen key. **Webcam** footage of you singing in the karaoke video. **Voice styles**, even different ones for the chorus. **Progress** over time, note by note.
- **Your key**: once it knows your range, it suggests how far to move each backing track.
- **Tuning** to the original melody, the key or the nearest semitone, keeping timbre and vibrato. Every note can be moved by hand.
- **Harmonies**: seven extra voices inside the key.
- **Your voice model** (RVC) from 5-10 minutes of recordings, through an optional component. NVIDIA card required.
- **Mix and master**: noise and room removal, tone, dynamics, reverb, calibrated loudness. MP3, FLAC and WAV export.

## Requirements

Windows 10 or 11, 64 bit, with WebView2. A DirectX 12 graphics card is optional and makes separation much faster. The installer is not signed, so Windows may show a warning.

## Known limits

- Lyrics are timed per line; words inside a line are spread by syllables, so they are approximate.
- Heavily processed vocals can confuse the melody detection: follow the key instead.

## Building

On Windows: Rust 1.92 or later, C++ build tools and LLVM, then `build.bat`. From Linux: `tools/windows.sh`. See the [Italian README](README.md) for details.

MIT license, Stefano Alessandri. Third-party components: [LICENZE-TERZI.md](LICENZE-TERZI.md).
