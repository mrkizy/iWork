from unittest import TestCase

from stream_timing import summary, bind, streams


class StreamTiming(TestCase):
    def setUp(self):
        self.rows = [(1, 101, 230, "新：CLOUD12".encode()), (2, 406, 520, b"end")]
        self.packets = [(100010, 8), (109005, 5), (405901, 3)]
        start = dict(markers=["CLOUD12"], start=77)
        self.start = dict(visible=True, metrics=start)
        frame = dict(marker="CLOUD12", added=110, first=120, painted=137,
                     rects=[[1, 1, 12, 6]], next=[[1, 1, 12, 6]])
        self.end = dict(visible=True, metrics=dict(start, hidden=0, interrupted=False, unseen=[],
                                                   frames=[frame], end=174))

    def test_uses_actual_utf8_boundaries_and_serialized_earliest_clock(self):
        result = summary(self.rows, {1: self.packets, 2: [(100050, 14)]}, self.start, self.end)
        self.assertEqual(result["connection"], 1)
        self.assertAlmostEqual(result["first_to_visible_ms"]["p95"], 37.99)
        self.assertAlmostEqual(result["complete_to_visible_ms"]["p95"], 28.995)
        self.assertEqual(result["samples"][0]["last_packet"], 1)

    def test_excludes_hidden_stale_and_ambiguous_matches(self):
        for other in [self.packets[:-1], [(108230, 13), (405901, 3)],
                      [(100010, 14), (405901, 2)], self.packets + [(502200, 1)]]:
            with self.assertRaises(ValueError):
                bind(self.rows, {1: other})
        with self.assertRaises(ValueError):
            bind(self.rows, {1: self.packets, 2: self.packets})
        for invalid in [dict(hidden=1), dict(unseen=["CLOUD12"]), dict(interrupted=True),
                        dict(start=91), dict(frames=[])]:
            with self.assertRaises(ValueError):
                summary(self.rows, {1:self.packets}, self.start,
                        dict(visible=True, metrics=dict(self.end["metrics"], **invalid)))

    def test_logged_extra_field_is_an_error(self):
        import json
        fields = dict(bytes=3, received_us=100, connection=1, message="agent text frame")
        row = dict(target="iwork_agent_acp::latency", fields=fields)
        self.assertEqual(streams([json.dumps(row)]), {1: [(100, 3)]})
        fields["body"] = "not permitted"
        with self.assertRaises(ValueError):
            streams([json.dumps(row)])
