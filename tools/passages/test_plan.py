#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""The choice of passages and the table, without audio: python3 -I tools/passages/test_plan.py"""
import importlib.util
import json
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("plan", HERE / "plan.py")
plan = importlib.util.module_from_spec(spec)
spec.loader.exec_module(plan)


def blocks(audio, **other):
    n = len(audio)
    return {"audio": audio, "bass": [0.0] * n, "treble": [0.0] * n, "zero": [float(v == 0) for v in audio], **other}


class Choose(unittest.TestCase):
    def test_loudest_band(self):
        bass = [1e-6] * 600
        bass[300:400] = [1e-2] * 100
        start, level = plan.choose("bass", blocks([1e-3] * 600, bass=bass), 10)
        self.assertAlmostEqual(start, 30.0)
        self.assertAlmostEqual(level, plan.db(1e-2))

    def test_quiet_is_not_digital_black(self):
        audio = [1e-3] * 300 + [1e-7] * 200 + [0.0] * 300
        start, level = plan.choose("quiet", blocks(audio), 10)
        # up to a tenth of the passage may be black: the quietest one ends 1 s after the music
        self.assertAlmostEqual(start, 41.0)
        self.assertLess(level, plan.db(1e-7) + 0.1)
        with self.assertRaises(ValueError):
            plan.choose("quiet", blocks([0.0] * 300), 10)

    def test_step_is_inside_the_passage(self):
        audio = [1e-8] * 400 + [1e-2] * 400
        start, rise = plan.choose("step", blocks(audio), 30)
        self.assertAlmostEqual(start, 20.0)
        self.assertAlmostEqual(rise, 60.0, places=3)

    def test_step_from_black_counts_from_the_floor(self):
        audio = [0.0] * 300 + [0.5] * 300
        self.assertAlmostEqual(plan.choose("step", blocks(audio), 30)[1], -plan.FLOOR_DB, places=3)

    def test_short_recording(self):
        self.assertEqual(plan.choose("bass", blocks([1e-3] * 100), 30)[0], 0.0)
        with self.assertRaises(ValueError):
            plan.choose("step", blocks([1e-3] * 100), 30)
        with self.assertRaises(ValueError):
            plan.choose("loudest", blocks([1e-3] * 100), 5)


    def test_loud_and_fade_choose_the_same(self):
        b = blocks([1e-3] * 300 + [1e-1] * 100 + [1e-3] * 200)
        self.assertEqual(plan.choose("loud", b, 10), plan.choose("fade", b, 10))
        self.assertAlmostEqual(plan.choose("loud", b, 10)[0], 30.0)

    def test_part(self):
        b = blocks([1e-2] * 50 + [1e-1] * 50 + [1e-3] * 400 + [1e-4] * 50 + [1e-2] * 50)
        self.assertAlmostEqual(plan.choose_in("loud", b, 5)[0], 5.0)
        self.assertAlmostEqual(plan.choose_in("loud", b, 5, [20, None])[0], 55.0)
        self.assertAlmostEqual(plan.choose_in("quiet", b, 5, [-15, None])[0], 50.0)
        self.assertLess(plan.choose_in("loud", b, 5, [10, 45])[0], 40.1)
        with self.assertRaises(ValueError):
            plan.choose_in("loud", b, 5, [90, 120])

    def test_fade(self):
        self.assertEqual(plan.fade_gain_db(0.2), 0)
        self.assertAlmostEqual(plan.fade_gain_db(0.888888), -120, places=2)
        self.assertIsNone(plan.fade_gain_db(0.9))


class Names(unittest.TestCase):
    path = "Some Bänd/An Album [2023]/01 - Don\u2019t Stop.flac"

    def test_matches(self):
        for wish, want in (({"match": ["some band", "dont stop"]}, True),
                           ({"match": ["an album", ["missing", "2023"]]}, True),
                           ({"match": ["alb"]}, False),  # whole words
                           ({"match": ["some band", ".dsf"]}, False),
                           ({"match": ["some band"], "not": ["live"]}, True),
                           ({"match": ["some band"], "not": ["stop"]}, False)):
            self.assertEqual(plan.matches(self.path, wish), want, wish)

    def test_why_no_match_has_no_names(self):
        text = plan.why_no_match({"match": ["some band", ["x", "y"]]}, [self.path, "some band/disc.iso"])
        self.assertEqual(text, "'some band': 1 .flac, 1 .iso; 'x or y': no file")


class Lists(unittest.TestCase):
    good = {"id": "a", "path": "x/y.flac", "measure": "bass", "start_s": 0, "length_s": 30}

    def test_free_list(self):
        got = {p["id"] for p in plan.check_list(json.loads((HERE / "free.json").read_text()))}
        wanted = json.loads((HERE / "wanted-free.json").read_text())
        self.assertEqual(got, {w["id"] for w in wanted["wanted"]})
        for f in wanted["files"]:
            self.assertRegex(f["sha1"], "^[0-9a-f]{40}$")
            self.assertTrue(f["url"].startswith("https://") and f["licence"] and f["by"], f["file"])

    def test_wanted(self):
        for name in ("wanted-free.json", "wanted-own.json"):
            w = json.loads((HERE / name).read_text())["wanted"]
            self.assertEqual(len(w), len({x["id"] for x in w}))
            for x in w:
                self.assertIn(x["measure"], plan.MEASURES)
                self.assertTrue(x["match"] and x["tests"] and 30 <= x["length_s"] <= 60, x["id"])
                self.assertLessEqual(set(x), {"id", "tests", "match", "not", "rate", "part", "measure", "length_s"})
                self.assertFalse(x["measure"] in plan.PCM_ONLY and ".dsf" in x["match"], x["id"])

    def test_refused(self):
        for bad in ({"path": "/abs.flac"}, {"path": "../out.flac"}, {"id": "a b"}, {"measure": "x"}, {"length_s": 500}, {"start_s": -1}):
            with self.assertRaises(ValueError, msg=bad):
                plan.check_list({"passages": [{**self.good, **bad}]})
        for bad in ([], [self.good, self.good]):
            with self.assertRaises(ValueError):
                plan.check_list({"passages": bad})


class Report(unittest.TestCase):
    side = {"error_db": -120.0, "peak_dbsacd": -3.0, "limited": 0, "clipped": 0, "resets": 0}

    def test_table_and_status(self):
        ok = {"id": "a", "base": self.side, "new": {**self.side, "error_db": -125.0}}
        text = plan.table([ok, {"id": "b", "skipped": "DSD source"}, {"id": "c", "failed": "no file"}])
        self.assertIn("-120.0 (-5.0)", text)
        self.assertEqual(len({line.count("|") for line in text.splitlines()}), 1)
        self.assertEqual(plan.verdict([ok, {"id": "b", "skipped": "DSD source"}])[0], 0)
        self.assertEqual(plan.verdict([{"id": "a", "base": self.side, "new": {**self.side, "resets": 1}}])[0], 1)
        self.assertEqual(plan.verdict([ok, {"id": "c", "failed": "no file"}])[0], 2)
        self.assertEqual(plan.verdict([{"id": "b", "skipped": "DSD source"}])[0], 2)


if __name__ == "__main__":
    unittest.main()
