"""Run the human reader benchmark and MicDrop-specific command checks."""
import argparse
import json
import os
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

from fixtures import HERE, OUTPUT, ROOT, corpus, decode, digest
from report import render
from noise import add_noise
from score import normalize, score

MODELS = {"parakeet": "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8",
          "whisper": "sherpa-onnx-whisper-turbo"}
EXAMPLES = ROOT / "target/release/examples"


def command_audio(commands, folder, recordings):
    folder.mkdir()
    voices = ["Samantha", "Daniel", "Karen", "Moira", "Rishi", "Tessa"]
    for i, c in enumerate(commands):
        path = folder / f"{c['id']}.wav"
        if recordings:
            shutil.copyfile(recordings / path.name, path)
        else:
            voice = voices[i % len(voices)]
            subprocess.run(["/usr/bin/say", "-v", voice, "-r", "160",
                            "--data-format=LEI16@16000", "-o", str(path), c["raw"]], check=True)
            c["synthetic_voice"] = voice
        c["audio_sha256"] = digest(path)


def evaluate(executable, args, ids):
    rows = {}
    for line in subprocess.check_output([EXAMPLES / executable, *args], text=True).splitlines():
        row = json.loads(line)
        key = row["id"]
        if key in rows:
            raise ValueError(f"Duplicate result for {key}")
        rows[key] = row
    if set(rows) != set(ids):
        raise ValueError(f"Unexpected result IDs: {set(ids) ^ set(rows)}")
    return rows


def summarize_commands(result):
    # A missing transcript cannot prove that a spoken erase command worked.
    checks = result["commands"]
    spoken = [c for c in checks if isinstance(c["spoken"], dict)]
    for c in spoken:
        data = c["spoken"]
        heard = bool(normalize(data["hypothesis"]))
        data["passed"] = heard and data["actual"] == c["expected"]
        data["words_match"] = heard and normalize(data["actual"]) == normalize(c["expected"])
    result["command_summary"] = {
        "exact_text": sum(c["passed"] for c in checks), "total_text": len(checks),
        "exact_spoken": sum(c["spoken"]["passed"] for c in spoken),
        "spoken_words_match": sum(c["spoken"]["words_match"] for c in spoken),
        "total_spoken": len(spoken),
    }


def check_ordinary(result, folder):
    rows = result["per_case"]
    path = folder / (result["backend"] + "-reader-input.json")
    raw = {row["id"]: row["hypothesis"] for row in rows}
    path.write_text(json.dumps(raw, indent=2) + "\n")
    checks = evaluate("eval_commands", ["--ordinary", path], raw)
    for row in rows:
        row["local_text"] = checks[row["id"]]["actual"]
    result["ordinary_edits"] = [key for key in raw if not checks[key]["passed"]]


def apply_noise(folder, commands, snr_db):
    for group, start in [("audio", 1000), ("commands", 2000)]:
        for i, path in enumerate(sorted((folder / group).glob("*.wav"))):
            add_noise(path, snr_db, start + i)
    for c in commands:
        if c["spoken"]:
            c["audio_sha256"] = digest(folder / "commands" / (c["id"] + ".wav"))


def safety_checks():
    references = json.loads((HERE / "safety.json").read_text())
    checks = evaluate("eval_commands", ["--safety"], [c["id"] for c in references])
    return [{**c, **checks[c["id"]]} for c in references]


def run(backend, folder, cases, commands, model, snr_db=None, outputs=None):
    spoken = [c["id"] for c in commands if c["spoken"]]
    ids = [c["id"] for c in commands]
    expected = [c["id"] for c in cases] + spoken
    if outputs is None:
        outputs = evaluate("eval_english", [model, folder, backend, *spoken], expected)
    if set(outputs) != set(expected):
        raise ValueError("Unexpected recognition IDs")
    result = score(cases, {c["id"]: outputs[c["id"]]["hypothesis"] for c in cases})
    result.update(backend=backend, model=model.name, threads=4, snr_db=snr_db,
                  safety=safety_checks(), safety_sha256=digest(HERE / "safety.json"),
                  corpus_sha256=digest(HERE / "cases.json"),
                  commands_sha256=digest(HERE / "commands.json"))
    for row, case in zip(result["per_case"], cases):
        row.update(case, **outputs[case["id"]])
        row["wav_sha256"] = digest(folder / "audio" / (case["id"] + ".wav"))
    check_ordinary(result, folder)
    reference = evaluate("eval_commands", ["--report-only"], ids)
    hypotheses = {key: outputs[key]["hypothesis"] for key in spoken}
    predictions = folder / f"{backend}-command-input.json"
    predictions.write_text(json.dumps(hypotheses, indent=2) + "\n")
    transformed = evaluate("eval_commands", [predictions], ids)
    result["commands"] = []
    for case in commands:
        key = case["id"]
        row = {**case, **reference[key]}
        if key in hypotheses:
            row["spoken"] = {**outputs[key], **transformed[key]}
        result["commands"].append(row)
    summary = result["overall"]
    keyphrases = summary["key_phrase_recall"]
    summarize_commands(result)
    passed = result["command_summary"]["exact_spoken"]
    exact = result["command_summary"]["exact_text"]
    safety = sum(c["passed"] for c in result["safety"])
    print(f"{backend}: WER {summary['wer']['wer']:.2%}, "
          f"terms {keyphrases['hits']}/{keyphrases['total']}, "
          f"safety {safety}/{len(result['safety'])}, text checks {exact}/{len(ids)}, spoken commands {passed}/{len(spoken)}", flush=True)
    (folder / f"{backend}.json").write_text(json.dumps(result, indent=2) + "\n")
    render(result, folder / f"{backend}.html")
    return (exact == len(ids) and passed == len(spoken) and not result["ordinary_edits"]
            and safety == len(result["safety"]))


def replay(backend, source, folder, cases, commands):
    """Replay the original hypotheses, never the previous transformed text."""
    old = json.loads((source / (backend + ".json")).read_text())
    for name in ("corpus", "commands"):
        filename = "cases.json" if name == "corpus" else "commands.json"
        if old[name + "_sha256"] != digest(HERE / filename):
            raise ValueError(f"Mismatched {name} in prior run")
    if old["backend"] != backend:
        raise ValueError("Backend mismatch")
    originals = {c["id"]: c for c in old["commands"]}
    outputs = {}
    for group, fixtures in [("audio", cases), ("commands", commands)]:
        (folder / group).mkdir(exist_ok=True)
        readers = {c["id"]: c for c in old["per_case"]}
        for case in fixtures:
            key = case["id"]
            if group == "commands":
                if not case["spoken"]:
                    continue
                previous = originals[key]
                row = previous["spoken"]
                expected_hash = previous["audio_sha256"]
                for field in ("synthetic_voice", "audio_sha256"):
                    if field in previous:
                        case[field] = previous[field]
            else:
                row = readers[key]
                expected_hash = row.get("wav_sha256")
            path = source / group / (key + ".wav")
            if expected_hash and digest(path) != expected_hash:
                raise ValueError(f"Recording mismatch for {key}")
            shutil.copyfile(path, folder / group / path.name)
            outputs[key] = {k: row[k] for k in ("id", "hypothesis", "audio_seconds", "decode_ms", "segments")}
    return run(backend, folder, cases, commands, Path(old["model"]), old.get("snr_db"), outputs)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--backend", choices=[*MODELS, "both"], default="parakeet")
    parser.add_argument("--models", type=Path, default=ROOT / "models")
    parser.add_argument("--recordings", type=Path, help="Use real command WAVs named by command ID")
    parser.add_argument("--snr-db", type=float, help="Add seeded room-like noise to all working WAVs")
    parser.add_argument("--replay", type=Path, help="Rescore a previous run without reloading speech models")
    parser.add_argument("--strict", action="store_true",
                        help="Exit nonzero after writing reports if any command result differs")
    args = parser.parse_args()
    if args.replay and (args.recordings or args.snr_db is not None):
        parser.error("Replay uses the original audio and cannot change recordings or SNR")
    if args.snr_db is not None and not -20 <= args.snr_db <= 60:
        parser.error("SNR must be between -20 and 60 dB")
    cases = corpus()
    commands = json.loads((HERE / "commands.json").read_text())
    ids = {c["id"] for c in commands}
    if len(ids) != len(commands) or not all(re.fullmatch("[a-z_]+", key) for key in ids):
        raise ValueError("Invalid or duplicate command ID")
    backends = MODELS if args.backend == "both" else [args.backend]
    for backend in backends:
        if not args.replay and not (args.models / MODELS[backend]).is_dir():
            parser.error(f"Install with ./scripts/download-models.sh {backend}")
    for crate, example in [("audio", "eval_english"), ("text", "eval_commands")]:
        if args.replay and crate == "audio":
            continue
        subprocess.run([ROOT / "scripts/cargo.sh", "build", "--release", "--locked",
                        "-p", "micdrop-" + crate, "--example", example],
                       cwd=ROOT, env={**os.environ, "CARGO_TARGET_DIR": str(ROOT / "target")}, check=True)
    OUTPUT.mkdir(parents=True, exist_ok=True)
    folder = Path(tempfile.mkdtemp(prefix="run-", dir=OUTPUT))
    print(f"Review results in {folder}", flush=True)
    if args.replay:
        passes = [replay(backend, args.replay, folder, cases, commands) for backend in backends]
    else:
        (folder / "audio").mkdir()
        decode(cases, folder / "audio")
        command_audio([c for c in commands if c["spoken"]], folder / "commands", args.recordings)
        if args.snr_db is not None:
            apply_noise(folder, commands, args.snr_db)
        passes = [run(backend, folder, cases, commands, args.models / MODELS[backend], args.snr_db)
                  for backend in backends]
    if args.strict and not all(passes):
        raise SystemExit("One or more command checks failed. See the reports above.")


if __name__ == "__main__":
    main()
