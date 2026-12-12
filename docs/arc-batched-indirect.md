# Arc: counted indirect compute dispatches

Experimental, opt-in with `LARP_ARC_BATCH_INDIRECT=1`, on native Windows
Intel D3D12 only. Without it (or with `0`), nothing changes. Keep the existing
Arc mesh, synchronization and memory safety workarounds. No shader
replacement, driver blob keys, frame limit, or graphics quality change.

The large indirect compute passes (such as final gather) are already clamped
and split into four commands because a PC dispatch cannot exceed 65,535
groups in a dimension. The baseline records four `ExecuteIndirect` calls and
sets a group-base root constant before each, including empty parts. The
experiment emits the same nonempty dispatch dimensions and group bases into
a counted command buffer, executes the batch once, and leaves root state
with the same zero base. The same scratch barrier orders both records and
count. The old clamp and submission path are the fallback when the new
signature or shader is unavailable. A batch writes at most 68 bytes and reserves an aligned 80-byte scratch
slot instead of 48 bytes.

## Manual A/B

1. Use the same build and warmed cache for both runs, on the same save,
   route, resolution and settings. Keep `LARP_CARD_TIMES` off. Leave other
   diagnostics unchanged between runs.
2. First run with `LARP_ARC_BATCH_INDIRECT=0`, second with `1`, restarting
   the game between the two. Compare gameplay, not the menu.
3. Look for recurring `Arc batched indirect dispatch` lines in `play.log`.
   `calls_avoided` counts command-list API calls, not GPU shader groups or
   time. Compare time per frame, long stalls, GPU time and commit in the
   same section; review image stability and any device errors.

Promote this path to a default only with a repeatable benefit and no visual
or device regression on Arc; otherwise remove or revise the experiment.
