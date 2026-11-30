# ASCII transient effect playback

The ASCII window draws newly validated ordered effect outcomes as temporary map
glyphs. Rays grow directional trails. A projectile moves one glyph, using a
disclosed object appearance when available and `*` otherwise. Cue colors use
only the disclosed category.

This is an independent implementation inspired by NetHack 3.6.7's `tmp_at`
`DISP_BEAM`/`DISP_FLASH` distinction in
[display.c](https://github.com/NetHack/NetHack/blob/NetHack-3.6.7_Released/src/display.c):
a beam retains its trail, a missile replaces its previous glyph, and cleanup
restores the ordinary map. No NetHack source was copied.

The shared action timeline supplies each flight's frame, disclosed segments,
anchor keys and appearance. Projectile playback retains the map drawn from the
observation at that frame, before any resulting picture replaces it. When the
flight ends, redraw from the next beat's view or the latest observation. This
keeps an existing ground item visible during flight and does not infer the
landing cell from the last visible point. A ray has no pinned map.

Playback uses elapsed presentation time (normally 60 ms per disclosed
projectile step, capped at 1.8 seconds per animation), never simulation time.
Commands always use live state. Escape can skip a flight without spending a
turn. The queue holds at most four projectile beats; overflow skips the
earlier views. The underlying animation lists are bounded at 64 effects.
Completion, control loss, observer-frame changes and snapshot replacement
release retained views as appropriate. Retained observation events don't
replay. ASCII composes a named physical shot and its disclosed result
into one sentence at that beat's completion, including on fast-forward.
An unidentified source keeps the standalone flight narration; no actor,
target or outcome is guessed from the path.

Only disclosed positions with unambiguous opaque anchor keys can draw a
glyph. Resolve against the displayed view, never remembered cells. A missing
anchor breaks the path. A ray clears its trail at a segment boundary; a
projectile draws a blank step between segments, never interpolates them.

Scope: instantaneous ray, projectile, and target presentations. Area delivery and
status indicators remain narration-only. Persistent `public_effects` cloud/burst/
cone lifecycle overlays are not implemented here; an area is not misleadingly
animated as a traveling projectile. This is not a new Rogue mechanic.

Tests in `turns_and_map` cover native Canvas overlay/restoration, ordered outcome
consumption, picture non-replay, input responsiveness, snapshot reset, directions,
bounces, gaps, visibility/key remapping, frame-rate independence, queue limits,
maximum protocol path duration, and the explicit area limitation. The overlay
pixel witness was first run without the renderer block and failed as intended.
