"""Scoring helpers for English transcription evaluations."""

from __future__ import annotations

import re
from collections import defaultdict
from typing import Any


_APOSTROPHES = str.maketrans({"’": "'", "‘": "'", "ʼ": "'", "＇": "'"})


def normalize(text: str) -> list[str]:
    """Case-fold text, normalize curly apostrophes, and return word tokens.

    Hyphens and all other punctuation are separators. Apostrophes are kept
    inside words (so ``can’t`` normalizes to ``can't``).
    """
    if not isinstance(text, str):
        raise TypeError("text must be a string")
    text = text.translate(_APOSTROPHES).casefold()
    # Unicode letters and digits form tokens; apostrophes are allowed only
    # between token characters. Underscores are punctuation here.
    return re.findall(r"[^\W_]+(?:'[^\W_]+)*", text, flags=re.UNICODE)


def _contains_phrase(words: list[str], phrase: list[str]) -> bool:
    width = len(phrase)
    return bool(width) and any(words[i : i + width] == phrase for i in range(len(words) - width + 1))


def _edit_counts(ref: list[str], hyp: list[str]) -> tuple[int, int, int]:
    """Return minimum-edit substitutions, deletions, and insertions."""
    # Store costs and predecessor operations, preferring substitution, then
    # deletion, then insertion on ties for stable, reproducible counts.
    rows, cols = len(ref) + 1, len(hyp) + 1
    costs = [[0] * cols for _ in range(rows)]
    prev = [[""] * cols for _ in range(rows)]
    for i in range(1, rows):
        costs[i][0], prev[i][0] = i, "D"
    for j in range(1, cols):
        costs[0][j], prev[0][j] = j, "I"
    for i in range(1, rows):
        for j in range(1, cols):
            same = ref[i - 1] == hyp[j - 1]
            options = [
                (costs[i - 1][j - 1] + (0 if same else 1), "M" if same else "S"),
                (costs[i - 1][j] + 1, "D"),
                (costs[i][j - 1] + 1, "I"),
            ]
            costs[i][j], prev[i][j] = min(options, key=lambda item: item[0])
    subs = dels = ins = 0
    i, j = len(ref), len(hyp)
    while i or j:
        op = prev[i][j]
        if op == "S":
            subs += 1
            i -= 1
            j -= 1
        elif op == "D":
            dels += 1
            i -= 1
        elif op == "I":
            ins += 1
            j -= 1
        else:
            i -= 1
            j -= 1
    return subs, dels, ins


def _aggregate(records: list[dict[str, Any]]) -> dict[str, Any]:
    subs = sum(r["wer"]["substitutions"] for r in records)
    dels = sum(r["wer"]["deletions"] for r in records)
    ins = sum(r["wer"]["insertions"] for r in records)
    ref_words = sum(r["wer"]["reference_words"] for r in records)
    hyp_words = sum(r["wer"]["hypothesis_words"] for r in records)
    total_terms = sum(r["key_phrase_recall"]["total"] for r in records)
    hits = sum(r["key_phrase_recall"]["hits"] for r in records)
    misses = [
        {"id": r["id"], "term": term}
        for r in records
        for term in r["key_phrase_recall"]["misses"]
    ]
    return {
        "cases": len(records),
        "wer": {
            "wer": (subs + dels + ins) / ref_words if ref_words else 0.0,
            "substitutions": subs,
            "deletions": dels,
            "insertions": ins,
            "reference_words": ref_words,
            "hypothesis_words": hyp_words,
        },
        "exact_match_rate": sum(r["exact_match"] for r in records) / len(records) if records else 0.0,
        "key_phrase_recall": {
            "hits": hits,
            "total": total_terms,
            "recall": hits / total_terms if total_terms else 0.0,
            "misses": misses,
        },
    }


def score(cases: list[dict[str, Any]], predictions: dict[str, str]) -> dict[str, Any]:
    """Score aligned reference cases against an id-to-hypothesis mapping."""
    if not isinstance(cases, list):
        raise TypeError("cases must be a list")
    if not isinstance(predictions, dict):
        raise TypeError("predictions must be a dict mapping ids to strings")
    seen: set[str] = set()
    for case in cases:
        if not isinstance(case, dict):
            raise TypeError("each case must be a dict")
        if "id" not in case:
            raise ValueError("each case must have an id")
        case_id = case["id"]
        if not isinstance(case_id, str) or not case_id:
            raise ValueError("case ids must be nonempty strings")
        if case_id in seen:
            raise ValueError(f"duplicate case id: {case_id}")
        seen.add(case_id)
        reference = case.get("reference")
        if not isinstance(reference, str) or not normalize(reference):
            raise ValueError(f"reference for {case_id} must be nonempty")
        terms = case.get("terms")
        if not isinstance(terms, list):
            raise ValueError(f"terms for {case_id} must be a list")
        ref_tokens = normalize(reference)
        for term in terms:
            if not isinstance(term, str) or not normalize(term):
                raise ValueError(f"terms for {case_id} must be nonempty strings")
            if not _contains_phrase(ref_tokens, normalize(term)):
                raise ValueError(f"term {term!r} is not contained in reference for {case_id}")
    missing = seen - set(predictions)
    extra = set(predictions) - seen
    if missing or extra:
        raise ValueError(f"prediction IDs do not align (missing={sorted(missing)}, extra={sorted(extra)})")
    for case_id, hypothesis in predictions.items():
        if not isinstance(hypothesis, str):
            raise TypeError(f"hypothesis for {case_id} must be a string")

    per_case = []
    for case in cases:
        case_id = case["id"]
        reference = case["reference"]
        hypothesis = predictions[case_id]
        ref_tokens, hyp_tokens = normalize(reference), normalize(hypothesis)
        subs, dels, ins = _edit_counts(ref_tokens, hyp_tokens)
        misses = [term for term in case["terms"] if not _contains_phrase(hyp_tokens, normalize(term))]
        total_terms = len(case["terms"])
        per_case.append({
            "id": case_id,
            "domain": case.get("domain"),
            "length": case.get("length"),
            "wer": {
                "wer": (subs + dels + ins) / len(ref_tokens),
                "substitutions": subs,
                "deletions": dels,
                "insertions": ins,
                "reference_words": len(ref_tokens),
                "hypothesis_words": len(hyp_tokens),
            },
            "exact_match": ref_tokens == hyp_tokens,
            "hypothesis": hypothesis,
            "reference": reference,
            "key_phrase_recall": {
                "hits": total_terms - len(misses),
                "total": total_terms,
                "recall": (total_terms - len(misses)) / total_terms if total_terms else 0.0,
                "misses": misses,
            },
        })
    by_domain: dict[str, list[dict[str, Any]]] = defaultdict(list)
    by_length: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for record in per_case:
        by_domain[str(record["domain"])].append(record)
        by_length[str(record["length"])].append(record)
    return {
        "overall": _aggregate(per_case),
        "by_domain": {key: _aggregate(by_domain[key]) for key in sorted(by_domain)},
        "by_length": {key: _aggregate(by_length[key]) for key in sorted(by_length)},
        "per_case": per_case,
    }
