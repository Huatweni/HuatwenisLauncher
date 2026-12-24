# Texture submission diagnostics

This engine-only change uses the existing slow submission profiler. It does not
change presets, cache keys, allocation policy, the streaming budget or visual effects.
It is off by default. A build containing this commit is required for the new fields.

## Capture a comparison

1. Keep the same engine, launcher settings, route, time of day and camera. Warm the
   shader cache first. Save a run with profiling off to check for measurement overhead.
2. With the game and launcher closed, back up lmb.toml. Use the existing
   tools/baseline/slow_submit.py helper with the settings path and --enable.
   This sets LARP_SLOW_SUBMIT_MS to 12 in overrides. Leave other profiling off.
3. Repeat the drive. Note hitch times. Save play.log and play.log.err before the next
   launch. Use --disable with the same settings path after closing the launcher.
4. Compare a settings change in a separate session. Do not mix a new visual preset
   or a frame generation update into the before/after pair.

## Read the log

Find "host: slow submission" in play.log.err. All durations on that line are
CPU elapsed milliseconds. The first number covers the entire submission.
The leading stages include their children. The detail section accumulates
exclusive time across the submission thread. A nested detail pauses its parent.
Do not add detail numbers to stage totals. Details can occur in multiple stages.
The writer rate-limits lines and counts skipped samples. Missing lines do not
prove that no stall occurred. Sub-millisecond values may round to zero.

| Detail | What it measures |
|---|---|
| pool_send | Pool heap work before texture submission |
| mip_queue, mip_trim, mip_lock | Collecting mip operations, remaining trim overhead and acquiring the mip registry lock |
| trim_ram, trim_check | Sampling system RAM and checking whether the texture store needs a budget refresh |
| trim_budget, trim_store | Checking card figures before a drain and applying the texture store limits after it |
| trim_share | Initial adjustment of the number of protected entries |
| trim_prune | Reading completed work and retiring accounting for past drops |
| trim_figures | Card budget lookup inside the store |
| trim_limit | Enforcing the kept-byte ceiling, including oldest-entry removal |
| trim_reserve | Querying free texture heap space for the reserve |
| trim_drop_for | Reclaiming the remaining reserve deficit, including oldest-entry removal |
| trim_drain, trim_empty | Deferred cleanup dispatch (including budget snapshot locking) and empty texture heap retention |
| trim_spill_textures, trim_spill_rt | Releasing spare texture heaps and ray tracing slabs under pressure |
| trim_spill_mips, trim_spill_heaps, trim_spill_pool | Trimming retained mips, idle heaps and spare card pool blocks under pressure |
| mip_burst, mip_send | Preparing parallel creation jobs and remaining mip dispatch, copies and bookkeeping |
| tex_queue, tex_drain | Collecting pending texture events and processing drained copies |
| tex_worker_wait | Waiting on a worker already reading the queued texture |
| tex_init_wait | Entering lazy initialization on a cache miss, including waiting for a competing initializer |
| tex_detile | Reading and converting texture layout on this thread |
| upload_arena, arena_wait, upload_alloc | Upload space reservation, waiting for another arena builder, and pooled upload allocation |
| tex_create | Creating the host texture, including native placement but excluding separately timed Rust child scopes |
| vram_reserve, vram_relief | Budget reservation and synchronous memory relief or emergency reclamation |
| texevents::due, descriptor_update | Finding pending views and refreshing or releasing descriptors |
| tex_flush | Remaining prelude flush work after texture submission |

The additional "within texture allocation" section breaks down native work
already included above. Pool search tries existing blocks. Grow lock measures
waiting for the heap growth mutex. Allocate times the allocator call allowed to
grow a heap or use dedicated memory. Place includes resource creation and
attachment to the allocation. Untimed bookkeeping can leave a residual.
Counts cover placement attempts, including retries. Reused means a successful
existing-heap placement. Refused counts budget refusals. Emergency counts
retry attempts and does not imply failure. These categories can overlap.

"texture compaction worker since startup" reports cumulative worker passes,
total microseconds and the longest pass in microseconds on the existing periodic
reporting cadence. Use differences between reports for an interval. Worker
activity overlaps rendering. Compare it with mip_lock and VRAM telemetry
before attributing any stall to compaction.

Since the 1.6.1 test engine, mip_trim excludes the new trim_* details.
These are exclusive CPU times accumulated across calls in one submission.
Deferred work can run from other stages too. Compare the distribution of
these fields alongside mip_lock and texture_send. A smaller mip_trim alone
does not indicate a speedup.

For the live switch test, note the time of each F10 change and leave a gap
between changes. Compare the alias pool replacement and release lines,
card budget and frame times before and after each switch. Check characters
and scenery for missing geometry. Test normal driving separately.

In TEST 2, trim_store is the residual. The six new fields time Store::trim
at all call sites during a profiled submission, including texture releases.
Do not compare trim_store alone between builds. Compare texture_send and
frame times on the same route, then inspect the exclusive fields. Protection
adjustments during evictions belong to trim_limit or trim_drop_for. Timing
the loop avoids a clock read for each texture. The cache keeps a sorted
index by last use and name to avoid sorting all protections per drop.
