"""Summarize host telemetry without running or modifying the game."""
import argparse
import csv
import json
import re
from collections import Counter
from datetime import datetime
from pathlib import Path
from statistics import mean, median

DEFAULT = Path(__file__).resolve().parents[3] / "Huatweni Launcher/logs/play.log.err"
ANSI = re.compile(r"\x1b\[[0-9;]*m")
HOST = re.compile(r"host:\s+([\d.]+) fps, ([\d.]+) ms/frame .*? ([\d.]+) draws/frame")
TIMES = re.compile(r"times between presents over (\d+) frames: .*?median ([\d.]+), "
                   r"95th percentile ([\d.]+), 99th ([\d.]+), longest ([\d.]+)")
MEM = re.compile(r"own in use (\d+) MB of a budget of (\d+) MB.*?in use (\d+) MB")
TIER = re.compile(r"vram trim: tier (\w[\w-]*) \(was \w[\w-]*\); use (\d+)%.*?evicted: textures (\d+) "
                  r"\((\d+) MB\), shadows (\d+) \((\d+) MB\), kept-mips (\d+) \((\d+) MB\)")
KEPT = re.compile(r"kept textures asked again.*?the last 30 s: drops (\d+), asked again (\d+) .*?"
                  r"the run: drops (\d+), asked again (\d+) .*?passed over (\d+) \((\d+) MB\)")
FG = re.compile(r"fg_state .*?presented_per_real=([\d.]+) status=(\w+)")


def windows(lines):
    rows, ratios, states = [], [], Counter()
    origin = previous = timing = None
    for raw in lines:
        line = ANSI.sub("", raw)
        try:
            now = datetime.fromisoformat(line.split(maxsplit=1)[0].replace("Z", "+00:00"))
        except (ValueError, IndexError):
            continue
        origin = origin or now
        if m := FG.search(line):
            ratios.append((now, float(m[1])))
            states[m[2]] += 1
        elif m := TIMES.search(line):
            timing = now, m.groups()
        elif m := HOST.search(line):
            fps, ms, draws = map(float, m.groups())
            elapsed = (now - origin).total_seconds()
            busy = re.search(r"about (\d+)% busy", line)
            row = dict(utc=now.isoformat(), end_s=round(elapsed, 3), real_fps=fps,
                       avg_ms=ms, draws=draws, gpu_pct=int(busy[1]) if busy else None,
                       frames=None, p50_ms=None, p95_ms=None, p99_ms=None, max_ms=None,
                       used_mb=None, budget_mb=None, free_mb=None, shared_mb=None,
                       fg_samples=len(ratios), fg_states=" ".join(
                           f"{k}={v}" for k, v in sorted(states.items())),
                       shown_est_fps=None, generated_est_fps=None)
            if timing and 0 <= (now - timing[0]).total_seconds() < 1:
                count, *stats = timing[1]
                row.update(zip(("p50_ms", "p95_ms", "p99_ms", "max_ms"), map(float, stats)))
                row["frames"] = int(count)
            # Avoid extrapolating one FG reading across a gap in telemetry.
            start = previous or origin
            points = [start, *(t for t, _ in ratios), now]
            if ratios and all(0 <= (b-a).total_seconds() <= 2 for a, b in zip(points, points[1:])):
                ratio = mean(r for _, r in ratios)
                row["shown_est_fps"] = round(fps * ratio, 2)
                row["generated_est_fps"] = round(fps * (ratio - 1), 2)
            rows.append(row)
            previous, timing = now, None
            ratios.clear()
            states.clear()
        elif (m := MEM.search(line)) and previous and 0 <= (now-previous).total_seconds() < 1:
            used, budget, shared = map(int, m.groups())
            rows[-1].update(used_mb=used, budget_mb=budget, free_mb=budget-used, shared_mb=shared)
    return rows


def popin(lines, start=0.0, end=float("inf")):
    """Texture pop-in numbers: drops, asked-again, time in each trim tier, evicted MB.

    Times are seconds from the first timestamp, like the window rows. The kept-texture
    counters are cumulative for the run, so drops and asked-again are the last reading
    minus the one before the range (or zero).
    """
    origin = first = last = None
    tiers, tier_at, evicted, trims = Counter(), None, Counter(), 0
    kept_before, kept_last, worst30 = (0, 0, 0, 0), None, (0.0, 0, 0)
    for raw in lines:
        line = ANSI.sub("", raw)
        try:
            now = datetime.fromisoformat(line.split(maxsplit=1)[0].replace("Z", "+00:00"))
        except (ValueError, IndexError):
            continue
        origin = origin or now
        t = (now - origin).total_seconds()
        if t > end:
            break
        if m := KEPT.search(line):
            reading = tuple(int(x) for x in (m[3], m[4], m[5], m[6]))
            if t < start:
                kept_before = reading
            elif t >= start:
                kept_last = reading
                drops30, again30 = int(m[1]), int(m[2])
                if drops30 >= 200 and again30 * 1000 / drops30 > worst30[0]:
                    worst30 = (again30 * 1000 / drops30, drops30, again30)
        elif (m := TIER.search(line)) and t >= start:
            first = first if first is not None else t
            if tier_at:
                tiers[tier_at[0]] += t - tier_at[1]
            tier_at = (m[1], t)
            trims += 1
            evicted["textures_mb"] += int(m[4])
            evicted["shadows_mb"] += int(m[6])
            evicted["kept_mips_mb"] += int(m[8])
        if t >= start:
            last = t
    if tier_at and last is not None:
        tiers[tier_at[0]] += max(0.0, last - tier_at[1])
    result = dict(tier_seconds={k: round(v, 1) for k, v in tiers.items()}, tier_changes=trims,
                  evicted_mb=dict(evicted), drops=0, asked_again=0, asked_per_1000=None,
                  passed_over=0, worst_30s_per_1000=round(worst30[0], 1) if worst30[1] else None)
    if kept_last:
        drops, again, passed = (kept_last[i] - kept_before[i] for i in range(3))
        result.update(drops=drops, asked_again=again, passed_over=passed,
                      asked_per_1000=round(again * 1000 / drops, 1) if drops else None)
    return result


def popin_report(pop, rows):
    print("Pop-in (kept-texture churn; lower asked-again per 1000 drops is better)")
    drops, again = pop["drops"], pop["asked_again"]
    per = "unavailable" if pop["asked_per_1000"] is None else f"{pop['asked_per_1000']}"
    print(f"Texture drops {drops}, asked again {again}, per 1000 drops {per}, "
          f"protected (passed over) {pop['passed_over']}")
    if pop["worst_30s_per_1000"] is not None:
        print(f"Worst 30 s reading: {pop['worst_30s_per_1000']} asked again per 1000 drops")
    seconds = pop["tier_seconds"]
    total = sum(seconds.values())
    if total:
        print("Time in trim tier: " + ", ".join(
            f"{k} {v:.0f} s ({100 * v / total:.0f}%)" for k, v in sorted(seconds.items(), key=lambda x: -x[1])))
    else:
        print("Time in trim tier: unavailable (no trim tier lines)")
    ev = pop["evicted_mb"]
    print(f"Evicted by trim passes (MB, as logged at tier lines): textures {ev.get('textures_mb', 0)}, "
          f"shadows {ev.get('shadows_mb', 0)}, kept mips {ev.get('kept_mips_mb', 0)}")
    free = [r["free_mb"] for r in rows if r["free_mb"] is not None]
    if free:
        low = sum(1 for x in free if x < 0.1 * max(r["budget_mb"] for r in rows if r["budget_mb"]))
        print(f"VRAM headroom to budget MB: mean {mean(free):.0f}, minimum {min(free)}; "
              f"{100 * low / len(free):.0f}% of readings under 10% of the budget")


def hotspots(lines):
    timed = []
    for line in lines:
        if not line.strip():
            continue
        entry = json.loads(line)
        if entry.get("t") == "sub" and entry.get("gpu_us") is not None:
            timed.append(entry)
    return sorted(timed, key=lambda x: x["gpu_us"], reverse=True)[:5]


def report(rows):
    print(f"{len(rows)} host windows ending at {rows[0]['end_s']} to {rows[-1]['end_s']} s")
    for field, label, statistic in [
        ("real_fps", "Mean real FPS", mean),
        ("shown_est_fps", "Estimated shown FPS (mean)", mean),
        ("generated_est_fps", "Estimated added FPS (mean)", mean),
        ("gpu_pct", "Mean GPU busy %", mean),
        ("free_mb", "Minimum VRAM budget remaining MB", min),
        ("p50_ms", "Median window p50 ms", median),
        ("p95_ms", "Median window p95 ms", median),
        ("p99_ms", "Median window p99 ms", median),
        ("max_ms", "Longest present interval ms", max),
    ]:
        values = [r[field] for r in rows if r[field] is not None]
        result = f"{statistic(values):.2f} ({len(values)} windows)" if values else "unavailable"
        print(f"{label}: {result}")
    print("Slowest windows (UTC end, real FPS, GPU %, draws/frame, p99 ms, VRAM free MB, FG samples)")
    for r in sorted(rows, key=lambda x: x["real_fps"])[:5]:
        print(*(r[k] for k in ("utc", "real_fps", "gpu_pct", "draws", "p99_ms", "free_mb", "fg_states")))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", nargs="?", type=Path, default=DEFAULT)
    parser.add_argument("--start", type=float, default=0, help="first window end in seconds")
    parser.add_argument("--end", type=float, default=float("inf"), help="last window end in seconds")
    parser.add_argument("--csv", type=Path, help="new timeline file")
    parser.add_argument("--graph", type=Path, help="optional Mini-PIX frame_graph.jsonl")
    args = parser.parse_args()
    try:
        with args.log.open(encoding="utf-8-sig", errors="replace") as source:
            rows = [r for r in windows(source) if args.start <= r["end_s"] <= args.end]
        if not rows:
            parser.error("no host FPS windows in the selected log range")
        report(rows)
        with args.log.open(encoding="utf-8-sig", errors="replace") as source:
            popin_report(popin(source, args.start, args.end), rows)
        if args.graph:
            with args.graph.open(encoding="utf-8-sig") as source:
                top = hotspots(source)
            print("Mini-PIX slowest submissions (GPU ms, frame, queue, submission, draws)")
            if not top:
                print("No timed submissions")
            for s in top:
                print(round(s["gpu_us"]/1000, 3), s["f"], s["queue"], s["sub_ord"], s["draws"])
        if args.csv:
            with args.csv.open("x", encoding="utf-8", newline="") as out:
                writer = csv.DictWriter(out, fieldnames=rows[0])
                writer.writeheader()
                writer.writerows(rows)
    except (OSError, ValueError, KeyError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
