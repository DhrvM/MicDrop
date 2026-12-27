"""Validate and decode the bundled LibriSpeech subset. Never reads app data."""
import hashlib
import json
import shutil
import subprocess
import tempfile
import wave
from collections import Counter
from pathlib import Path

from score import normalize, score

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
OUTPUT = ROOT / "target" / "english-eval"
DOMAINS = {"engineering", "science", "law", "commerce", "history", "everyday"}


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1024 * 1024), b""):
            h.update(block)
    return h.hexdigest()


def corpus():
    cases = json.loads((HERE / "cases.json").read_text())
    if [c["id"] for c in cases] != [f"en{i:02}" for i in range(1, 31)]:
        raise ValueError("Expected en01 to en30 in order")
    if len({c["speaker"] for c in cases}) != 30:
        raise ValueError("Expected 30 different LibriSpeech speakers")
    if Counter(c["domain"] for c in cases) != Counter({d: 5 for d in DOMAINS}):
        raise ValueError("Expected five cases per domain")
    for c in cases:
        words = len(normalize(c["reference"]))
        length = "short" if words <= 12 else "long" if words >= 40 else "medium"
        if c["length"] != length or c["speaker"] != c["source_id"].split("-")[0]:
            raise ValueError(f"Check length and speaker for {c['id']}")
        terms = [tuple(normalize(t)) for t in c["terms"]]
        if len(terms) < 2 or len(set(terms)) != len(terms):
            raise ValueError(f"Check target phrases for {c['id']}")
        if digest(HERE / "audio" / (c["id"] + ".flac")) != c["sha256"]:
            raise ValueError(f"Unexpected audio for {c['id']}")
    score(cases, {c["id"]: c["reference"] for c in cases})
    return cases


def decode(cases, folder):
    for c in cases:
        dest = folder / (c["id"] + ".wav")
        src = HERE / "audio" / (c["id"] + ".flac")
        if shutil.which("afconvert"):
            command = ["afconvert", "-f", "WAVE", "-d", "LEI16", str(src), str(dest)]
        else:
            command = ["flac", "-d", "-s", "-o", str(dest), str(src)]
        subprocess.run(command, check=True)
        with wave.open(str(dest), "rb") as wav:
            frames = wav.getnframes()
            if (wav.getnchannels(), wav.getsampwidth(), wav.getframerate()) != (1, 2, 16000):
                raise ValueError(f"Expected mono PCM16 at 16 kHz in {src}")
            pcm = wav.readframes(frames)
            if frames < 8000 or len(pcm) != frames * 2 or not any(pcm):
                raise ValueError(f"Empty, short or truncated audio in {src}")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        decode(corpus(), Path(tmp))
        print("Verified 30 recordings, speaker IDs, transcript terms and audio hashes.")
