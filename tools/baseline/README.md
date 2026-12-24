# Offline baseline

Run from the checkout with Python 3.10+ and no extra packages. The default input
is the sibling Huatweni Launcher/logs/play.log.err. Run after playing and before
starting another session. No game process, driver changes or admin rights needed.

    python -B tools/baseline/baseline.py
    python -B tools/baseline/baseline.py --start 120 --end 300 --csv route-a.csv
    python -B tools/baseline/baseline.py saved.log.err --graph gpu/frame_graph.jsonl
    python -B tools/baseline/test_baseline.py

Repeat the same route, weather, camera and settings, changing one option per run.
Note the build and route times. Keep both play logs with each run. Select windows
by end time in seconds from the first timestamp. Allow about five seconds after
loading or exiting menus before the first selected end. The tool cannot identify
menus. CSV output requires a new filename.

Each row represents one engine reporting interval (roughly five seconds).
Summary means weight each available window equally. Percentiles come from title
present intervals within each window. Their medians are not whole-run percentiles.
GPU busy is the engine estimate. VRAM free is local budget minus usage at sample
time, which can go negative. Missing observations stay blank.

Shown FPS estimates multiply real FPS by the mean sampled presented_per_real
ratio in the interval. Added FPS estimates subtract the real frames. Transitions
and changing frame rates can skew estimates. Gaps over two seconds suppress them.
These are not display measurements.

Optional Mini-PIX input ranks timed command submissions in a separate burst.
The regular log has no individual pass timings. Queues can overlap and a submission
can contain multiple passes. Do not sum durations or infer specific effects.

## Pop-in numbers

After the window summary the tool prints a pop-in block from the same log: texture
drops, how many were asked for again (total and per 1000 drops, from the
`kept textures asked again` lines, which need `LARP_KEPT_AGAIN=1`), the worst
30-second reading, seconds spent in each `vram trim: tier` (time runs from one tier
line to the next, the last until the end of the selected range), the megabytes
the trim lines report as evicted, and the VRAM headroom (budget minus use). With
`--start` the drop counts are the last reading minus the one before the range.
Compare TEST 5 with TEST 3/4 by asked-again per 1000 drops first (TEST 3: 531, TEST 4:
761 over the run), then time in `critical` and `over-budget`, then real fps and p99.
Fewer drops with the same fps also counts as better: the cache is churning less.
