import unittest

from slow_submit import profile


class SlowSubmitTests(unittest.TestCase):
    def test_round_trip(self):
        for newline in (b"\n", b"\r\n"):
            for bom in (b"", b"\xef\xbb\xbf"):
                data = bom + newline.join([b"[overrides]", b"# keep", b'LARP_CORES = "tiers"', b""])
                enabled = profile(data, True)
                self.assertIn(b'LARP_SLOW_SUBMIT_MS = "12"' + newline, enabled)
                self.assertEqual(profile(enabled, False), data)

    def test_existing_settings_are_preserved(self):
        existing = b'[overrides]\nLARP_SLOW_SUBMIT_MS = "5"\n'
        for enable in (True, False):
            with self.assertRaises(ValueError):
                profile(existing, enable)

    def test_keep_edits_made_between_runs(self):
        original = b'[overrides]\nLARP_FRAME_CAP = "60"\n'
        enabled = profile(original, True)
        self.assertEqual(profile(enabled.replace(b"60", b"90"), False), original.replace(b"60", b"90"))


if __name__ == "__main__":
    unittest.main()
