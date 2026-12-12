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
