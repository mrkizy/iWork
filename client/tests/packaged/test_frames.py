"""基准校验必须对无效样本报错，不能只看一个好看的分位数。"""

from unittest import TestCase

from frames import quantiles, summarize


def sample(**changes):
    data = dict(
        test="zoom",
        visibility="visible",
        hidden=0,
        target=2,
        complete=True,
        changed=2,
        stopped=False,
        frames=[16, 17],
        actions=[2, 3],
        shown=[17, 18],
        screen=[1280, 800],
    )
    data.update(changes)
    return dict(visible=True, step=1, metrics=data)


class Measurements(TestCase):
    def test_nearest_rank_includes_tail(self):
        self.assertEqual(
            quantiles([10] * 94 + [22] * 4 + [90, 120]),
            dict(count=100, p50=10, p95=22, p99=90, maximum=120),
        )
        self.assertEqual(summarize(sample(), "zoom", 2)["frames"]["p95"], 17)

    def test_rejects_hidden_incomplete_and_unchanged_samples(self):
        for invalid in [
            dict(sample(), visible=False),
            sample(hidden=1),
            sample(visibility="hidden"),
            sample(target=1),
            sample(complete=False),
            sample(changed=1),
            sample(error="测试异常"),
            sample(stopped=True),
            sample(actions=[]),
            sample(frames=[1]),
            sample(shown=[1, float("nan")]),
            sample(shown=[1, -1]),
        ]:
            with self.subTest(observation=invalid), self.assertRaises(ValueError):
                summarize(invalid, "zoom", 2)

    def test_history_keeps_all_frames_while_waiting(self):
        result = summarize(
            sample(test="history", frames=[10, 20, 30, 40, 50], shown=[60, 90]), "history", 2
        )
        self.assertEqual(result["frames"]["count"], 5)
        self.assertEqual(result["shown"]["p95"], 90)
