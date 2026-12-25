# Experimental Android client

This crate packages the 3D client for Android. It is an **experiment**: it has
run on one tablet (an Amazon Fire HD 10 with a Mali-G52 GPU), it is not built or
tested by CI, and it is not a supported way to play. It exists to show that the
client can reach a playable frame rate on hardware far below a desktop GPU, and
to exercise the [render profiles](../README.md#render-profiles) that make it so.

It is a separate Cargo workspace because the Android entry point needs
`no_mangle` and a small `unsafe` block for thread pinning, which the client
crate's `unsafe_code = "forbid"` lint rejects.

## What works

- **Standalone play.** The app is the whole game: it hosts the server inside
  its own process (`tor_server::in_process`) and needs no other device. It opens on
  a title screen and then the [standalone menu](../README.md#standalone-menu):
  choose a scenario and a seed (digit pad or **Random**) for a new game, or
  load a save. Loading names each step until the first scene is drawn, and
  saving is shown until it is durable.
- **Leaving a game.** The back key, Escape or the HUD's **Menu** button offers
  **Save and return to menu**, **Save and quit** or **Keep playing**. Quitting
  ends the app's process, so the next launch starts fresh: the window library
  cannot open a second event loop in a process Android kept.
- **Saving without quitting.** Android may stop a backgrounded app without
  warning, and the app does not receive a reliable suspend notice on the Fire
  tablet, so the private server writes play within about two seconds instead
  of its usual half minute. A game force-stopped a few seconds after its last
  move reloads at that move.
- **Touch controls.** On-screen buttons turn the camera, zoom, use stairs, open
  doors and pick up. One finger moves the pointer and holds the left mouse
  button, so the interface buttons and tap-to-move work.
- The offline review modes, such as `--bestiary`, and live play against a
  server on another machine with `--connect`, both through `args.txt`.

Every shipped scenario package except the test fixtures is built into the app.
On each start it installs any package not yet present into its private storage
as `files/scenarios/<package>-<content hash>/`; earlier copies stay, because
saves made with them still read them. Saves go to `files/saves/`, one directory
per game with a `launch.json` naming its scenario and seed.

## What does not

- No multi-touch; the camera turns and zooms only through its buttons.
- The first game of each launch waits until its shaders are compiled, which took
  about seven seconds after the title appeared. They compile on other threads, so
  the title stays live. The wait has since gained the shaders for other planes
  and for fading corpses, and has not been measured on a tablet again.
- Saves stay on the device; there is no import or export.
- Each touch logs one "could not set cursor position" error from the window
  library, which has no pointer to move on Android.

## Measured

These Fire HD 10 measurements used debug builds with the default `low` profile,
seed 7, playing alone and standing still. The frame rate is the mean of the
client's two-second reports. The last column comes from SurfaceFlinger and counts
the frames that stayed on screen for exactly one 60 Hz refresh.

| Scene | Frame rate | Picture scale | One refresh |
| --- | --- | --- | --- |
| `rogue`, start | 60 fps | 50% | 100% |
| `peaceful-menagerie`, 27 creatures | 53 to 60 fps in the first minute, then 57 to 60 for two more | 40% to 45% | 93% at the end |

Both ran at 30 fps or less before. The menagerie sits at the edge of what fits,
so it misses some refreshes, but it no longer falls back to 30 fps. These runs
used merged passes and joined figures. They predate the 17 ms limit below, which
settles on the smaller picture sooner, and the edge paint around rounded
timber; neither has been measured on the tablet.

Drawing each stage of a menagerie frame several more times put a price on it at
40% scale: about 7.5 ms for solid surfaces, 2.1 ms to finish the picture, 0.5 ms
for the interface and 0.3 ms for transparent surfaces. The frame took about
16 ms, so some of its time belongs to no single stage. Letting one frame's
vertex work overlap the last frame's pixels, by dropping `wgpu`'s wait between
submissions, gained nothing measurable. Neither did a fifth fewer creature triangles.

Older measurements used a server on another machine:

| Scene | Frame rate |
| --- | --- |
| Ordinary play, up to four creatures in view | about 33 fps, 96% of frames within 34 ms |
| Eight large creatures close to the camera | about 23 fps at 40% scale |
| The 34-creature bestiary | 17 to 22 fps |

Without the `low` profile the same tablet draws the bestiary at about one frame
a second.

## Adaptive resolution checks

The low profile starts at half the screen width and height and holds each frame
for one refresh. Every two seconds the client checks mean frame time. A trial
that misses shrinks the picture, straight to the smallest above 22 ms. Once a
pace has lasted ten seconds, it takes two slow checks in a row. The limit is
17 ms, about one missed refresh in fifty, or 18.4 ms at the smallest picture, where a few misses still look better
than half the frames. If that fails too, frames are held for two refreshes at the
selected scale. The client tries one refresh again after a minute, or after four
seconds if the scene has become a fifth lighter.

With two refreshes, or with `refreshes=off`, a mean above 35 ms removes five
percentage points of the requested scale, or ten at 40 ms and above.
It ignores one loading window above 100 ms, but a second in a row counts as
slow, because a scene that is always that slow needs the help most. It lets the surface settle for
350 ms after a resize before sampling again. The default can render at
50%, 47.5%, 45%, 42.5% or 40% of native width. Touch targets retain
their logical size.

After 15 steady seconds the client checks the mean across the whole
recovery period. At 33 ms or faster it tries the next larger ten-percent
boundary. Between 33 and 35 ms it holds the current resolution and
starts a fresh observation period. An unsuccessful trial increases the
wait before the next attempt, up to two minutes.

To check on a device, use `TOR_RENDER_PROFILE=low TOR_RENDER_REPORT=5`
in a live session. Watch the `Render scale now` messages for at least a
minute. With `refreshes=off`, a 36 ms window at 45% should lead to 42.5%. If a subsequent
45% trial fails, the first correction should return to 42.5%. Check
the HUD after the transition and verify that tapping the map control
still opens the map. Use `low,adaptive=off,scale=0.45` to isolate
shader cost from resolution changes.

The baked diffuse shader shares a 1 MiB repeating bedrock texture.
Red stores the distance gap between the two nearest sites. The other
channels carry grit, gravel and moss variation at 16, 10.5 and 7.5
cells per metre. Two larger projections of these channels shade broad
rock and earth patches. Moisture, vein exposure and warp still vary in
3D. Full lighting retains the direct search and volume noise. Compare
quartz and moss at a fixed camera with both bedrock process tests.

On the Fire HD 10, four 32-second debug display samples used the same
27-character Peaceful Menagerie save, distance 9 and fixed 40% scale.
The two original runs bracketing the change measured 26.91 and 26.72 FPS.
The two packed runs measured 27.58 and 27.50 FPS. Intervals lasting at
least three refreshes fell from 428 of 1,715 to 338 of 1,763. The 95th
percentile remained near 50 ms. The extra channels cost 768 KiB.

### Styled rock

The `rogue` scenario draws themed rooms and `rogue-exploration` plain rock.
These debug builds stood still at the seed 7 start with 50% scale and
`adaptive=off`. Each figure is one run's steady two-second reports.

| Rock shader | Scenario | FPS |
| --- | --- | --- |
| Blends two surfaces in every pixel | `rogue` | 5.9 to 6.1 |
| One surface per pixel | `rogue` | 26.5 to 26.6 |
| A pipeline for each surface | `rogue` | 30.3 to 30.6 |
| Plain rock, unchanged | `rogue-exploration` | 37.9 to 38.1 |

Title-screen compilation took 9 seconds with the shared pipelines and 20
with one for each surface, so the shared one-surface shader is the default.

## Workarounds to revisit

- **Surface size.** A smaller picture is drawn by shrinking the window's
  surface, which the system compositor stretches for free. The window library
  restores the screen's size every frame, so the profile sets the smaller size
  again after it, every frame. A clean version needs the window library to accept
  a requested size on Android.
- **Thread pinning.** The game and render threads are kept on the fastest
  cores through `sched_setaffinity`. Without it, about one frame in six misses
  its deadline instead of one in twenty-five.
- **Speed hint.** Both threads also ask the scheduler for full speed through
  `sched_setattr`. They sleep through part of each frame, so the processor looks
  idle. Once background model building ended, about 18 seconds into the
  menagerie, Android dropped the small cores from 2.0 to 0.5 GHz and frames
  went from 16.7 to 20 ms at any picture scale. Keeping a small core busy from
  outside undid that, and so does the hint. Half strength does not. The effect on
  battery life has not been measured. Android 12 has a supported interface for
  this, which could replace the hint.
- **Startup splash.** The desktop client shows its splash from a second
  process, which Android cannot start; the splash is skipped there.

## Build

Install the Android SDK and NDK, the Rust target and `cargo-apk`:

```sh
rustup target add aarch64-linux-android
cargo install cargo-apk
```

Set `ANDROID_HOME` and `ANDROID_NDK_ROOT`. This crate has a separate
`Cargo.lock`. After server or client dependency changes, check the Android
graph from this directory with the NDK C and C++ compilers configured for
ARM64 API 26. The check catches missing lockfile entries before packaging.

```sh
cargo check --locked --target aarch64-linux-android
```

Then build the APK from the same directory with Git and Python 3.12 or newer.
Use the helper for Fire tablets. Plain `cargo apk build` skips the workaround.

```sh
python test_build_apk.py
python build_apk.py
```

On the Fire HD 10 with a Mali-G52 MC2, the Vulkan driver returned
`ERROR_FRAGMENTED_POOL` after repeated descriptor allocation and release.
The stock wgpu-hal 30.0.2 allocator panicked during the 25-character crowd.
The helper checks the crate archive against Cargo.lock, extracts it into a
local build directory and applies `mali-descriptors.patch`. The patched
allocator skips a fragmented pool, tries at most one new pool per allocation
and resets a pool once all its sets have been released. Only the staged
Android build sees the Cargo path override. Recheck the driver behavior
and remove the workaround when upgrading to an allocator that handles it.

`cargo-apk` signs only debug builds automatically, so this crate optimizes its
dev profile. Install the resulting package with `adb install -r`.
Use `python build_apk.py --test-app` for a separate application named
`org.example.torprobe.perftest` with independent saves. Substitute its ID in
both commands below. Both builds write the same APK filename.

## Run

Tap the app's icon to play. Android has no command line or environment for an
app, so for anything else the client reads both from `args.txt` in its private
files directory: whitespace-separated arguments, where a word of the form
`TOR_NAME=value` sets an environment variable instead. Arguments in the file
replace standalone play; a file holding only `TOR_` settings keeps it. Write it
through `adb`, and delete it to return to the menu:

```sh
adb shell "run-as org.example.torprobe sh -c 'echo \"--bestiary\" > files/args.txt'"
adb shell am start -n org.example.torprobe/android.app.NativeActivity
```

For live play, start `tor-server` on a development machine, forward its port to
the device with `adb reverse tcp:PORT tcp:PORT`, and write
`--connect 127.0.0.1:PORT TOR_SERVER_TOKEN=...` instead. Use a throwaway token:
the file is readable by anyone with debugging access to the device.

A startup error is written to `error.txt` beside `args.txt`, since Android
discards the client's standard error. `TOR_RENDER_REPORT=5` logs frame timing
every five seconds, readable with `adb logcat`.

### Measuring uneven frame delivery

While the client is running, sample the active NativeActivity layer from the
repository root. Add `--separate` for the test package. Use a new directory
for each capture, or omit `--save` to print only the summary.

```powershell
python crates/client-3d/android/presentations.py --seconds 15 --save .local/display
python crates/client-3d/android/presentations.py --replay (Get-ChildItem .local/display/*.txt | Sort-Object Name | Select-Object -ExpandProperty FullName)
```

The first snapshot supplies a starting timestamp. The helper polls Android's
SurfaceFlinger history, ignores pending frames and requires consecutive
snapshots to overlap. It reports intervals between completed presentations.
A stall still in progress at the end of the capture has no closing timestamp.
On a 60 Hz panel, `refresh_counts` bins of 2 and 3 correspond to roughly
33 and 50 ms. A long interval alone cannot identify a skipped animation
pose. Compare the same camera, actor count and render scale and check the
client's own timing alongside the display sample.

In a Fire HD 10 debug check with eight translucent ghosts and a player
at distance 8.5, a 46-second SurfaceFlinger sample recorded 123 of 1,404
intervals spanning three or more refreshes. Four of seven intervals lasting
at least four refreshes were within 350 ms of a resize. With the recovery
and settling rules above, two samples from the same save held 42.5% scale
and recorded 47 of 1,364 and 53 of 1,361 intervals spanning three or more
refreshes. Their 95th percentiles were 34.8 and 34.9 ms, down from 49.9 ms.
The tradeoff was slightly lower throughput at 29.65 and 29.58 FPS compared
with 30.53 FPS. A separate 27-character Peaceful Menagerie check still
measured 26.79 FPS at 40% scale, without resizes during the sample.

In a later debug comparison of compact rigid limbs, four 32-second
display samples used the same 27-character save, distance 9 and fixed
40% scale. The original builds bracketing the trial measured 28.01 and
27.83 FPS. The revised runs measured 28.71 and 28.41 FPS. Intervals of
three or more refreshes fell from 298 of 1,787 to 228 of 1,828, with
p95 still near 50 ms. Visible NPC body geometry fell from 548,269–549,096
triangles to 466,622. Reduced assets used another 751 KiB. Compare
`visible_geometry` across versions because `mesh_detail` now includes
more eligible parts.

In an earlier Fire HD 10 debug check of Peaceful Menagerie at distance 9 with 27
posed rigs and 40% render scale, the client reported 24.97 FPS over 15
seconds. A 10-second display sample during that run measured 24.91 FPS,
with 105 of 251 intervals lasting about three refreshes. Forcing
`low,rigid_batches=on` in a separate comparison reduced mesh entities
from 736 to 454 but reduced throughput from 24.87 to 23.10 FPS. Keep
the default grouping policy for this tablet.
