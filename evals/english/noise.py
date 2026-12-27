"""Deterministic room-like noise augmentation for mono PCM16 WAV fixtures."""

from __future__ import annotations

import math
import random
import sys
import wave
from array import array
from pathlib import Path


_MIN_SNR_DB = -20.0
_MAX_SNR_DB = 60.0


def add_noise(path: Path, snr_db: float, seed: int) -> None:
    """Mix deterministic colored broadband noise into a mono 16 kHz PCM16 WAV.

    SNR is measured over the complete clip. If the mix would clip, both
    signal and noise are attenuated together, preserving that SNR.
    """
    path = Path(path)
    if isinstance(snr_db, bool) or not isinstance(snr_db, (int, float)):
        raise TypeError("snr_db must be a finite number")
    snr_db = float(snr_db)
    if not math.isfinite(snr_db):
        raise ValueError("snr_db must be finite")
    if not _MIN_SNR_DB <= snr_db <= _MAX_SNR_DB:
        raise ValueError(f"snr_db must be between {_MIN_SNR_DB:g} and {_MAX_SNR_DB:g} dB")
    if isinstance(seed, bool) or not isinstance(seed, int):
        raise TypeError("seed must be an integer")

    try:
        with wave.open(str(path), "rb") as wav:
            params = wav.getparams()
            if params.nchannels != 1:
                raise ValueError("WAV must be mono")
            if params.sampwidth != 2:
                raise ValueError("WAV must use 16-bit PCM")
            if params.framerate != 16000:
                raise ValueError("WAV sample rate must be 16000 Hz")
            if params.comptype != "NONE":
                raise ValueError("WAV must use uncompressed PCM")
            raw = wav.readframes(params.nframes)
    except (wave.Error, EOFError) as exc:
        raise ValueError(f"could not read PCM WAV: {exc}") from exc

    samples = array("h")
    samples.frombytes(raw)
    if sys.byteorder != "little":
        samples.byteswap()
    if not samples:
        raise ValueError("WAV must contain at least one sample")
    signal = [sample / 32768.0 for sample in samples]
    signal_power = sum(x * x for x in signal) / len(signal)
    if signal_power == 0.0:
        raise ValueError("WAV audio must not be silent")

    rng = random.Random(seed)
    # Mix a white component with a gently smoothed component: this keeps the
    # noise broadband while giving it the softer, low-frequency body of room
    # ambience. The AR component is seeded and independent of global RNG state.
    colored = []
    previous = 0.0
    for _ in signal:
        white = rng.gauss(0.0, 1.0)
        previous = 0.72 * previous + 0.28 * white
        colored.append(0.68 * white + 0.32 * previous)
    noise_power = sum(x * x for x in colored) / len(colored)
    if noise_power == 0.0:  # Practically impossible, but keep scaling defined.
        raise ValueError("generated noise has zero energy")

    target_noise_rms = math.sqrt(signal_power) / (10.0 ** (snr_db / 20.0))
    noise_scale = target_noise_rms / math.sqrt(noise_power)
    mixed = [s + n * noise_scale for s, n in zip(signal, colored)]
    peak = max(abs(x) for x in mixed)
    # Leave a little quantization and codec headroom even at low requested SNR.
    headroom_scale = min(1.0, 0.98 / peak) if peak else 1.0
    output = array("h", (max(-32768, min(32767, int(round(x * headroom_scale * 32768.0)))) for x in mixed))
    if sys.byteorder != "little":
        output.byteswap()

    try:
        with wave.open(str(path), "wb") as wav:
            wav.setparams(params)
            wav.writeframes(output.tobytes())
    except (wave.Error, OSError) as exc:
        raise ValueError(f"could not write noisy PCM WAV: {exc}") from exc
