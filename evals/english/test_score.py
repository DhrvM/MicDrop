import unittest

from score import normalize, score


class NormalizeTests(unittest.TestCase):
    def test_casefold_apostrophe_and_punctuation(self):
        self.assertEqual(normalize("DON’T—stop, well-known!"), ["don't", "stop", "well", "known"])

    def test_unicode_words(self):
        self.assertEqual(normalize("Café déjà-vu"), ["café", "déjà", "vu"])


class ScoreTests(unittest.TestCase):
    def setUp(self):
        self.cases = [
            {"id": "a", "domain": "general", "length": "short", "reference": "red blue green", "terms": ["blue green"]},
            {"id": "b", "domain": "science", "length": "long", "reference": "alpha beta", "terms": ["alpha", "beta"]},
        ]

    def test_corpus_counts_and_phrase_recall(self):
        result = score(self.cases, {"a": "red blue gold", "b": ""})
        overall = result["overall"]
        self.assertEqual(overall["wer"]["substitutions"], 1)
        self.assertEqual(overall["wer"]["deletions"], 2)
        self.assertEqual(overall["wer"]["insertions"], 0)
        self.assertEqual(overall["wer"]["reference_words"], 5)
        self.assertAlmostEqual(overall["wer"]["wer"], 0.6)
        self.assertEqual(overall["exact_match_rate"], 0.0)
        self.assertEqual(overall["key_phrase_recall"]["hits"], 0)
        self.assertEqual(overall["key_phrase_recall"]["total"], 3)
        self.assertEqual(result["by_domain"]["general"]["cases"], 1)
        self.assertEqual(result["per_case"][1]["hypothesis"], "")

    def test_normalized_exact_match_and_contiguous_phrase(self):
        result = score([self.cases[0]], {"a": "RED, blue-green"})
        self.assertTrue(result["per_case"][0]["exact_match"])
        self.assertEqual(result["per_case"][0]["key_phrase_recall"]["hits"], 1)

    def test_id_alignment_validation(self):
        with self.assertRaisesRegex(ValueError, "missing"):
            score(self.cases, {"a": "red blue green"})
        with self.assertRaisesRegex(ValueError, "extra"):
            score([self.cases[0]], {"a": "red blue green", "x": "extra"})

    def test_duplicate_case_ids(self):
        with self.assertRaisesRegex(ValueError, "duplicate"):
            score([self.cases[0], dict(self.cases[0])], {"a": "red blue green"})

    def test_reference_and_term_validation(self):
        bad_reference = dict(self.cases[0], reference="---")
        with self.assertRaisesRegex(ValueError, "reference"):
            score([bad_reference], {"a": ""})
        bad_term = dict(self.cases[0], terms=["red green"])
        with self.assertRaisesRegex(ValueError, "not contained"):
            score([bad_term], {"a": ""})


if __name__ == "__main__":
    unittest.main()
