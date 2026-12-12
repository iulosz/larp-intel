# Intel Arc: colored speckles on glass and reflective surfaces

Symptoms to compare: colored points or grids on the aquarium, shelf and
window in the Donnie interior. A similar report also covers bottles and windows
on a B580 ([upstream #5807](https://github.com/larpcity/larp/issues/5807)).
Neither report establishes the shader, cache, or driver as the cause.
Do not treat the AMD breakable-glass crash workaround as a visual fix for Arc.

## A/B on the same build

1. Make a short baseline clip of the same aquarium/window angle on the fork.
   Keep the Series S profile, driver, save, resolution, HDR, and upscaler fixed.
   Keep frame generation off for both clips; confirm the initial mode and the
   exact executable commit in the first lines of `logs/play.log`. Back up the
   current `settings.ini` before changing any setting.
2. Change **only** the experimental **Qualidade de reflexos** setting
   (`reflection_quality`) to Low, restarting the title if the setting requires
   it. If it is already Low, compare against Medium instead. Return to the
   same position and capture the same angle for a few seconds. Restore the
   original setting afterwards. Save each run's `play.log` before relaunching.
   If the colored points change, prioritize the reflection path; that result
   does not identify a specific shader or show that its input is valid.
3. If neither level changes the artifact, an independent cache A/B can be
   done **without moving or deleting the cache**. Restore the original
   reflection setting, close the title, add `LARP_PIPELINE_BLOBS=0` to
   `user.env` for one run, and check for `pipeline blobs: off` in the log.
   This bypasses disk pipeline blobs, not the entire shader cache or the
   driver's cache, and launch can take much longer. Remove the line afterwards.
   If only this changes the result, investigate pipeline serialization or
   variant selection before editing shader math.

No Arc safety workaround should be disabled for this investigation. A still
image does not show whether the points persist or vary between frames; use a
short clip if reproducible. These are diagnostic comparisons, not fixes.
