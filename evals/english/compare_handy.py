"""macOS file inference only. Run with the two Handy Parakeet models installed."""
import argparse
import csv
import ctypes as ct
import json
import os
from pathlib import Path
from statistics import median
import subprocess
import tempfile
import time

from score import normalize, _edit_counts

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
PROC = ct.CDLL("/usr/lib/libproc.dylib")


def tree(pid):
    """Sample resident bytes and physical footprint across a CLI and its workers."""
    children = (ct.c_int * 64)()
    count = PROC.proc_listchildpids(pid, children, ct.sizeof(children))
    assert count < len(children), "process tree too wide"
    # Darwin rusage_info_v2 starts with a 16-byte UUID, then 64-bit counters.
    usage = (ct.c_uint64 * 32)()
    if PROC.proc_pid_rusage(pid, 2, ct.byref(usage)):
        return (0, 0, 0)
    totals = [usage[8], usage[9], 1]
    for child in children[:max(count, 0)]:
        if child:
            totals = [a + b for a, b in zip(totals, tree(child))]
    return totals


def run(command, work):
    peak = [0, 0, 0]
    with tempfile.TemporaryFile() as output:
        with subprocess.Popen(command, stdout=output, env=dict(os.environ, MICDROP_DATA_DIR=work)) as proc:
            deadline = time.monotonic() + 90
            while proc.poll() is None:
                if time.monotonic() > deadline:
                    proc.kill()
                    raise TimeoutError(command)
                peak = list(map(max, peak, tree(proc.pid)))
                time.sleep(.01)
            if proc.returncode:
                raise subprocess.CalledProcessError(proc.returncode, command)
        output.seek(0)
        return json.load(output), peak


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--handy", type=Path, default=Path("/Applications/Handy.app/Contents/MacOS/handy"))
    parser.add_argument("--micdrop", type=Path, default=ROOT / "target/release/micdrop")
    parser.add_argument("--model", type=Path, default=ROOT / "models/parakeet-metal")
    parser.add_argument("--english", type=Path, help="Optional English-only GGUF directory")
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--round", type=int, default=0)
    args = parser.parse_args()
    catalog = json.loads(subprocess.check_output([args.handy, "--list-models", "--json"]))
    models = {"MicDrop": None}
    for name, variant in [("Handy-v3", "tdt-0.6b-v3"), ("Handy-English", "unified-en-0.6b")]:
        filename = f"parakeet-{variant}-Q8_0.gguf"
        models[name] = next((m["id"] for m in catalog if m["filename"] == filename and m["is_downloaded"]), None)
        if not models[name]:
            parser.error(f"Install {filename} in Handy first")
    if args.english:
        models["MicDrop-English"] = None
    rows = []
    with tempfile.TemporaryDirectory() as work:
        wav = Path(work) / "audio.wav"
        for i, case in enumerate(json.loads((HERE / "cases.json").read_text())):
            src = HERE / "audio" / (case["id"] + ".flac")
            wav.unlink(missing_ok=True)
            subprocess.run(["afconvert", "-f", "WAVE", "-d", "LEI16@16000", src, wav], check=True)
            order = list(models)
            if args.round % 2:
                order.reverse()
            k = (i + args.round // 2) % len(order)
            for name in order[k:] + order[:k]:
                if name.startswith("MicDrop"):
                    model_dir = args.model if name == "MicDrop" else args.english
                    result, peak = run([args.micdrop, "--model-dir", model_dir, "benchmark", wav,
                                        "--iterations", "5"], work)
                    first, warm = result["cold_inference_ms"], result["warm_median_ms"]
                    device = result["device"]
                else:
                    result, peak = run([args.handy, "--model", models[name], "--transcribe-file", wav,
                                        "--repeat", "6", "--json"], work)
                    times = result["transcribe_ms"]
                    assert len(times) == 6 and peak[2] >= 2, "Handy worker measurement missing"
                    first, warm = times[0], median(times[1:])
                    device = result["bound_backend"]
                if not device.startswith("MTL") or not peak[1]:
                    raise RuntimeError((name, device, peak))
                ref = normalize(case["reference"])
                errors = sum(_edit_counts(ref, normalize(result["text"])))
                rows.append(dict(app=name, clip=case["id"], device=device, words=len(ref), errors=errors,
                                 first_ms=first, warm_ms=warm, peak_rss_bytes=peak[0],
                                 peak_footprint_bytes=peak[1], processes=peak[2]))
    with args.output.open("w", newline="") as out:
        writer = csv.DictWriter(out, fieldnames=list(rows[0]), lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)
    for name in models:
        data = [r for r in rows if r["app"] == name]
        print(name, "word errors", sum(r["errors"] for r in data), "total ms", sum(r["warm_ms"] for r in data),
              {k: median(r[k] for r in data) for k in ("warm_ms", "first_ms", "peak_rss_bytes", "peak_footprint_bytes")})


if __name__ == "__main__":
    main()
