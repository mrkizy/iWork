import base64
from unittest import TestCase

from native_timing import summary


def sample():
    rows = []
    for i, value in enumerate(["m", "mm", "m", "mm", "m", ""]):
        stamp = 100_000 + i * 1000
        key = "m" if i == 0 or value == "mm" else "delete"
        event = dict(received=i + 1, length=len(value), trusted=True, focused=True,
                     focusedNow=True, expected=True, ok=True, visible=True, visibleNow=True,
                     stillVisible=True, at=stamp + 1, frameAt=stamp + 7,
                     type="insertText" if key == "m" else "deleteContentBackward")
        gray = bytes([180 if value == "mm" else 0] * 64)
        duration = 15 if 0 < i < 5 else 30
        rows.append(dict(index=i, key=key, value=value, event=event, window=True,
                         pixels=dict(width=8, height=8, gray=base64.b64encode(gray).decode()),
                         epoch=stamp / 1000, captured=(stamp + duration) / 1000,
                         elapsedMs=duration, start=10 + i, end=10 + i + duration / 1000))
    return dict(step=1, visible=True, display=dict(
        id=1, width=900, height=756, online=True, active=True, asleep=False,
        keyWindow=True, appActive=True, windowVisible=True, viewportOnScreen=True), metrics=dict(
        count=4, rows=rows, area=[0, 0, 8, 8, 14], label="插话"))


class NativeTiming(TestCase):
    def test_requires_a_fully_visible_view_on_an_awake_display(self):
        for change in [None, {}, {"id": 0}, {"online": False}, {"active": False}, {"asleep": True},
                       {"keyWindow": False}, {"appActive": False}, {"windowVisible": False},
                       {"viewportOnScreen": False}]:
            result = sample()
            if change is None:
                result.pop("display")
            elif not change:
                result["display"] = {}
            else:
                result["display"].update(change)
            with self.assertRaises(ValueError):
                summary(result)

    def test_separates_prefix_and_cleanup_but_keeps_all_keys(self):
        data = summary(sample())
        self.assertEqual(data["samples"]["count"], 4)
        self.assertEqual(data["all_keys"]["count"], 6)
        self.assertAlmostEqual(data["samples"]["p95"], 15)
        self.assertAlmostEqual(data["all_keys"]["p95"], 30)

    def test_missing_untrusted_or_invisible_input_and_stale_pixels_fail(self):
        for mutate in [
            lambda rows: rows.pop(),
            lambda rows: rows[3]["event"].update(trusted=False),
            lambda rows: rows[2]["event"].update(focusedNow=False),
            lambda rows: rows[1]["event"].update(stillVisible=False),
            lambda rows: rows[1].update(window=False),
            lambda rows: rows[2].update(elapsedMs=2),
            lambda rows: rows[2].update(pixels=rows[1]["pixels"]),
            lambda rows: rows[2]["event"].update(at=0),
            lambda rows: rows[2]["event"].update(received=4),
            lambda rows: rows[0]["pixels"].update(
                gray=base64.b64encode(bytes(([180] * 6 + [0] * 2) * 8)).decode()),
        ]:
            with self.subTest(mutate=mutate):
                result = sample()
                mutate(result["metrics"]["rows"])
                with self.assertRaises(ValueError):
                    summary(result)
