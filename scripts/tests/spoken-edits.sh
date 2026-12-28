#!/bin/bash
# Offline regression harness for generated speech clips and deterministic text edits.
set -euo pipefail
repo_root="$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)"
binary="${MICDROP_BIN:-$repo_root/target/release/micdrop}"
model_dir="${MICDROP_MODEL_DIR:-$repo_root/models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8}"
audio_dir="${SPOKEN_EDIT_AUDIO_DIR:-}"
strict=0
cleanup_level=medium
corrections=0
positional=0
lists=0
backtracks=0

while (($#)); do
    case "$1" in
        --strict) strict=1 ;;
        --corrections) corrections=1 ;;
        --positional) positional=1 ;;
        --lists) lists=1 ;;
        --backtracks) backtracks=1 ;;
        --cleanup)
            shift
            cleanup_level="${1:?--cleanup needs medium or high}"
            [[ "$cleanup_level" == "medium" || "$cleanup_level" == "high" ]] || {
                echo "--cleanup must be medium or high" >&2
                exit 2
            }
            ;;
        --binary) shift; binary="${1:?--binary needs a path}" ;;
        --model-dir) shift; model_dir="${1:?--model-dir needs a path}" ;;
        --audio-dir) shift; audio_dir="${1:?--audio-dir needs a path}" ;;
        -h|--help)
            cat <<'EOF'
Usage: scripts/tests/spoken-edits.sh [--strict] [--corrections] [--positional] [--lists] [--backtracks] [--cleanup medium|high] [--binary PATH] [--model-dir PATH] [--audio-dir DIR]

Synthesizes clips with macOS say by default, then transcribes each with local
Parakeet. Cases 0–11 use Samantha/Daniel/Karen at rate 160; cases 12–23 use
Moira/Rishi/Tessa at rate 165, both cycling by case. Use --audio-dir to reuse
existing WAV clips by fixture filename.
--corrections enables an additional synthetic correction/spelling group. With
--audio-dir, it reads clips from edits/ and spelling/ beneath that directory.
Without --audio-dir, it synthesizes those clips with Samantha/Daniel/Karen at
rate 160. This group is opt-in and does not change the default 24 cases.
--positional enables an independent positional correction group under
positional/ beneath --audio-dir. Without --audio-dir, it synthesizes the group
with Samantha/Daniel/Karen at rate 160. It can be combined with --corrections.
--lists enables a separate task and grocery list group under lists/ beneath
--audio-dir. Without --audio-dir, it synthesizes the group at rate 160.
--backtracks enables correction and literal-control cases under backtracks/
beneath --audio-dir. It can be combined with the other opt-in groups.
Medium is the default. High applies to both parser and audio second-stage text
cleanup; fixtures may provide separate High parser and audio expectations.
Parser and literal-preservation failures always fail. Audio mismatches are
reported and fail the command only with --strict. Missing clips and runtime
errors always fail.
EOF
            exit 0
            ;;
        *) echo "Unknown argument: $1" >&2; exit 2 ;;
    esac
    shift
done

[[ -x "$binary" ]] || { echo "Missing executable: $binary" >&2; exit 2; }
[[ -d "$model_dir" ]] || { echo "Missing Parakeet model directory: $model_dir" >&2; exit 2; }

tmp_dir="$(mktemp -d "${TMPDIR:-/tmp}/micdrop-spoken-edits.XXXXXX")"
trap 'rm -rf -- "$tmp_dir"' EXIT

python3 - "$repo_root/tests/spoken-edits.json" "$repo_root/tests/spoken-corrections.json" "$repo_root/tests/spoken-positional.json" "$repo_root/tests/spoken-lists.json" "$repo_root/tests/spoken-backtracks.json" "$audio_dir" "$binary" "$model_dir" "$tmp_dir" "$strict" "$cleanup_level" "$corrections" "$positional" "$lists" "$backtracks" <<'PY'
import json
import os
import pathlib
import subprocess
import sys

fixture_path, corrections_fixture_path, positional_fixture_path, lists_fixture_path, backtracks_fixture_path, audio_dir, binary, model_dir, temp_root, strict, cleanup_level, corrections, positional, lists, backtracks = sys.argv[1:]
temp_root = pathlib.Path(temp_root)
cases = json.loads(pathlib.Path(fixture_path).read_text())
enabled_groups = []
if corrections == "1":
    enabled_groups.extend(json.loads(pathlib.Path(corrections_fixture_path).read_text()))
if positional == "1":
    enabled_groups.extend(json.loads(pathlib.Path(positional_fixture_path).read_text()))
if lists == "1":
    enabled_groups.extend(json.loads(pathlib.Path(lists_fixture_path).read_text()))
if backtracks == "1":
    enabled_groups.extend(json.loads(pathlib.Path(backtracks_fixture_path).read_text()))
if not audio_dir:
    say = pathlib.Path("/usr/bin/say")
    if not say.is_file():
        print("runtime error: /usr/bin/say is required when --audio-dir is omitted", file=sys.stderr)
        sys.exit(2)
    audio_root = temp_root / "generated-audio"
    audio_root.mkdir(parents=True)
    first_voices = ["Samantha", "Daniel", "Karen"]
    second_voices = ["Moira", "Rishi", "Tessa"]
    for index, case in enumerate(cases):
        wav_path = audio_root / case["wav"]
        voices, rate = (first_voices, 160) if index < 12 else (second_voices, 165)
        try:
            generated = subprocess.run(
                [str(say), "-v", voices[(index if index < 12 else index - 12) % len(voices)], "-r", str(rate),
                 "--data-format=LEI16@16000", "-o", str(wav_path), case["spoken"]],
                text=True,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                timeout=60,
            )
        except subprocess.TimeoutExpired:
            print(f"synthesis error: {case['id']} timed out", file=sys.stderr)
            sys.exit(2)
        if generated.returncode or not wav_path.is_file() or wav_path.stat().st_size <= 4096:
            detail = generated.stderr.strip() or f"exit {generated.returncode}"
            print(f"synthesis error: {case['id']}: {detail}", file=sys.stderr)
            sys.exit(2)
    for group in enabled_groups:
        group_dir = audio_root / group["audio_group"]
        group_dir.mkdir(parents=True, exist_ok=True)
        for case in group["cases"]:
            for voice in ("Samantha", "Daniel", "Karen"):
                wav_path = group_dir / f"{voice}-{case['index']}.wav"
                try:
                    generated = subprocess.run(
                        [str(say), "-v", voice, "-r", "160", "--data-format=LEI16@16000", "-o", str(wav_path), case["spoken"]],
                        text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=60,
                    )
                except subprocess.TimeoutExpired:
                    print(f"synthesis error: {group['audio_group']}/{voice}-{case['index']}.wav timed out", file=sys.stderr)
                    sys.exit(2)
                if generated.returncode or not wav_path.is_file() or wav_path.stat().st_size <= 4096:
                    detail = generated.stderr.strip() or f"exit {generated.returncode}; output was missing or empty"
                    print(f"synthesis error: {group['audio_group']}/{voice}-{case['index']}.wav: {detail}", file=sys.stderr)
                    sys.exit(2)
    audio_dir = str(audio_root)
audio_dir = pathlib.Path(audio_dir)

def run(args, case_id, stage, timeout, cleanup="medium"):
    env = os.environ.copy()
    env["MICDROP_DATA_DIR"] = str(temp_root / case_id / stage)
    try:
        result = subprocess.run(
            [binary, "--model-dir", model_dir, "--cleanup", cleanup, *args],
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=env,
            timeout=timeout,
        )
    except subprocess.TimeoutExpired:
        return None, f"timed out after {timeout}s"
    if result.returncode:
        return None, result.stderr.strip() or f"exit {result.returncode}"
    # Remove only println's terminal newline. A final newline in an expected
    # numbered list is meaningful output and must survive comparison.
    return result.stdout[:-1] if result.stdout.endswith("\n") else result.stdout, None

def literal_status(actual, terms):
    missing = [term for term in terms if term not in actual]
    return "FAIL:" + ",".join(missing) if missing else "PASS"

print(f"cleanup={cleanup_level}")
print("id\tparser\tliteral\taudio\tsupplied_transcript\tparsed\trecognized\taudio_output")
parser_failures = 0
parser_passes = 0
parser_errors = 0
literal_failures = 0
literal_passes = 0
audio_failures = 0
audio_errors = 0
audio_passes = 0
for case in cases:
    case_id = case["id"]
    parse_expected = case.get("parse_expected_high", case["parse_expected"]) if cleanup_level == "high" else case["parse_expected"]
    parsed, error = run(["text", case["transcript"]], case_id, "parser", 30, cleanup_level)
    if error:
        parser_status = "ERROR"
        parser_failures += 1
        parser_errors += 1
        parsed = ""
    elif parsed == parse_expected:
        parser_status = "PASS"
        parser_passes += 1
    else:
        parser_status = "FAIL"
        parser_failures += 1

    terms = case.get("preserve", [])
    literals = literal_status(parsed, terms) if terms else "-"
    if terms and not literals.startswith("PASS"):
        literal_failures += 1
    elif terms:
        literal_passes += 1

    wav = audio_dir / case["wav"]
    recognized = ""
    if not wav.is_file():
        audio_status = "MISSING"
        audio_out = ""
        audio_errors += 1
    elif wav.stat().st_size <= 4096:
        audio_status = "ERROR"
        audio_out = ""
        audio_errors += 1
        error = f"empty WAV ({wav.stat().st_size} bytes)"
    else:
        transcribed, error = run(["transcribe", "--json", str(wav)], case_id, "audio", 300)
        if error:
            audio_status = "ERROR"
            audio_out = ""
            audio_errors += 1
        else:
            try:
                recognized = json.loads(transcribed)["text"]
            except (json.JSONDecodeError, KeyError, TypeError) as exc:
                audio_status = "ERROR"
                audio_out = ""
                audio_errors += 1
                error = f"invalid transcribe JSON: {exc}"
            else:
                audio_out, error = run(["text", recognized], case_id, "audio-text", 30, cleanup_level)
                if error:
                    audio_status = "ERROR"
                    audio_errors += 1
                    audio_out = ""
                elif audio_out == case["audio_expected"]:
                    audio_status = "PASS"
                    audio_passes += 1
                else:
                    audio_status = "FAIL"
                    audio_failures += 1

    quoted = lambda value: json.dumps(value, ensure_ascii=False)
    print(
        f"{case_id}\t{parser_status}\t{literals}\t{audio_status}\t"
        f"{quoted(case['transcript'])}\t{quoted(parsed)}\t{quoted(recognized)}\t{quoted(audio_out)}"
    )
    if parser_status != "PASS":
        print(f"  parser expected: {quoted(parse_expected)}; actual: {quoted(parsed)}")
    if audio_status in ("FAIL", "ERROR"):
        print(f"  audio expected: {quoted(case['audio_expected'])}; actual: {quoted(audio_out)}")
        if error:
            print(f"  audio detail: {error}")

print(
    f"summary ({cleanup_level}): parser pass={parser_passes}, fail={parser_failures - parser_errors}, "
    f"error={parser_errors}; literal pass={literal_passes}, fail={literal_failures}; "
    f"audio pass={audio_passes}, mismatch={audio_failures}, error/missing={audio_errors}"
)
base_failed = bool(parser_failures or literal_failures or audio_errors or (strict == "1" and audio_failures))
suite_failed = False
for group in enabled_groups:
    suite_name = group["audio_group"]
    parser_passes = parser_failures = audio_passes = audio_failures = audio_errors = 0
    print(f"{suite_name}: id\tparser\taudio\tsupplied_transcript\tparsed\trecognized\taudio_output")
    for case in group["cases"]:
        audio_expected = case.get("audio_expected_high", case["audio_expected"]) if cleanup_level == "high" else case["audio_expected"]
        for hypothesis_index, hypothesis in enumerate(case["hypotheses"]):
            name = f"{suite_name}-{case['id']}-{hypothesis_index}"
            parsed, error = run(["text", hypothesis["transcript"]], name, "parser", 30, cleanup_level)
            parse_expected = hypothesis.get("parse_expected_high", case.get("parse_expected_high", hypothesis["parse_expected"])) if cleanup_level == "high" else hypothesis["parse_expected"]
            if error:
                parser_status = "ERROR"
                parser_failures += 1
                parsed = ""
            elif parsed == parse_expected:
                parser_status = "PASS"
                parser_passes += 1
            else:
                parser_status = "FAIL"
                parser_failures += 1
            print(f"{case['id']}#{hypothesis_index}\t{parser_status}\t-\t{json.dumps(hypothesis['transcript'], ensure_ascii=False)}\t{json.dumps(parsed, ensure_ascii=False)}\t-\t-")
            if parser_status != "PASS":
                print(f"  parser expected: {json.dumps(parse_expected, ensure_ascii=False)}; actual: {json.dumps(parsed, ensure_ascii=False)}")
        for voice in ("Samantha", "Daniel", "Karen"):
            wav = audio_dir / suite_name / f"{voice}-{case['index']}.wav"
            name = f"{suite_name}-{voice}-{case['index']}"
            recognized = ""
            if not wav.is_file():
                status, audio_out, error = "MISSING", "", f"missing {wav}"
                audio_errors += 1
            elif wav.stat().st_size <= 4096:
                status, audio_out, error = "ERROR", "", f"empty WAV ({wav.stat().st_size} bytes)"
                audio_errors += 1
            else:
                recognized_json, error = run(["transcribe", "--json", str(wav)], name, "audio", 300)
                if error:
                    status, audio_out = "ERROR", ""
                    audio_errors += 1
                else:
                    try:
                        recognized = json.loads(recognized_json)["text"]
                    except (json.JSONDecodeError, KeyError, TypeError) as exc:
                        status, audio_out = "ERROR", ""
                        error = f"invalid transcribe JSON: {exc}"
                        audio_errors += 1
                    else:
                        audio_out, error = run(["text", recognized], name, "audio-text", 30, cleanup_level)
                        if error:
                            status = "ERROR"
                            audio_errors += 1
                            audio_out = ""
                        elif audio_out == audio_expected:
                            status = "PASS"
                            audio_passes += 1
                        else:
                            status = "FAIL"
                            audio_failures += 1
            print(f"{case['id']}:{voice}\t-\t{status}\t-\t-\t{json.dumps(recognized, ensure_ascii=False)}\t{json.dumps(audio_out, ensure_ascii=False)}")
            if status in ("FAIL", "ERROR", "MISSING"):
                print(f"  audio expected: {json.dumps(audio_expected, ensure_ascii=False)}; actual: {json.dumps(audio_out, ensure_ascii=False)}")
                if error:
                    print(f"  audio detail: {error}")
    print(f"{suite_name} summary: parser pass={parser_passes}, fail={parser_failures}; audio pass={audio_passes}, mismatch={audio_failures}, error/missing={audio_errors}")
    suite_failed |= bool(parser_failures or audio_errors or (strict == "1" and audio_failures))
if suite_failed:
    sys.exit(1)
if base_failed:
    sys.exit(1)
PY
