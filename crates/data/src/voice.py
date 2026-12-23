# /// script
# requires-python = ">=3.10,<3.14"
# dependencies = [
#   "en-core-web-sm",
#   "espeakng-loader==0.2.4",
#   "misaki==0.9.4",
#   "num2words==0.5.14",
#   "numpy==2.5.5",
#   "onnxruntime==1.32.0",
#   "phonemizer-fork==3.3.2",
#   "soundfile==0.14.0",
#   "spacy==3.8.21",
# ]
# [tool.uv.sources]
# en-core-web-sm = { url = "https://github.com/explosion/spacy-models/releases/download/en_core_web_sm-3.8.0/en_core_web_sm-3.8.0-py3-none-any.whl" }
# ///
"""Speaks the jobs on stdin, one JSON object per line, into Ogg Vorbis files.
Prints a line as each job finishes.

usage: voice.py MODEL VOICES
"""

import json
import os
import shutil
import sys
import tempfile
from pathlib import Path

import espeakng_loader
import numpy as np
import onnxruntime as ort
import soundfile as sf

RATE = 24000


def load_g2p(tmp):
    # espeak-ng ignores data paths over 160 characters.
    data = shutil.copytree(espeakng_loader.get_data_path(), f"{tmp}/espeak")
    espeakng_loader.get_data_path = lambda: data
    from misaki import en, espeak

    return en.G2P(trf=False, british=False, fallback=espeak.EspeakFallback(british=False))


def finish(audio):
    """Trims silence, levels speech to -20 dBFS, and fades the ends."""
    frame = RATE // 100
    n = len(audio) // frame
    rms = np.sqrt(np.mean(audio[: n * frame].reshape(n, frame) ** 2, axis=1) + 1e-12)
    loud = np.flatnonzero(rms > rms.max() * 0.02)
    first, last = max(loud[0] - 2, 0), min(loud[-1] + 6, n)
    audio = audio[first * frame : last * frame]
    active = rms[rms > rms.max() * 0.1]
    audio = audio * (0.1 / np.sqrt(np.mean(active**2)))
    peak = np.abs(audio).max()
    if peak > 0.8:
        # Bend only the peaks, to keep the level even between clips.
        over = np.abs(audio) > 0.6
        audio[over] = np.sign(audio[over]) * (
            0.6 + 0.25 * np.tanh((np.abs(audio[over]) - 0.6) / 0.25)
        )
    fade = np.linspace(0, 1, RATE // 200)
    audio[: len(fade)] *= fade
    audio[-len(fade) :] *= fade[::-1]
    return audio.astype(np.float32)


def murmur(clips, seconds, voices, rng):
    """A seamless loop of overlapping talkers, too many to follow."""
    out = np.zeros(int(seconds * RATE), np.float32)
    for _ in range(voices):
        at = int(rng.integers(len(out)))
        spoken = 0
        while spoken < len(out) * 0.7:
            clip = clips[rng.integers(len(clips))]
            np.add.at(out, (at + np.arange(len(clip))) % len(out), clip * rng.uniform(0.3, 1.0))
            step = len(clip) + int(rng.uniform(0.2, 2.5) * RATE)
            at += step
            spoken += step
    return out * (0.1 / np.sqrt(np.mean(out**2)))


def write(path, audio):
    part = f"{path}.part"
    sf.write(part, audio, RATE, format="OGG", subtype="VORBIS", compression_level=0.85)
    os.replace(part, path)


def main():
    if hasattr(os, "nice"):
        os.nice(10)
    model, voices = sys.argv[1:]
    options = ort.SessionOptions()
    options.intra_op_num_threads = 1
    session = ort.InferenceSession(model, options, providers=["CPUExecutionProvider"])
    vocab = json.loads(session.get_modelmeta().custom_metadata_map["kokoro_config"])["vocab"]
    styles = np.load(voices)
    with tempfile.TemporaryDirectory(dir="/tmp" if Path("/tmp").is_dir() else None) as tmp:
        g2p = load_g2p(tmp)
        for line in sys.stdin:
            job = json.loads(line)
            if "murmur" in job:
                clips = [sf.read(p, dtype="float32")[0] for p in job["murmur"]]
                rng = np.random.default_rng(job["voices"])
                write(job["out"], murmur(clips, 24, job["voices"], rng))
                print("done", flush=True)
                continue
            phonemes, _ = g2p(job["text"])
            ids = [vocab[c] for c in phonemes if c in vocab]
            style = sum(w * styles[v] for v, w in job["blend"].items())
            audio = session.run(
                ["waveform"],
                {
                    "input_ids": np.array([[0, *ids, 0]], np.int64),
                    "style": style[len(ids) - 1].reshape(1, -1).astype(np.float32),
                    "speed": np.array([job["speed"]], np.float32),
                },
            )[0].squeeze()
            write(job["out"], finish(audio))
            print("done", flush=True)


main()
