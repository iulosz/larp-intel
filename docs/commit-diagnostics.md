# Process commit diagnostics (Windows)

Set `LARP_COMMIT_DIAG=1` in `user.env` beside `options.ini` to add
`commit diag:` lines to `logs/play.log`. Remove or comment out the line to
return to normal logging. The diagnostic does not change resource allocation
policy, the frame rate, streaming budgets, or the GPU's safety workarounds.

- **Host accounting:** samples process private bytes and existing placed-buffer
  and heap counters, plus retained and idle command lists, alongside the
  once-a-minute report. List counts do not measure driver command memory.
- **D3D12 accounted pools:** cumulative additions and removals (count and bytes),
  by pool and PC/card location. Includes committed resources, fully accounted
  heaps and pooled pieces on existing accounting paths. A piece returned to a
  pool is not a heap released to Windows. These counters do not include all
  allocations made internally by the driver and are not process commit.
- **Title regions:** checks the largest tracked title reservations with
  VirtualQuery. Logs base address, span, private committed bytes and the
  change since the preceding sample (if the same base and span were readable).
  Reports up to eight changed/largest regions, with a separate coverage line.
  Skips incomplete scans and does not add nested regions or mapped allocations
  to these private ranges. Use this alongside a trace, not as the process total.
  Sampling is bounded but can briefly add CPU work around the minute mark.

For comparison, use a warm cache and the same save, camera, driver and graphics
settings. Leave the title running for five minutes and then close it normally
to preserve the complete log. The manual Windows build is sufficient.

## Comparing the Arc command-recording optimization

This change shares pipeline labels across lists and takes the keep-alive lock
once for each pipeline/root pair, rather than twice. It also extends the
existing per-container capacity policy to more CPU-side list metadata: ordinary
allocations are reused, while backing storage estimated above 256 KiB is
discarded when clearing the list. It does not drop command allocators,
alter list cuts/barriers, or change shader keys, cache files, or graphics settings.

Compare the previous and new executables on the same save and route using
identical settings and logging flags. After loading, compare frame times
(including p95), the "preparing" time in the frame log, private commit at the
same elapsed times, and whether the run reports device removal. A high GPU-use
percentage alone is not a performance regression. Keep the previous executable
for rollback. The change cannot be expected to remove driver or title memory.

## CPU, GPU, and RAM investigation on Windows

- **System pressure:** reports available physical RAM and interval-average CPU
  for LARP and for the whole system separately. CPU percentages are relative
  to all logical processors in a single processor group; they are unavailable
  for the first sample and intentionally omitted on multi-group systems.
- **Placed heaps:** `commit diag: placed heap fill` separates card, upload,
  readback and shared pools. Free bytes inside partly used heaps are not
  releasable like fully empty heaps. These are allocated buffer-heap bytes,
  not a measurement of all driver commit, physical RAM or VRAM residency.
  Pool locks are now independent; allocation, reuse and release rules did not
  change. Samples are taken separately by pool, not atomically.
- **CPU call stacks:** the manual Windows workflow also saves the matching
  `larp.pdb` separately from the executable. Add the folder containing that
  exact PDB to WPA's symbol path. It identifies available LARP code locations,
  not the game's or Intel's private symbols.
- **One short trace:** after loading the map, capture 45–60 seconds with WPA's
  companion Windows Performance Recorder: CPU Usage, GPU Activity and Disk
  I/O. Use the same save/route, resolution and frame generation state, and keep
  `LARP_CARD_TIMES` off. Compare CPU stacks for `larp.exe` to the rest of the
  system; correlate slow intervals with GPU queue activity and disk latency.
  Keep the ordinary `play.log` for commit, GPU budget, and uninstrumented
  frame-time comparisons. The log's `preparing` field is not system CPU use.

Use [Microsoft's WPR resource profiles](https://learn.microsoft.com/windows-hardware/test/wpt/built-in-recording-profiles).
Do not treat high occupancy alone as a fault: compare real frame intervals,
RAM pressure, and device-removal errors at the same visual settings.

## Preview: cap speculative graphics pipeline retention

For an A/B comparison on the same executable, use
`LARP_KEEP_DRAWN_PIPELINES=1` for the baseline and
`LARP_KEEP_DRAWN_PIPELINES=cap:1024` for the candidate. Restart between
runs. Keep the existing cache, save, settings and route; do not record a WPR
trace for this comparison. Compare `process commit`, physical RAM available,
and the p95/p99 frame intervals after world entry and through five minutes of
the same route. Keep the two play logs. The startup report's `drawn_cap_slots`
shows the speculative slots retained when the cap is in use.

This bounds draw-history admissions, not total live graphics or compute
pipelines, and it is not a byte limit. Pipelines requested during gameplay can
still become live; reducing warm retention may trade lower startup commit for
first-use stalls, and may not reduce steady-state commit after a long session.
The normal behavior is unchanged when the cap is unset.

## Comparing cheaper command recording

Direct mesh dispatch uses the command list interface the layer already
requires, without querying the interface again for each dispatch. DRED still
emits the same marker command before each recorded operation and keeps its
text and copy fault range. Release builds share pipeline labels between those
records; the temporary UTF-16 encoding buffer is reused on each recording
thread. The GPU commands, mesh-rest transitions and allocator lifetime rules
are unchanged.

Keep the same DRED setting, pipeline cap, route and graphics settings when
comparing builds. Use the ordinary log to compare the preparation time,
per-window frame-time p95/p99 and maximum, and process commit. A CPU recording
change does not by itself reduce the GPU's render workload.

## GPU: single-record indirect validation on Intel

Native Intel hosts try a one-thread shader for the layer's clamp when an
indirect operation requests exactly one record. The generic 64-thread shader
is still used for multi-record requests and is the fallback if the specialized
pipeline cannot be created. The single-record shader preserves the count
buffer behavior, argument limits, the saturating work budget and diagnostic
counters. Synchronization between the clamp and the following indirect
execution is unchanged; the three barriers removed are internal to the
one-record workgroup.

The first recorded use is identified by `indirect clamp: using one-thread GPU
path for single records` in the normal log. Compare identical scenes and
settings using the normal frame line's GPU time and present intervals, not
only GPU utilization. This changes the layer's validation shader, not the
title's lighting, texture or geometry settings. No GPU timing flag is needed.

## Shader-loading comparison and sparse GPU pass sampling

Replacement shaders and their declarations are read once. The startup code
now hashes the same file bytes it parses, keeps the same manifest identity
format, and skips copying the original DXIL when it will be replaced. Also,
the three checks for native shader writes share a decode, even on a host shader
cache hit. This changes CPU work and transient allocations, not the shader
bytecode installed on disk or the Intel shader selection. Comparing builds
requires matching cache conditions: the first run of a different executable
can rebuild the warm manifest despite having the translated shaders cached.

To sample after loading, set `LARP_GPU_PASS_SAMPLE=1` in `user.env`. Leave
`LARP_CARD_TIMES` off. On native Windows, sampling arms after ten consecutive
meter windows with at least 1,000 draws per frame and no queued host pipelines,
and disarms on a loading or other nonqualifying window. It samples up to three
title command lists per qualifying window, with at most seven spans per list
and eight reusable query/readback tickets. Samples are read only after the
normal graphics or compute fence completes, with no added blocking wait.

`GPU pass sample` lines report named intervals on each queue, not the GPU time
of an entire frame. Intervals may contain unlabelled work, may overlap across
queues, and cannot be extrapolated to full-frame costs. Only the recognized
title builds with a matching phase hook can produce phase samples. The copy
queue and the synchronous submission path are not included.

`GPU pipeline sample` uses the same switch and list budget. It adds at most one
ordinary draw or dispatch from post-processing (phase 15) and one from lighting
(phase 1) per sampled list. It rotates among the first four eligible commands
rather than always taking the first; direct and indirect mesh dispatches are
left untouched. Only the selected commands get a pair of GPU timestamps. The
log groups commands by phase, queue, command type and stage hashes (and marks
the quad variant), not by every possible graphics-state variant. Indirect or
split commands may cover several real dispatches. Compare repeated samples:
the durations are command intervals on a queue, not isolated shader execution
time, per-frame totals, or percentages of GPU load.

To test the Arc indirect optimization separately, use the same manual build and
warmed cache, and change only `LARP_ARC_BATCH_INDIRECT` between runs (see
[the Arc A/B guide](arc-batched-indirect.md)). Leave sampling enabled or disabled
consistently in both runs. No ETL or full GPU timing is required.

## Arc: lossless in-memory shader packing

`LARP_ARC_COMPACT_DXIL=1` is an opt-in experiment on Intel's native Windows
D3D12 driver. It packs translated host shader bytecode of at least 16 KiB only
if the payload shrinks by at least 20%. The original byte vector is released.
A pipeline builder expands the exact same bytes once per stage, holds them
through cache-key calculation and pipeline creation, then drops the temporary
bytes. Binding metadata, shader selection, disk caches and their identities,
and pipeline residency are unchanged. Existing pipelines do not unpack code
on each frame. Loading or creating new pipelines can take longer; evaluate
that trade-off before enabling by default.

With `LARP_COMMIT_DIAG=1`, look for `commit diag: shader storage` in both
runs. `saved_dxil_bytes` is the reduction in bytecode payload retained by
LARP, not a measurement of total process commit. Compare the regular
`process commit` line after the same route and time in-world. Use the same
build and warm caches; restart between `LARP_ARC_COMPACT_DXIL=0` and `1`.
Keep `LARP_ARC_BATCH_INDIRECT` and graphics settings unchanged for this A/B.
Do not promote the experiment if it fails to lower commit or if it worsens
loading or gameplay stalls enough to outweigh the saving.
