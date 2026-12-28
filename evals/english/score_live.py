"""Compare the two modes emitted by the micdrop-audio live_replay example."""
import json
import statistics
import sys
from pathlib import Path

from score import normalize, _edit_counts


def main(path):
    cases = {case["id"]: normalize(case["reference"])
             for case in json.loads(Path(__file__).with_name("cases.json").read_text())}
    data = {False: {}, True: {}}
    for line in Path(path).read_text().splitlines():
        row = json.loads(line)
        case = row["id"]
        mode = data[row["incremental"]]
        if case in mode or case not in cases:
            raise ValueError(f"Unknown or duplicate recording {case}")
        mode[case] = row
    if not data[False] or data[False].keys() != data[True].keys():
        raise ValueError("Expected paired replays")
    for incremental, group in data.items():
        errors, pairs, triples = 0, [], []
        for key, row in group.items():
            reference = cases[key]
            errors += sum(_edit_counts(reference, normalize(row["final"])))
            for n, times in [(2, pairs), (3, triples)]:
                for ms, text in row["changes"]:
                    if normalize(text)[:n] == reference[:n]:
                        times.append(ms)
                        break
        print(json.dumps({
            "incremental": incremental,
            "clips": len(group),
            "word_errors": errors,
            "first_two_correct_by_1300_ms": sum(t <= 1300 for t in pairs),
            "first_two_matching_clips": len(pairs),
            "first_two_median_ms": statistics.median(pairs) if pairs else None,
            "first_three_correct_by_1300_ms": sum(t <= 1300 for t in triples),
            "release_decode_median_ms": statistics.median(r["release_ms"] for r in group.values()),
            "preview_decodes": sum(r["calls"] for r in group.values()),
            "exact_hits": sum(r["hits"] for r in group.values()),
            "endpoints": sum(r["endpoints"] for r in group.values()),
        }))
    changed = [key for key in data[False] if data[False][key]["final"] != data[True][key]["final"]]
    if changed:
        raise SystemExit(f"Final text differed on {changed}")


if __name__ == "__main__":
    main(sys.argv[1])
