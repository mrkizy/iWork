import unittest
from unittest.mock import patch

from startup import check, timing


class StartupTiming(unittest.TestCase):
    def setUp(self):
        self.run = dict(pid=51, created=1000.0, entered=1000.331, ready=1000.433,
                        visible=True, restoring=True, step=0,
                        metrics=dict(rows=[dict(captured=1000.450), dict(captured=1000.479)]))

    @patch("startup.native_timing.summary", return_value={"pixels_changed": 111})
    def test_ac10_includes_the_whole_client_startup_and_the_second_glyph(self, check):
        t = timing(self.run)
        self.assertAlmostEqual(t["time_ms"], 479)
        self.assertEqual(t["pixels_changed"], 111)
        check.assert_called_once_with(self.run)
        for invalid in [dict(ready=1000.5), dict(entered=999), dict(ready=999.3),
                        dict(restoring=False), dict(created=0), dict(created=float("nan"))]:
            with self.assertRaises(ValueError):
                timing({**self.run, **invalid})

    def test_ac10_never_accepts_no_window_or_missed_snapshot(self):
        with self.assertRaises(ValueError):
            timing({**self.run, "visible": False, "metrics": {"count": 2, "rows": []}})

    def test_ac10_checks_every_launch_not_an_average(self):
        samples = [dict(event="cold" if i == 0 else "reopen", daemon=[74, 100.5], time_ms=700)
                   for i in range(5)]
        samples[2]["time_ms"] = 1000
        check(samples)
        with self.assertRaises(ValueError):
            check(samples[1:])
        with self.assertRaises(ValueError):
            check([*samples[:-1], {**samples[-1], "daemon": [74, 200.5]}])
        for i in range(5):
            with self.assertRaises(ValueError):
                check([*samples[:i], {**samples[i], "time_ms": 1000.001}, *samples[i + 1:]])
