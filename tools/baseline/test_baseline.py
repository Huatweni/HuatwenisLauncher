import json
import unittest

from baseline import hotspots, popin, windows


def event(second, text):
    return f"2026-01-01T10:00:{second:02d}.000Z INFO larp_gpu::{text}"


HOST = "host: 30.0 fps, 33.3 ms/frame (copies), 5200 draws/frame; the card about 91% busy"
FG = "slfg: fg_state backend=streamline presented_per_real=2.00 status=ok"
TIMES = ("host: times between presents over 150 frames: shortest 30.0 ms, "
         "median 33.3, 95th percentile 40.1, 99th 50.2, longest 100.0")


class Diagnostic(unittest.TestCase):
    def test_association_and_missing_data(self):
        first, second = windows([
            event(0, "start"), event(1, FG), event(2, FG), event(3, TIMES),
            event(3, HOST), event(3, "host: own in use 8100 MB of a budget of 8000 MB, "
                                  "shared in use 1100 MB"), event(8, HOST)])
        self.assertEqual(first["shown_est_fps"], 60)
        self.assertEqual(first["generated_est_fps"], 30)
        self.assertEqual(first["free_mb"], -100)
        self.assertEqual(first["p99_ms"], 50.2)
        self.assertEqual(first["gpu_pct"], 91)
        for key in ("free_mb", "p99_ms", "shown_est_fps"):
            self.assertIsNone(second[key])

    def test_stale_data(self):
        row, = windows(["partial", event(1, TIMES), event(2, FG), event(9, HOST)])
        self.assertIsNone(row["p50_ms"])
        self.assertIsNone(row["shown_est_fps"])

    def test_fg_transition(self):
        off = FG.replace("2.00", "1.00").replace("ok", "off")
        row, = windows([event(1, FG), event(2, off), event(3, HOST)])
        self.assertEqual(row["shown_est_fps"], 45)
        self.assertEqual(row["fg_states"], "off=1 ok=1")

    def test_graph(self):
        lines = [json.dumps(dict(t="sub", gpu_us=t)) for t in (None, 42, 3200)]
        self.assertEqual([x["gpu_us"] for x in hotspots(lines)], [3200, 42])


TRIM = ("cardmem::trim: vram trim: tier {tier} (was warm); use 90% (7000 / 8000 MB); idle 5 s / 150 f "
        "(stretch x1); evicted: textures {a} ({b} MB), shadows 0 (0 MB), kept-mips {c} ({d} MB); "
        "remade 0 (0 soon) [total 0 / 0 soon]")
KEPT = ("keptagain: kept textures asked again (LARP_KEPT_AGAIN=1): the last 30 s: drops {d30}, "
        "asked again {a30} ({p30} per 1000 drops; within 60 s {a30}), drops passed over (protected) 1 "
        "(0 MB kept); the run: drops {d}, asked again {a} (0.0 per 1000), passed over {o} (3 MB); "
        "textures protected now 5")


class PopIn(unittest.TestCase):
    def lines(self):
        return [event(0, "start"),
                event(10, KEPT.format(d30=1000, a30=500, p30=500, d=1000, a=500, o=10)),
                event(10, TRIM.format(tier="critical", a=5, b=7, c=2, d=1)),
                event(40, TRIM.format(tier="warm", a=1, b=2, c=0, d=0)),
                event(50, KEPT.format(d30=1000, a30=100, p30=100, d=3000, a=800, o=30)),
                event(59, HOST)]

    def test_run_totals_and_tiers(self):
        pop = popin(self.lines())
        self.assertEqual((pop["drops"], pop["asked_again"], pop["passed_over"]), (3000, 800, 30))
        self.assertEqual(pop["asked_per_1000"], 266.7)
        self.assertEqual(pop["worst_30s_per_1000"], 500.0)
        self.assertEqual(pop["tier_seconds"], {"critical": 30.0, "warm": 19.0})
        self.assertEqual(pop["evicted_mb"], dict(textures_mb=9, shadows_mb=0, kept_mips_mb=1))

    def test_range_uses_the_counters_before_it(self):
        pop = popin(self.lines(), start=20)
        self.assertEqual((pop["drops"], pop["asked_again"]), (2000, 300))
        self.assertEqual(pop["asked_per_1000"], 150.0)

    def test_no_data(self):
        pop = popin([event(0, "start")])
        self.assertIsNone(pop["asked_per_1000"])
        self.assertEqual(pop["tier_seconds"], {})


if __name__ == "__main__":
    unittest.main()
