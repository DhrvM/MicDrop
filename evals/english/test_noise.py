import math
import tempfile
import unittest
import wave
from array import array
from pathlib import Path

from noise import add_noise


def write_fixture(path, values, rate=16000, channels=1, width=2):
    with wave.open(str(path), "wb") as wav:
        wav.setnchannels(channels)
        wav.setsampwidth(width)
        wav.setframerate(rate)
        if width == 2:
            wav.writeframes(array("h", values).tobytes())
        else:
            wav.writeframes(bytes(values))


def read_samples(path):
    with wave.open(str(path), "rb") as wav:
        raw = wav.readframes(wav.getnframes())
    values = array("h")
    values.frombytes(raw)
    return values


class AddNoiseTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        # Speech-like changing waveform, comfortably below full scale.
        self.samples = [int(9000 * math.sin(i * 0.047) + 2500 * math.sin(i * 0.013)) for i in range(16000)]
        self.source = self.root / "source.wav"
        write_fixture(self.source, self.samples)

    def tearDown(self):
        self.temp.cleanup()

    def test_deterministic_for_seed(self):
        one, two = self.root / "one.wav", self.root / "two.wav"
        one.write_bytes(self.source.read_bytes())
        two.write_bytes(self.source.read_bytes())
        add_noise(one, 8.0, 42)
        add_noise(two, 8.0, 42)
        self.assertEqual(one.read_bytes(), two.read_bytes())
        other = self.root / "other.wav"
        other.write_bytes(self.source.read_bytes())
        add_noise(other, 8.0, 43)
        self.assertNotEqual(one.read_bytes(), other.read_bytes())

    def test_whole_clip_snr_is_requested(self):
        output = self.root / "noisy.wav"
        output.write_bytes(self.source.read_bytes())
        add_noise(output, 12.0, 1234)
        noisy = read_samples(output)
        signal_power = sum(float(x) ** 2 for x in self.samples) / len(self.samples)
        noise_power = sum(float(y - x) ** 2 for x, y in zip(self.samples, noisy)) / len(self.samples)
        measured = 10.0 * math.log10(signal_power / noise_power)
        self.assertAlmostEqual(measured, 12.0, delta=0.03)
        self.assertLessEqual(max(abs(v) for v in noisy), 32767)

    def test_silent_and_empty_audio_rejected(self):
        silent = self.root / "silent.wav"
        empty = self.root / "empty.wav"
        write_fixture(silent, [0] * 100)
        write_fixture(empty, [])
        with self.assertRaisesRegex(ValueError, "silent"):
            add_noise(silent, 10, 1)
        with self.assertRaisesRegex(ValueError, "at least one"):
            add_noise(empty, 10, 1)

    def test_wav_format_validation(self):
        stereo = self.root / "stereo.wav"
        wrong_rate = self.root / "rate.wav"
        wrong_width = self.root / "width.wav"
        write_fixture(stereo, [0, 1] * 20, channels=2)
        write_fixture(wrong_rate, [0, 1] * 20, rate=8000)
        write_fixture(wrong_width, [128] * 20, width=1)
        for path in (stereo, wrong_rate, wrong_width):
            with self.subTest(path=path.name), self.assertRaises(ValueError):
                add_noise(path, 10, 1)

    def test_snr_and_seed_validation(self):
        for invalid in (float("nan"), float("inf"), -20.01, 60.01):
            with self.subTest(snr=invalid), self.assertRaises(ValueError):
                add_noise(self.source, invalid, 1)
        with self.assertRaises(TypeError):
            add_noise(self.source, 10, 1.5)


if __name__ == "__main__":
    unittest.main()
