import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import profile_trial as trial

BASE = b"""[meta]
profile = "for-my-love"
console = "series-s"
[display]
resolution = "2560x1440" # keep
[graphics]
upscaler = "dlss"
upscaler_mode = "balanced"
frame_generation = "2x"
view_distance = "1.50"
""".replace(b"\n", b"\r\n")


class TestTrial(unittest.TestCase):
    def test_isolated_changes(self):
        low = trial.change(BASE, "1080p")
        self.assertEqual(low, BASE.replace(b"2560x1440", b"1920x1080"))
        self.assertEqual(trial.change(low, "quality"), low.replace(b"balanced", b"quality"))
        self.assertEqual(trial.change(low, "no-fg"), low.replace(b"2x", b"off"))
        owner = BASE.replace(b"for-my-love", b"huatweni")
        self.assertEqual(trial.change(trial.change(owner, "125"), "150"), owner)
        for name in ("125", "quality", "balanced"):
            with self.assertRaises(ValueError):
                trial.change(BASE, name)

    def test_performance_at_1440p_remains_selected(self):
        current = BASE.replace(b"balanced", b"performance")
        low = trial.change(current, "1080p")
        self.assertEqual(low, current.replace(b"2560x1440", b"1920x1080"))
        self.assertEqual(trial.change(low, "balanced"), low.replace(b"performance", b"balanced"))
        self.assertEqual(trial.change(current, "no-fg"), current.replace(b"2x", b"off"))
        with self.assertRaises(ValueError):
            trial.change(low, "quality")

    @patch("profile_trial.closed")
    def test_restore_refuses_later_changes(self, closed):
        with tempfile.TemporaryDirectory() as directory:
            p = Path(directory) / "lmb.toml"
            p.write_bytes(BASE)
            trial.run(p, "1080p")
            self.assertEqual(p.read_bytes(), BASE)
            closed.side_effect = RuntimeError
            with self.assertRaises(RuntimeError):
                trial.run(p, "1080p", apply=True)
            closed.side_effect = None
            trial.run(p, "1080p", apply=True)
            backup = next(p.parent.glob("settings-backup/*/lmb.toml"))
            new = p.read_bytes()
            p.write_bytes(new + b"# newer")
            with self.assertRaises(ValueError):
                trial.run(p, "1080p", backup, True)
            p.write_bytes(new)
            trial.run(p, "1080p", backup, True)
            self.assertEqual(p.read_bytes(), BASE)


if __name__ == "__main__":
    unittest.main()
