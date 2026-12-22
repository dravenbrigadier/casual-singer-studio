"""Officina della voce: addestra e usa un modello RVC con il motore di Applio.

Lo lancia Casual Singer Studio, dalla cartella di Applio. Ogni riga "@@ frazione testo"
aggiorna la barra di avanzamento; "@!" e' un errore da mostrare.
"""
import glob
import json
import os
import re
import shutil
import subprocess
import sys

sys.path.insert(0, os.getcwd())
F0 = os.environ.get("CSS_F0", "rmvpe")
BASE = os.environ.get("CSS_BASE", "1") == "1"
RATE = 48000


def say(f, text):
    print(f"@@ {f:.4f} {text}", flush=True)


def fail(text):
    print(f"@! {text}", flush=True)
    sys.exit(1)


def script(args, a, b, text, parse=None):
    """Esegue uno script di Applio e ne segue l'avanzamento."""
    say(a, text)
    p = subprocess.Popen([sys.executable, *map(str, args)], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace")
    tail = []
    for line in p.stdout:
        line = line.strip()
        if not line:
            continue
        tail = (tail + [line])[-25:]
        if parse:
            f = parse(line)
            if f is not None:
                say(a + (b - a) * min(f, 1.0), text)
    if p.wait() != 0:
        print("\n".join(tail), flush=True)
        bad = [t for t in tail if "error" in t.lower()] or tail[-1:]
        fail(f"{text}: non riuscito. {bad[-1][:300] if bad else ''}")


def prova():
    import torch

    ok = torch.cuda.is_available()
    if ok:
        # Un conto vero: dice subito se la versione di PyTorch supporta la scheda
        x = torch.randn(256, 256, device="cuda")
        float((x @ x).sum())
    print(json.dumps({"torch": torch.__version__, "cuda": ok, "gpu": torch.cuda.get_device_name(0) if ok else ""}), flush=True)


def prepara():
    from rvc.lib.tools import prerequisites_download as d

    say(0.0, "Scarico i modelli di partenza")
    d.prequisites_download_pipeline(False, True, False)
    say(0.6, "Scarico la voce di partenza")
    d.ensure_pretrained("HiFi-GAN", RATE)
    say(1.0, "Pronto")


def logs():
    from rvc.lib.user_config import get_logs_dir

    return get_logs_dir()


def addestra(name, data, epochs, batch, out):
    import torch

    gpu = torch.cuda.is_available()
    epochs = int(epochs)
    exp = os.path.join(logs(), name)
    cores = max(1, min(8, (os.cpu_count() or 2) // 2))
    if os.path.isdir(exp):
        shutil.rmtree(exp)
    os.makedirs(exp, exist_ok=True)
    script(["rvc/train/preprocess/preprocess.py", exp, data, RATE, cores, "Automatic", "True", 3.0, 0.3, "post"], 0.0, 0.03, "Preparo le registrazioni")
    script(["rvc/train/extract/extract.py", exp, F0, cores, 0 if gpu else "-", RATE, "contentvec", "None", 2], 0.03, 0.10, "Studio la tua voce")
    n = len(glob.glob(os.path.join(exp, "sliced_audios", "*.wav")))
    if n < 4:
        fail("Le registrazioni sono troppo corte: servono almeno due minuti di voce cantata.")
    g = d = ""
    if BASE:
        from rvc.lib.tools.prerequisites_download import ensure_pretrained

        g, d = ensure_pretrained("HiFi-GAN", RATE)

    def epoch(line):
        m = re.search(r"epoch=(\d+)", line)
        if not m:
            return None
        b = re.search(r"batch=(\d+)/(\d+)", line)
        done = int(b.group(1)) / max(1, int(b.group(2))) if b else 1.0
        return (int(m.group(1)) - 1 + done) / epochs

    script(["rvc/train/train.py", name, max(10, epochs // 5), epochs, g, d, 0 if gpu else "-", min(int(batch), max(2, n // 2)), RATE, True, False, False, True, "HiFi-GAN", False], 0.10, 0.97, "Addestro il modello", epoch)
    script(["rvc/train/process/extract_index.py", exp, "Auto"], 0.97, 1.0, "Completo il modello")
    pth = sorted(glob.glob(os.path.join(exp, f"{name}_*e_*s.pth")), key=os.path.getmtime)
    if not pth:
        fail("L'addestramento non ha prodotto il modello.")
    os.makedirs(out, exist_ok=True)
    shutil.copyfile(pth[-1], os.path.join(out, "voce.pth"))
    idx = [i for i in glob.glob(os.path.join(exp, "*.index")) if "trained" not in os.path.basename(i)]
    if idx:
        shutil.copyfile(idx[0], os.path.join(out, "voce.index"))
    shutil.rmtree(exp, ignore_errors=True)
    say(1.0, "Modello pronto")


def converti(model, src, dst, amount):
    say(0.1, "Carico la tua voce")
    import core

    amount = float(amount)
    index = os.path.join(model, "voce.index")
    core.run_infer_script(
        pitch=0,
        index_rate=0.75 * amount if os.path.isfile(index) else 0.0,
        volume_envelope=0.25,
        protect=0.33,
        f0_method=F0,
        input_path=src,
        output_path=dst,
        pth_path=os.path.join(model, "voce.pth"),
        index_path=index if os.path.isfile(index) else "",
        f0_autotune=False,
        f0_autotune_strength=1.0,
        proposed_pitch=False,
        proposed_pitch_threshold=155.0,
        export_format="WAV",
        embedder_model="contentvec",
    )
    if not os.path.isfile(dst):
        fail("La conversione non ha prodotto audio.")
    say(1.0, "Timbro applicato")


if __name__ == "__main__":
    {"prova": prova, "prepara": prepara, "addestra": addestra, "converti": converti}[sys.argv[1]](*sys.argv[2:])
