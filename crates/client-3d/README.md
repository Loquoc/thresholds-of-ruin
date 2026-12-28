# tor-client-3d (prototype)

A Bevy 0.20.1 client that draws the character's disclosed knowledge of the dungeon
with procedural scenery, creatures, and items. Its gameplay scope remains the
prototype's exploration, combat, and basic item interactions. It has its own
workspace, lockfile, tests, and verification gate.

Offline [scripted model review](review-scripts/README.md#windowless-capture) also
supports `--offscreen` PNG capture without a window or display server, using a
hardware or software graphics adapter. Normal windowed play is unchanged.

In live play the camera lowers walls that stand between it and the character's
visible floor, creatures, or items. Doorways and stairs keep their usual models.
A narrow edge of a disclosed ceiling can show attached formations where it
meets a wall. Rotate the camera with F2 or F3 to inspect the room from another side.

Windows defaults to Direct3D 12 for live play and both offline showcases.
All three modes use single-sample rendering and Bevy's built-in FXAA.
Live play compiles shader pipelines on background threads. The first view waits
for every pipeline the warm-up asked for, or for a minute at most. A variant the
warm-up missed appears a moment late and never holds up a frame. Previews and
captures compile before drawing, so each picture is complete.
The display paces the game window whether or not it has focus; only a minimized
window runs from a timer. Presentation queues frames in bursts, so the game
clock moves by the recent average frame time and works off the difference
slowly. Movement stays even while `Time<Real>` keeps the measured intervals.
On CPU Direct3D 12 adapters, rendering waits for each submitted frame to finish
before queuing another, bounding the software GPU's outstanding resources while
retaining the same models, materials, shadows, and resolution.
The default Windows DX12 path keeps GPU mesh preprocessing and uses direct
draws. This avoids costly indirect draw preparation for the shadow views.
Set `WGPU_BACKEND=dx12` to compare Bevy's default feature selection on the
same backend. Other platforms retain Bevy's renderer defaults. The standard `WGPU_BACKEND`
environment variable can select another backend explicitly. Capture diagnostics
identify the actual adapter, backend and driver; verification receipts also
record renderer and compiler configuration without session credentials.

On Windows the client compiles shaders with DXC whenever it can find a
`dxcompiler.dll` and `dxil.dll` pair: first beside the actual client executable,
then in the newest installed Windows SDK's `bin/<version>/x64` directory (the
SDK that Rust's MSVC toolchain already requires). FXC compiles the shadowed
lighting shader into much slower GPU code: on an RTX 2060, a 25-creature crowd's
opaque pass took about 10 ms with FXC and 2 ms with DXC. DXC also avoids the
position-dependent black speckles observed on skinned models with FXC and depth
prepasses on the Windows review host; the native pixel regression covers the first
Ranger. The client selects the pair by absolute path, independently of the
launcher's working directory. Only without any pair does it fall back to the
built-in FXC compiler. Explicit
`WGPU_DX12_COMPILER` choices remain authoritative; `WGPU_DX12_COMPILER=fxc`
selects FXC even when the pair is present. Startup logs report the requested
compiler and selected paths. `RUST_LOG=info,wgpu_hal::dx12::instance=debug`
also reports which compiler the native renderer loaded.

See the [adult wardrobe audit](wardrobe-audit.md) for gameplay-distance comparisons of fitted clothing, native costumes and equipped layers.

## Run

Build the release server once from the repository root, then run the client:

```
cargo build --release -p tor-server
cargo run --release --manifest-path crates/client-3d/Cargo.toml -- --seed 42
```

Use an optimized client for art review and launch-time comparisons; procedural
sculpting is substantially more expensive in an unoptimized development build.
For scripted compositions, deterministic captures and one-window looping playback,
see [scripted model review](review-scripts/README.md).

See the [animation audit](animation-audit.md) for measured joint changes,
transition issues, rendered examples and the next validation steps.

Offline review modes run without a server. Create the destination directory
before using `--capture DIR`; the screenshot writer expects it to exist.

Live startup presents a software-rendered splash before starting the private
world or initializing the game's graphics device. It embeds the maintainer's
[startup artwork](assets/startup-loading.png), so it also works when launched
outside the checkout. Its progress bar counts completed startup milestones:
connection setup, graphics initialization, the first dungeon view, and entry
into play. Status text and a camera-control tip accompany the bar; it does not
invent an estimated time or count unfinished creature models as a startup block.
The live client leaves the first dungeon view queued for one render frame.
This lets the renderer upload the cavern light maps before it selects terrain
shaders. With `TOR_3D_PROFILE_BUILD=1`, the `3d_first_render` marker precedes
the first `3d_scene_build` timing.
Before that view, still behind the splash or the title screen, the client
draws real cave rock, a few model parts and a speck of every model surface in
every vertex layout, under a shadowed light, so that their shaders compile
there. A layout or surface added to the game needs a speck too:
`3d_new_pipeline` lines during play show what is missing. Later views publish changed terrain a few chunks per
frame, nearest first. An unchanged chart rebuilds nothing.
The game window opens after its first scene frames are prepared. You can then
move while remaining creatures use their egg stand-ins. Escape or closing the
splash cancels startup and cleans up its owned processes. Small and high-DPI
displays retain the artwork's aspect ratio within the monitor bounds.

With live `--capture DIR`, `DIR/startup/` contains the software splash's actual
presented milestone images. `startup_splash` JSON diagnostics identify those
software presentations separately from the game's GPU screenshot evidence.
Offline reviews and model-workload benchmarks retain their existing startup.

To capture a running server without a display server, use a local
observer connection with the normal `TOR_SERVER_TOKEN`:

```sh
tor-client-3d --connect 127.0.0.1:PORT --actor 1 --observe \
  --capture-headless --capture ./frames --capture-every 2 --quit-after 60
```

This uses the live gameplay renderer and writes local PNGs. It does not test
desktop windowing or native input. The client requires a render adapter (a
software adapter is sufficient) and exits after 30 seconds by default.

### Standalone menu

`--menu` plays without a separate server process, as the Android app does:

```
cargo run --release --manifest-path crates/client-3d/Cargo.toml -- --menu
```

The game window opens on a title screen, then a menu. **New game** lists the
scenario packages in `--scenario-root DIR` (default `scenarios/`, test fixtures
excluded) and takes a seed from the on-screen digit pad, the keyboard or
**Random**. **Load game** lists the saves in `--save-root DIR`, newest first,
with their scenario, seed and when they were last played. Starting either hosts
the game inside the client through `tor_server::in_process`, over the same loopback
WebSocket a separate server would use, and shows each loading step by name
until the first scene has been drawn. Escape (or the Android back key) with
nothing open, or the **Leave** entry in the HUD's folded menu, offers **Save and return to menu**,
**Save and quit** or **Keep playing**; saving is shown until the connection's
durable save and the server's flush have both finished. Returning to the menu
removes everything the game created, so the next game starts as the first did.

Each save sits in its own directory with a `launch.json` naming its scenario
directory, scenario id and seed. A save made elsewhere without that record is
listed but cannot be loaded from the menu. `--touch-controls` adds on-screen
buttons for turning, zooming, stairs, doors and picking up, in a row above the
Menu button that stays unfolded; Android always has them. `--menu` cannot be combined with `--connect`, `--save`, `--seed` or the
offline modes.

For a lit room containing all 21 dungeon studies, use
`--scenario crates/client-3d/scenarios/dungeon-hall --seed 7` from the repository
root. The five passive fliers begin one cell up. Wait a few turns to see the
Dark Angel, Fairy, Fly, Firefly and Magic Eye explore. They use ordinary
flight routes and can hover over a gap. A landed flier can still walk across
supported terrain. The Dragon Whelp runs with wing assistance.

The server reports airborne posture separately from horizontal motion. This
keeps the wings active when a creature stops over a gap. The client adds
wing motion and body pitch to the observed elevation. To inspect the five
takeoff, crossing, hover and landing sequences together, use
`--scene-script crates/client-3d/review-scripts/dungeon-flight.json --offscreen --capture DIR`
with a new output directory.

To compare idle poses, walking and strikes, use
`--scene-script crates/client-3d/review-scripts/dungeon-hall.json --offscreen --capture DIR`
with a new output directory. The five cameras group the figures by scale,
wings, heavy builds, small creatures and large beasts. Each camera records
the same three ticks. Tick 10 shows the idle, tick 31 shows the gait, and
tick 42 catches the strike near contact. The manifest includes the joint
transforms for the wing tips, moving jaws, horn weights, tail and paired
legs. Compare each part in its parent's frame to isolate its own movement.

For front, profile and back comparisons of the 37 native forms, run
`python crates/client-3d/scripts/dungeon_studies.py CLIENT_EXE DIR` with the
built 3D executable and a new directory. Both bodies share the same camera
and lighting. The script reads gender choices from the hall catalog and
leaves weapons, equipped garments and faction colors unset. The Bile Demon,
Magic Eye, Magic Colossus, Skeleton and Tentacle each have one shared form.

The hall separates three decisions.

- The scenario owns species, gender options, occupancy and equipment slots.
  A giant occupies three stacked cells and looks out from the top one.
  Fairies and goblins have the leprechaun's visual scale and a one-cell body.
  The Bile Demon has gender `neither` and travels on its knuckles and belly.
  Its clothing fits that shape and its anatomy excludes footwear.
- The public asset identifies a visible form. The humanoid family means
  the form accepts fitted clothing and faction dyes. A drider can wear them
  while walking on eight legs. The server sends the approved appearance and
  visible gear independently. A name, faction or carried item never selects
  the underlying form.
- The renderer chooses body proportions, joint layout, gait and surfaces.
  Wardrobe and independently equipped pieces share the same fitting system.
  The scythe and crossbow have their own grips. The skeleton's sword and
  shield, the imp's pick and the goblin's mace are inventory items. Natural
  shells, scales and wing membranes retain their own colors.

With no `--connect`, the client starts a private `tor-server` (default scenario
`scenarios/rogue-exploration`) with a fresh save under `.local/client-3d/saves/`
and stops it on exit. Other options:

- `--scenario DIR`, `--save FILE`, `--save-root DIR`, `--seed N`, `--server-bin EXE`
- `--connect 127.0.0.1:PORT [--actor 1] [--observe]` joins a running server
  (token from `TOR_SERVER_TOKEN`)
- `--bestiary` shows every creature, one row at a time (people, beasts, the
  Rogue folk and beasts, and three Dungeon Hall groups), walking and performing moves
  on a schedule, then a close-up of each at rest and in its signature move
  (with `--capture DIR`, named screenshots of each moment); `--portraits`
  skips straight to the close-ups; `--idles` shows everyone standing at rest;
  `--antics` shows them amusing themselves as if the player had left;
  `--photos` (with `--capture DIR`) takes one picture of each creature alone,
  turned three-quarters to the camera
- `--bored` starts a game as though the player had been away nearly a minute
- `--appearance woman|man[:N]` chooses the offline bestiary's Warrior preview; `N`
  picks among that sex's hair, skin and build
- `--azimuth DEGREES` orbits offline bestiary/gallery cameras relative to their
  usual view: `90` and `270` show the flanks, `180` the rear. It applies to
  portraits, photos, lineups and the prop tour; live gameplay retains Q/E.
  The stage wall cuts away when needed for the selected review angle.
- `--capture-warmup SECS` delays the offline bestiary timeline, including lineups,
  by 0–60 seconds while the renderer warms up; `12` helps when early captures
  are blank
- `--capture-every SECS` also works in the offline bestiary for time-stamped
  motion frames; `--quit-after SECS` bounds its timeline after warm-up
- `--travel-study` runs the four 40-second offline groups through slow curves, a
  3.2-cell/s shuttle, sharp turns, abrupt stops/restarts, and action, hurt, dodge
  and death interruptions. Everyone shares an offset within 0.9 cells of home.
  Try `--travel-study --capture DIR --capture-warmup 12 --capture-every 0.1`,
  then repeat with `--azimuth 90` to inspect feet and profiles. The study clock
  slows during render stalls to preserve the animation's time step; capture
  timestamps and `--quit-after` use that clock. It exits after 160 study seconds
  and pending captures finish. This mode cannot combine with gallery, lineups,
  idles/antics or portraits/photos.
- `--lineups` (with `--capture DIR`) shows five individuals of each creature
  side by side, women and men alternating among people, with close-ups of
  the first two individuals. `--family NAME[,NAME...]` limits the line-ups to
  the named creatures in bestiary order. Names are case-insensitive, so
  `--lineups --family "Dragon,Venus Flytrap"` uses the labels `dragon` and
  `venus flytrap` in capture filenames. An empty or unknown name stops the
  command before the window opens.
  `--women` lines up only women among people, standing closer and framed as
  a figure study; `--jump` has each individual jump on the spot in turn;
  `--lively` keeps their idle stances and fidgets; `--antic N` has them all
  play one antic from the start (2 is the women's flirt, 3 is the Macarena
  for humanoid bipeds), held long enough to
  see it through; `--turn DEGREES` turns everyone from their usual facing
  (90 for profiles); `--capture-every SECS` adds timed motion frames to the
  line-up captures. `--outfit NAME` dresses humanoids from the wardrobe:
  `commoner`, `ranger`, `knight`, `courtier`, `leotard`, `sarong`, `tavern`,
  `queen`, `pharaoh`, `goddess`, `juliet`, `jungle`, `genie`, `princess`, `royal-princess`, `royal-bride`, `royal-groom`, `sylvan-duelist`,
  `pirate`, `maiden` and `witch`. Character-study recipes add `elven-ranger`,
  `rogue`, `paladin`, `barbarian`, `valkyrie`, `cleric`, `druid`, `bard`,
  `vampire-noble`, `necromancer` and `desert`. `adventurer` is the Rogue armor
  style guide's unarmored base: a green short-sleeved shirt with split tails,
  brown trousers and cuffed tall boots. Every body armor preview is drawn over it
  in `review-scripts/rogue-armor.json`. These paired adult costumes
  select wearer-fitted necklines, independent skirt layers, embroidery and
  shared fur, leaf or feather trim. Female cuts emphasize fitted waists,
  exposed intermammary sulcus and split skirts; male openings are authored separately.
  For a focused review, use `--lineups --family Warrior --outfit elven-ranger
  --capture DIR --capture-warmup 3`; repeat with `--turn 90` or `--turn 180`
  for side and rear views, and `--jump --capture-every 0.5` for motion.
  These are initial study interpretations: accessory completeness and visual
  fidelity still require review against the supplied studies.
  Ordinary lineups use real-time deadlines. Hardware jump previews keep the
  takeoff pose during initial uploads. The clock starts after at least six
  renderer completions and three consecutive updates within 1/30 second,
  or after twelve completions on a slow device. The pose and lineup then
  advance together by at most 1/30 second per update. A stall
  stretches the preview so a character cannot miss a jump cue. Interactive
  jumps average the last four bounded steps to smooth short and long frame
  pairs. Captures retain individual steps and their readback barriers. Explicit
  review steps and software rendering keep their existing clocks.
  Each capture holds its pose during GPU readback. A bounded background
  worker writes lineup PNGs and finishes before the process exits.
  Set TOR_LINEUP_TIMING=1 to log one 3d_lineup_frame JSON record per render
  with the renderer completion gap in ms (null on the first frame), animation
  step, real update interval (`real_step_ms`), pause flag and each actor's jump phase (null outside a jump). This
  measures the renderer schedule, not the operating system's display queue.
  Automatic wardrobe cycling follows that same presented lineup clock, so slow
  model rebuilds and readbacks do not skip through outfits between captures.
- Independent equipment preview: repeat `--wear helm`, `--wear boots`, and
  `--wear cloak`, and one body armour, with `--bestiary` or `--lineups`. Body
  armours follow the Rogue style guide: `leather`, `studded-leather`, `ring-mail`,
  `scale-mail`, `chain-mail`, `splint-mail`, `banded-mail` and `breastplate`.
  In live play, the server's disclosed `worn` list selects the same pieces:
  each Rogue armour asset maps to its own torso recipe. For example,
  `--lineups --family Warrior,Mage --outfit royal-princess --wear helm --wear boots
  --wear cloak --wear breastplate --capture DIR` combines the preset with a steel
  helm, leather boots, a travel cloak and a fitted breastplate. These pieces override only their own regions and
  remain equipped while O or `--wardrobe-cycle` changes the outfit. A closed
  helm hides the preset crown/hood, loose hair and covered earrings; boots replace
  footwear and its attached trim. Clearing a visual equipment selection in the
  composition API restores the currently selected preset's piece; omit `--wear`
  to review that preset alone. Native mage robes retain their pose-aware
  deformation with accessory equipment. This first preview supports dressable
  humanoids; unsupported bodies keep their existing recipes. Breastplates fit
  over the selected torso layers without replacing sleeves or skirts. The female
  variant has a contoured front and an opening fitted from the same bust landmarks
  as garment necklines; the male variant retains a broad chest plate. Existing
  cuirasses participate in the fitting surface when worn underneath. Covered
  bodice ornaments are suppressed; straps and pendants fit the resulting exterior.
  Cloaks use the same armor surface for resting and posed upper-back clearance.
  Additional armor regions and slots, general cloth collision and gameplay
  integration remain future work. `--wear` is rejected for live connections and the item gallery.
- `--fallen-lineups` shows the same five generated individuals in settled
  death poses, with a full lineup and two close views framed around the fallen
  bodies, clothing and held props. For manual corpse review, use
  `--fallen-lineups --capture DIR --capture-warmup 12`; repeat with
  `--azimuth 90` for another angle. Captures have `fallen-` in their names.
  This mode cannot combine with gallery, travel-study, idles/antics or
  portraits/photos.
- `scenarios/menagerie` (in this crate) is a lit hall holding its supported
  creature recipes, wandering at peace except an emu and a snake that fight, with
  items on the floor: `--scenario crates/client-3d/scenarios/menagerie`
- `scenarios/peaceful-menagerie` (repository root) is a fully lit 32 by 25 cell
  hall with one of each of the 26 current Rogue mob archetypes:
  `--scenario scenarios/peaceful-menagerie`.
  - **Creatures:** they keep their catalog bodies, models and abilities, but
    every species is passive and no faction has enemies. They explore using
    ordinary AI (rooted creatures stay rooted), and time advances only when the
    visitor acts.
  - **The visitor:** needs no food and can see invisible creatures, including
    the phantom.
  - **The xeroc:** shown openly, because this package's rules remove its
    disguise and touch ambush.
  - **Regenerating:** the package is derived from `scenarios/rogue-exploration`
    by `python scripts/generate_peaceful_menagerie.py`. Run it after Rogue
    catalog changes, then `tor-scenario validate`.
  - **Tests:** `python -m unittest scripts.test_peaceful_menagerie` checks the
    roster and peaceful policy. `scripts/test_peaceful_menagerie_process.py`
    checks 30 ordinary waits through real server and headless processes. The 3D
    process suite's
    `test_complete_peaceful_menagerie_renders_and_waits_without_hostility`
    checks rendered models and native wait input in the real 3D window.
- `scenarios/crowd` (in this crate) is the smaller rendering diagnostic: 24
  creatures and the player, using the menagerie's palette. Use
  `--scenario crates/client-3d/scenarios/crowd --distance 16` to frame all 25.
  The default distance only framed 15 in the local camera-count check.
- `scenarios/crowd-hundred` repeats the same creature mix with 100 NPCs and the
  player in a spaced layout. Use
  `--scenario crates/client-3d/scenarios/crowd-hundred --distance 34` for the
  target of 100+ visible creatures at 60 FPS (16.7 ms/frame). Its placement respects the server's Manhattan
  sight limit, including ground beneath the bodies. Local native acceptance
  verified 101 body-bearing actors in the camera throughout the measured window;
  this establishes the workload, not a frame-rate guarantee. The current
  standalone release measurements remain below the 60 FPS target.
- `--frame-stats SECS` (1 to 600) times live play. Once the world appears it
  waits until five seconds pass without a frame over 250 ms, noting the longest
  frame meanwhile (`worst_settling_ms`, where creature construction stalls show),
  then times every frame for SECS with presentation unsynchronized, prints one
  `3d_frame_stats` JSON line and exits. Use `--frame-stats-vsync SECS` instead
  to keep the normal game window's synchronized presentation setting.
  `models_ready_ms` measures elapsed time from the first game view to the
  start of the final uninterrupted period with no pending or failed models.
  It excludes the settling wait. A scene ready on its first update reports zero.
  `present_mode` records the requested Bevy window mode. `over_60hz` and
  `over_30hz` count timed frame intervals longer than 1/60 and 1/30 second.
  Each interval counts once per exceeded budget regardless of its length.
  These counts cannot identify frames discarded by the compositor.
  `jitter_ms` is the mean change from one interval to the next, which an even
  frame rate can hide, and `motion_jitter_ms` the same for the game clock.
  The report gives the mean, nearest-rank
  p50/p95/p99 and maximum frame times; instantiated creatures, mesh entities,
  skinned meshes, point and shadowed lights, the longest creature or crystal
  light range (`max_glow_range`, null if absent), visible soft contact shadows
  (`ground_contacts`), posed rigs; per-frame animation work
  on the main thread (pose, robes, drapes, hair) and hair's own stages; and each
  render pass's recent GPU and CPU time where the device can time passes.
  `pipeline_ms` reports wall-clock samples per stage (frames, mean, p50, p95
  and max in milliseconds). Main runs from First to Last. Handoff spans the
  end marker in Last to entry into render extraction, including any wait for
  the render world. Extract wraps the existing extraction callback. The prior
  render schedule is split into extracted commands, assets, meshes, views
  (including acquiring the window surface), queue and sort, preparation,
  and rendering (including submission and presentation). Rendering can overlap
  main work. These durations include waits and must not be summed as CPU time.
  `window_prepare` is part of `views`. It brackets Bevy's window preparation,
  including swapchain acquisition, any reconfiguration on retry and scheduling
  delays. The probes run only for frame statistics and TOR_LINEUP_TIMING=1.
  `slowest_render_interval_ms` keeps the longest interval between consecutive
  render end markers and the stages that produced the later frame. Its
  `gap` covers the time from the previous render end to the first command
  marker. Add the render stages from `commands` through `render` to
  `gap` to recover `interval`. The corresponding main, handoff and extract
  times can overlap the previous render. This interval excludes compositor
  timing and can differ from Bevy's `max_ms`. The value is null when no
  complete pair of markers was observed.
  `hip_fit_frames` counts scheduled fits across `hip_wearer_frames` actor
  samples. The drapes timer includes the hip panel deformation work.
  Beyond six body heights, both profiles stagger idle NPC hip panel
  fits across three frames with a 100 ms refresh deadline. Joints still
  move every frame. With `lod=on`, idle NPCs beyond three body heights
  also qualify when their projected height is below 144 physical pixels.
  Both thresholds use a minimum body height of one world unit. The player,
  close-ups, portraits, moving actors and dependent robe or apron layers
  keep full cadence. Beyond three body heights with a measured viewport and
  `lod=on`, the idle player checks every pose but can reuse the last published
  panels within 0.0015 model units or one eighth of a rendered pixel at body
  depth, whichever is smaller. Set `pace_hips=off` in TOR_RENDER_PROFILE for
  comparison.
  `asset_work` totals extracted mesh and image counts and raw vertex, index
  and image bytes over its reported frames. Divide by those frames for means.
  The data excludes padding and does not measure actual bus traffic.
  `in_place_meshes` counts the subset of extracted meshes that rewrote
  their resident vertices. `reused_index_bytes` counts the corresponding
  index bytes already on the GPU, included in the raw `index_bytes` total.
  `allocator_ms` brackets both in-place updates and Bevy's mesh allocation
  and upload system within `assets`. It includes scheduling gaps and can
  overlap other asset work.
  `frustum_creatures` reports the minimum/maximum distinct actors with generated
  body geometry in the sole active 3D camera over all timed frames. It excludes
  held props, decorations and deliberately oversized hair/cloth culling bounds.
  `sampled_frames` must equal `frames`; missing or ambiguous camera data increments
  `unavailable_frames` and makes both extrema null. Counts run after current-frame
  culling. The original `creatures` field still counts instantiated actors.
  Frustum presence does not prove unoccluded pixels; inspect a captured view
  separately. Avoid screenshot readbacks during performance measurements.
  For example, `--scenario crates/client-3d/scenarios/crowd-hundred --distance 34 --seed 7 --frame-stats 10`.
  For matched crowd measurements, create one benchmark save and wait for
  its server to exit. Each new game has a separate cosmetic identity, even
  with the same simulation seed. Give each run a fresh copy of that closed
  `game.db` in a separate directory and replace `--seed 7` with
  `--save PATH_TO_COPY`. Keep the scenario and camera fixed. Check
  `frustum_creatures` and `mesh_detail.full_triangles` before comparing
  timings when the set of eligible parts should be unchanged.
- In live play, fitting loose hair against the body runs on background threads:
  each wearer's hair keeps its last fitted shape between solves, and free workers
  go to the wearers that have waited longest, sooner the nearer they are to the
  camera. Beyond six body heights (minimum six world units), other characters
  keep scalp pins and body-aware lock motion but skip per-face correction.
  The same simplification applies to small idle NPCs under the 144-pixel
  rule above. Moving actors immediately return to distance-based scheduling.
  Between solves at the same reduced detail level, locks reuse their
  last uploaded mesh until any vertex moves more than 0.003 world units.
  Initial fitting allows up to 48 relaxation passes per lock. Animated hair
  starts from the previous fit and keeps swept contact with up to eight passes,
  or four beyond ten body heights (minimum ten units) for other characters.
  Idle NPCs beyond three body heights also use four passes when their
  projected height is below 128 render pixels. The scalp still follows
  the head every frame. Movement and reactions end this shortcut.
  At most one distant fit starts per frame, chosen by wait and proximity.
  Minor clipping is possible. The player, close views and initial fits keep
  full contact. Hair samples the current body pose when a solve starts,
  sharing any contacts already computed for a fitted cloak. Frame stats
  count candidate wearer-frames in `hair_wearer_frames` and those supplying
  contacts to a solve in `hair_contact_frames`. A solve can finish in a
  later frame. Frame stats count completed simplified fits in
  `hair_chain_solves`, including the subset with a four-pass limit in
  `hair_distant_solves`. Offline reviews and model benchmarks keep full contact
  inline. In the stage timings, constraint setup counts toward contact time.
- `TOR_3D_CURSORS=DIR` saves the cursor icons, enlarged, for inspection
- `TOR_3D_PROFILE_BUILD=1` enables local startup timings for model cache misses
  and scene construction phases, plus live/idle model-cache payload and evictions.
  `3d_slow_frame` reports frames over 40 ms and any pipelines compiled in them.
  The background character generator shares unpainted surfaces across matching
  ordered sculpts, grids and vertex placement modes. It applies each wearer's
  pigment, coverage cuts and transforms on emission. The 128 MiB idle worker
  budget includes up to 128 surfaces using at most 32 MiB on desktop or 8 MiB
  on Android. `3d_sdf_reuse` reports each hit and retained surface bytes.
  `3d_sdf_mesh` times sampling on misses and `3d_sdf_emit` separates lookup
  or sampling from painting and triangle emission. `3d_rigid_batch` reports
  generated rigid mesh bytes. Each `3d_rigid_batch_reuse` reports the payload
  already present in the renderer when a batch arrives. These byte counts
  exclude the joint palette and renderer overhead. `3d_cluster_reuse` counts
  source triangles whose grid evaluation was already done in the same job.
  That includes rejected reductions when a limb needs its original mesh.
  Profiling is off by default.
- CPU construction comparisons use `python scripts/perf_compare.py BASE --case models`
  from the repository root. Both revisions must contain the versioned `model_bench`
  example and its validator. Three fixed compositions each produce three cold/warm
  spawn pairs; cold starts with an empty model cache and warm reuses that cache while
  retaining the first model. World/rig creation and queued entity insertion are timed;
  material setup and mesh accounting are outside the timers. Mesh byte counts cover
  CPU vertex/index buffers, not total process memory or GPU residency. The current workload
  also records 30 CPU pose-update timings per sample at 50 Hz, following two untimed
  initialization updates and a jump trigger. It runs the same pose, transform and
  soft-body schedule as review playback, including hair/cloth fitting. Schedule
  execution is timed; timestep updates and pose-change checks are outside the timer.
  This is not GPU rendering, total application frame time or display pacing. The
  standalone producer disables optional startup profiling during measurement. It
  enables a bounded latest-frame profile for pose/joints, robe fitting, drape
  updates and hair/contact fitting; ordinary playback leaves this disabled.
  Model workload version 4 additionally splits hair time into control fitting,
  mesh deformation, face/edge constraints, and mesh writes/normal reconstruction.
  Nested stage totals must fit inside hair time; they are not added again to the
  top-level total. These phase totals exclude scheduling, transform propagation
  and soft-body work. Compare only matching workload versions.
- `--demo-hunt` explores and fights whatever it finds
- `--gallery` shows every prop on a stretch of cave floor, no server needed
- `--demo-interact` runs a scripted pass over pick up, drop, equip, remove,
  eat, travel and doors against the real server
- `--demo` wanders automatically; `--capture DIR` saves a screenshot every four
  seconds; `--quit-after SECS` exits cleanly; `--distance N` sets the camera distance; `TOR_3D_DEBUG=1` logs views

Capture waits for each GPU readback before requesting another image, so a slow
renderer cannot accumulate screenshot targets and transfer buffers. Frame
reports include the number of captures in flight at submission. A readback that
does not finish by the existing quit deadline still produces a failure. Capture
intervals and `--quit-after` use elapsed real time, so animation-clock clamping
does not stretch these timers on a slow renderer.

## Render profiles

A render profile sets how much the client spends drawing each frame. It is
chosen once at start-up, and there is no player-facing choice yet: this is the
machinery for one.

| Profile | Used by | What it does |
| --- | --- | --- |
| `full` | Desktop, by default | Every effect, baked surface noise and staggered cloak fitting on distant idle NPCs in play |
| `low` | The [experimental Android client](android/README.md) | Half-size picture that shrinks further under load, baked rock noise, matte rock lighting, no ambient occlusion, bloom or shadows, serial scheduling, paced cloak fitting |

Developers can pick a profile and override single settings with
`TOR_RENDER_PROFILE`, a comma-separated list such as `low,scale=0.67,shadows=on`.
An unknown name, setting or value stops the client with an error.

| Setting | Values | Effect |
| --- | --- | --- |
| `scale` | 0.25 to 1 | Fraction of the screen's width and height that is drawn. Applied on Android only so far |
| `adaptive` | `on`, `off` | On Android, shrink the picture while frames miss their pace, down to 80% of the selected scale, and try larger ones again after a steady stretch |
| `noise` | `hashed`, `baked` | Compute surface noise in the shader or use textures baked at startup for rock and detailed model surfaces |
| `lighting` | `full`, `diffuse` | Full rock lighting and model micro-detail, or matte rock lighting and simpler model lighting |
| `paint` | `on`, `off` | Run each rock face's recipe once into a texture and draw rock from it. Needs `noise=baked` and `lighting=diffuse`. On in low |
| `prepass` | `on`, `off` | Draw depth before color. On in full; it cost more than it saved on the tablet |
| `grounding` | `on`, `off` | Add soft contact shadows to lit, grounded actors in live play without shadow maps. They lean away from the player's lamp. Enabled on low. The full profile keeps its mapped shadows. |
| `local_glows` | `on`, `off` | Limit crystal and creature lights to 2.5 world units on low. Full keeps their original ranges. The player torch, doors, stairs and action effects keep their reach on both profiles. |
| `occlusion`, `bloom`, `antialiasing`, `shadows` | `on`, `off` | Keep or drop each effect |
| `queue` | `1`, `2`, `3` | Frames that may wait for the display. A longer queue hides a late frame but can show an action one refresh later. Three on full, two on low |
| `hdr` | `on`, `off` | Light the scene in sixteen bits a channel and map it to the screen in a pass of its own. Bloom needs this pass and keeps it |
| `tonemap` | `tony`, `fitted` | Map colors to the screen with a lookup texture, or with a formula |
| `player_lod` | `off`, `0.5` to `1` | Let the player's own body use simpler geometry too, choosing it by this fraction of its size on screen |
| `refreshes` | `off`, `auto`, `1`, `2` | On Android, start each frame on the display's tick and hold it for this many refreshes. `auto`, the Android default, tries one refresh first and falls back to two. It needs `adaptive=on` |
| `quick_finish` | `on`, `off` | Smooth edges and map colors to the screen in one pass instead of two. On in low |
| `merged_passes` | `on`, `off` | Draw the whole scene in one render pass, then finish it and draw the interface in a second. A tile-based chip loads and stores the picture less often. On in low; needs `quick_finish=on` |
| `compact_color` | `on`, `off` | Light the scene in a smaller color format where the device can draw to it. On in low |
| `cascades` | `2`, `3` | Live directional shadow maps. Three covers 12, 24 and 48 units. Two covers 12 and 48 with less mid-distance detail. Neither mode enables shadows when disabled. |
| `scheduling` | `parallel`, `serial` | Spread the engine's systems over worker threads, or run them in turn on one thread for the game and one for rendering. Serial Android play also limits Bevy's compute pool to one worker to reduce stalls during transform propagation. Background model loading and I/O keep their own pools. |
| `lod_scale` | `0.5` to `1.0` | Multiply projected NPC mesh size for detail selection. Defaults to 1 on full. Low uses 0.5 on Android and 0.9 on desktop. Smaller values select simpler geometry earlier while preserving surface resolution, UI, the player and portraits. |
| `rigid_batches` | `auto`, `on`, `off` | Group opaque rigid NPC surfaces by material and available detail levels. Windows groups these surfaces automatically. Other platforms group them when shadows and ambient occlusion are both active. With the short figure shader (`lighting=diffuse` without shadows or ambient occlusion) and a `lod_scale` below 1, `auto` and `on` instead join all of a figure's solid limbs into one mesh; `off` draws each limb. Set the same explicit value on both runs when comparing those effects. Disabling LOD also disables grouping. |
| `parallel_models` | `on`, `off` | Allow two background model workers when the async pool has at least three threads. Enabled in `full` and in Android’s `low` profile. Desktop `low` defaults to one generator. |
| `cloaks` | `auto`, `priority` or a nonnegative integer | Both profiles default to `auto`. Zero fits every CPU-driven cloak every frame. A positive interval gives one wearer a turn every N frames. |
| `pin` | `on`, `off` | Keep the game and render threads on the fastest cores, where the host supports it |

With `lighting=diffuse`, shadows off and ambient occlusion off, the model
shader adds up the diffuse part of every point and directional light, then
draws one GGX highlight from the direction most of that light comes from. It
retains emissive surfaces, alpha, distance fog and cavern reflections, which
it computes from the same formula that paints the reflection cube.
A roughness floor of 0.28 softens the sharpest highlights at tablet resolution.
Use Bevy's standard lighting for scenes that need spotlights or additional
material layers. Enabling shadows or ambient occlusion selects standard
lighting, while `lighting=full` also enables procedural surface detail.

Frame times measured inside the client miss skipped refreshes, and Windows paces
a covered window differently from one in view. `scripts/screen_cadence.py PID
SECONDS` raises a running client and counts the refreshes each picture stayed on
screen. On a 60 Hz laptop with an RTX 2060, a `rogue` hunt with seed 23 skipped
163 and 130 refreshes in two 40-second runs with `queue=2`, and 2 and 1 with
`queue=3`. The laptop lowers its clocks until the work just fits a refresh, so
an uncapped run of a hunt still reached 122 FPS. Three 50-second hunts with other
seeds skipped 1 refresh between them. The 100-character crowd skipped 6 in 40
seconds. These runs used the optimized development build. Send the client's
output to a fast disk or nowhere when measuring: with `TOR_3D_PROFILE_BUILD=1`,
writing its log to a full hard disk stalled frames for up to 0.9 seconds.

Live play and the bestiary use three cascades by default. To isolate the
shadow change compare `full,cascades=2` with `full` at the same camera distance.
Desktop bestiary and lineup runs honor `TOR_RENDER_PROFILE` for lighting,
shadows, material detail and scheduling. The desktop window stays at native
resolution even under `low`. Use the same profile when comparing captures.
In live play, low uses a shared feathered mesh under each grounded figure.
It follows the body's facing and shrinks as the figure jumps. The raised
outer edge accommodates shallow rock slopes. It approximates floor contact
and can intersect steep relief. Ghosts, fliers and unlit actors leave no
mark. The mesh never participates in picking or portrait framing.

The lineup uses the directional key for shadows and retains the warm point
lights as fill. When shadows are off, the renderer binds 4×4 placeholder
maps for the unused cube faces and directional layer. With shadows enabled
the profile preserves the configured map sizes. Lineup timing reports
`shadow_map_sizes` as the point and directional widths in pixels.

The startup bake reuses adjacent planes of the four-octave noise field.
An independent reference checks every quantized value and slope byte.
The terrain shader compiles only the chosen noise and lighting paths. All
biomes share those settings, including mixed surfaces. Sewer deposits use
the visible brick courses and paving joints to determine where soil collects.
`directional_casters` in the frame report counts body mesh candidates per
cascade at the last visibility update. A mesh may occur in multiple maps.
The field is null without a unique active view and shadow-casting key.
For each map, the renderer clips the camera slice to visible receiver heights
and compares caster bounds perpendicular to the sunlight. Offscreen casters
can still reach the floor. `directional_casters_rejected` counts individual
mesh submissions removed from nonempty slices in that update, including
scenery. It excludes entire slices skipped above or below the room.

Detailed models sample grain and weave at each vertex's original position,
interpolated across the visible surface. The pattern follows moving parts,
including skinned meshes. CPU-deformed hair and garments retain a three-float
position per vertex (12 bytes on either profile). Rigid and skinned parts reuse
their existing positions. Deformed surfaces with unchanged indices, layout
and vertex count can update their resident GPU vertex range directly.
The renderer checks the current allocation on every update. New geometry,
changes in topology and frames with an upload limit use Bevy's allocator.
Detail fades between 0.4 and 1 noise cell per pixel
to reduce shimmer. The diffuse profile skips this shader work.

Where two rocks meet, full lighting samples both and blends them. Diffuse
lighting picks one rock for each pixel along a ragged, slightly darkened
edge. The blend holds both samples live in every pixel of a styled room,
seam or not. On a Fire tablet that alone cost four fifths of the frame rate.
With `paint=on` the recipe leaves the scene shader altogether. Each face of
exposed rock gets a 64-texel tile in two shared 4096-texel textures, one for
color and one for its bumps and glow, and is painted there once. Drawing it
then costs two texture reads plus light and fog. Digging or building repaints
only the faces whose shape changed. Rock beyond the 4,095 tiles is drawn plain.
All styled rock still shares one pipeline per profile. A pipeline for each
surface ran a little faster there, but took twice as long to compile at
startup.

Both profiles share a baked noise volume between cave and model materials.
The two textures use about 8 MiB of texel data. The noise repeats every
16 noise units, giving smoother strata and straighter floor cracks. To compare
the per-pixel version at full lighting, set `TOR_RENDER_PROFILE=full,noise=hashed`.
The `baked_cave_materials` frame statistic counts materials with both textures
bound and baked sampling enabled.

Live rigs use `lod=on` by default. The generation worker clusters vertices of
large, opaque body meshes on two grids. The far grid uses 0.026 model
units and the intermediate grid normally uses 0.011. In compact mode
(`lod_scale` below 1), rigid meshes of 16,384 or more
triangles that retain over 10% of their triangles at far detail use
0.016 for the intermediate mesh. Both levels start from the original
mesh and preserve its picking bounds and material. The far grid normally
removes at least two thirds of the vertices and triangles. The intermediate
grid must remove at least half of each and retain more triangles than the
far mesh.

Compact mode (the Android default) spends triangles where a surface bends
instead. The worker welds vertices closer than 0.006 model units, then folds
vertices into their neighbors while the surface stays within 0.004 units for
the intermediate mesh and 0.01 for the far one. The far mesh carries on from the
intermediate one. Changes in pigment, facing and joint weights count as
distance, and open rims and seams never move. Parts of 256 triangles or more
take part if the far mesh saves at least half. Hands, rags, leaves and other
fixed parts outside the body do too from 1,024 triangles.

Cloth that moves point by point keeps every vertex. Its triangle list alone is
shortened, with no edge folded over more than 0.05 units so that it can still
bend. Patches that repeat a point share one vertex if the copies look alike.

The worker counts triangles after keeping one face per winding
for each set of three cells. This preserves thin surfaces seen from either
side without drawing identical faces again in the shadow and depth passes.

With rigid batching enabled, the worker simplifies each limb in its own
joint space before combining three or more surfaces with the same material
and detail levels. The same grids apply with grouping on or off. Grouping
only affects NPCs. The player retains the same detail policy in both runs. Each joint retains its own transform and picking bounds.
In low, a figure away from the camera goes further: all its solid rigid limbs
become one mesh whatever their materials, for the player too. Each vertex names
its joint and its surface, and the figure shader looks the surface up in a small
table. Close up, the limbs draw themselves again. They keep their joints, bounds
and pointer targets throughout. In the Peaceful Menagerie this took the creature
meshes on screen from about 260 to 50.
Surfaces above 16,384 triangles stay separate so large parts such as horse
bodies can be shared across outfits.

The live rigs share up to 32 MiB of reduced vertex and index data. Intermediate
meshes can use up to 12 MiB on Windows and 16 MiB elsewhere. Windows reserves
more space for distant meshes because batched vertices carry joint data. This excludes temporary generation
buffers and renderer overhead. If the intermediate mesh is unavailable,
the part keeps its original mesh until the far level is appropriate.

Each level becomes eligible when one grid cell projects to less than 1.25
physical pixels at the body center. It stays eligible until that cell reaches
1.6 pixels. NPC selection uses the standard grid sizes and the profile's
`lod_scale` bias. An open portrait always restores its owner's full mesh.
The player stays at full resolution except in compact mode, where the
intermediate mesh is eligible using the 0.016 grid and actual projected
size without the NPC bias. Even at maximum zoom out the player never uses
the far mesh. Soft body surfaces with a shared
frame and up to three moving regions retain their original joints. Each grid
cell averages the vertex weights so its center follows the average motion
during breathing and movement. Cloth, hair, other skinning layouts, stand-ins
and offline studies retain their existing geometry. Use `full,lod=off` or
`low,lod=off` for the respective reference.

The last sampled exploration view reports `visible_geometry.triangles`
by visible mesh instance, including geometry outside the reduction system.
The groups distinguish player and NPC body surfaces, loose hair, drape
and cloak hierarchies, remaining actor attachments, cave materials and
other world meshes. Fixed hair or clothing built into a body mesh counts
with the body. Empty groups are omitted. Check `missing` for instances
without a known triangle count. Visibility precedes GPU occlusion and
clipping, and does not count additional render passes.

The last sampled exploration view reports `mesh_detail` in frame stats.
`full_triangles` and `selected_triangles` count the original and active meshes
for eligible visible parts, once per instance. `player_selected_triangles`
and `player_triangles_saved` isolate the player's contribution to those
totals. Pipeline stage and allocator summary times are printed to four
decimal places in milliseconds to keep the Android log record compact.
`reduced_parts` counts active
replacements, including the subset reported by `intermediate_parts`.
`small_mesh_triangles_saved` reports savings for visible meshes originally
below 4,096 triangles. A combined draw counts as one mesh at its total size.
`resident_bytes` counts each live reduced asset once across rigs, including
offscreen rigs. These are mesh counts before clipping and exclude
additional depth and shadow submissions.

Check presentation intervals before trading away more distant detail.
On a Fire HD 10 debug build, Peaceful Menagerie seed 2 at distance 16
showed 27 creatures. An experimental coarser mesh level cut visible NPC
body triangles from 455,539 to 323,362 and added 2.2 MiB of resident
mesh data. We kept the existing meshes. Two 32-second presentation
samples per version on copies of the same save gave these results in
run order with the low profile.

| Meshes | FPS | Median interval | p95 | Max | Intervals spanning at least three refreshes |
| --- | ---: | ---: | ---: | ---: | ---: |
| Existing | 28.24 | 33.33 ms | 50.01 ms | 66.69 ms | 133 / 903 |
| Coarser | 28.08 | 33.34 ms | 50.08 ms | 66.64 ms | 160 / 899 |
| Coarser | 28.38 | 33.34 ms | 50.04 ms | 66.71 ms | 135 / 909 |
| Existing | 28.38 | 33.33 ms | 50.01 ms | 50.27 ms | 128 / 908 |

With the existing meshes, forcing `low,scale=0.32,adaptive=off` instead
of the settled 0.40 gave 29.13 FPS and a 49.98 ms p95 in one sample.
Disabling FXAA alone gave 28.63 FPS with a 50.01 ms p95. Neither
change eliminated regular three-refresh intervals. These checks
cover one wide view on one device. Recheck closer views and release
builds separately.

Before separating detail selection from batching, forcing
`low,rigid_batches=on` also changed which meshes were eligible for
reduction. In one run of that same view, drawn mesh instances fell
from about 650 to 370, but visible NPC body triangles rose to 687,548
and player triangles rose from 90,060 to 165,086. Presentation fell to
25.66 FPS with 281 of 820 intervals spanning at least three refreshes.
To isolate the cost of grouping, hold player and NPC detail fixed and
check both triangle counts before comparing timings.

With compact detail available in both modes, two more 32-second samples
per setting on the same Fire HD 10 debug scene gave the following results.
The order reversed for the second pair at each distance. The last column
pools both samples. Scale was fixed at distance 6 and settled at 0.40
at distances 9 and 16.

| Distance | Scale | Rigid batches | FPS per run | Intervals spanning at least three refreshes |
| ---: | ---: | --- | --- | ---: |
| 6 | 0.45 | off | 29.54, 29.38 | 94 / 1,885 (5.0%) |
| 6 | 0.45 | on | 28.07, 27.86 | 277 / 1,791 (15.5%) |
| 9 | 0.40 | off | 28.96, 28.93 | 191 / 1,852 (10.3%) |
| 9 | 0.40 | on | 29.26, 29.31 | 163 / 1,873 (8.7%) |
| 16 | 0.40 | off | 27.23, 28.14 | 328 / 1,770 (18.5%) |
| 16 | 0.40 | on | 29.10, 29.35 | 149 / 1,871 (8.0%) |

At distance 16, both settings submitted 455,539 NPC and 90,060 player
body triangles. Grouping reduced drawn mesh instances from about 650 to
425 and added 1.2 MiB of reduced mesh data. At distance 6, a visible
batch can include limbs outside the camera. NPC body triangles rose from
320,530 to 393,696 for only about 20 fewer drawn instances. Keep the
low Android profile unbatched by default. Recheck near and distant views
when changing culling or grouping.

Free-hanging cloaks and high-back panels use the same GPU skinning path.
The top two rows stay pinned while the hem follows the swing of the pivot.
Each wearer has independent joints. The cloth mesh stays immutable.
Cloaks that need torso contact or inter-layer correction retain CPU fitting.
The scheduling options below apply only to these CPU fits.

In live play, `cloaks=auto` staggers cloth fitting for idle NPCs farther
than six body heights from the camera (at least six world units) and for
smaller idle figures that meet the 144-pixel rule above. It skips
at most two consecutive frames and fits again once 100 ms has elapsed.
The player's cloak, close-ups, movement, actions and reactions stay on the
full-rate schedule. All poses and drape joints still advance every frame.

On the automatic and nonzero interval schedules, a single idle back sheet
over static torso armor can keep its last fitted mesh beyond three body
heights. With a projection, the swing threshold is at most a quarter render
pixel at the actor center. The threshold also caps the estimated motion at
1.5 mm nearby or 3 mm for smaller NPCs. The player requires a projection.
Each comparison uses the last fitted rotation so small swings accumulate.
Wraps, layered mantles, portraits and active poses bypass this check.

`cloaks=priority` schedules the player's cloak every frame and at most
two NPC wearers. One slot favors nearby actors, movement and reactions,
weighted by frames since the last scheduled fit. The other goes to the
remaining wearer who waited longest. Hidden rigs consume no slots.
Use `low,cloaks=2` to reproduce the previous tablet schedule.

The frame report totals all cloak wearer-frames in `cloak_wearer_frames`.
It counts those animated by joints in `skinned_cloak_frames` and those
scheduled for CPU fitting in `cloak_fit_frames`. Use `full,cloaks=0` as the
full-rate reference. Of the scheduled CPU fits, `cloak_reuse_frames`
counts those that kept the previous mesh under the idle swing threshold.
Free sheets follow every pose on the GPU and contribute only to the
skinned and total wearer counts.

For meshes that still deform on the CPU, the renderer checks the vertex
layout, indices and resident buffer range before streaming new vertex data
in place. Other changes use Bevy's normal mesh allocation path. The
`asset_work` report counts `in_place_meshes` and `reused_index_bytes`.

`TOR_RENDER_REPORT=5` logs a `render-report` line every five seconds with the
frame rate, mean and slowest frame, time spent in the game's own update, the
current scale and how much is on screen.

The Windows desktop and tablet defaults run the game systems in sequence
on the game thread and render systems in sequence on the render thread.
The two threads still overlap. Other desktops use parallel scheduling.
To compare frame scheduling with the same loading policy, compare
`full,scheduling=parallel` and `full,scheduling=serial` on copies of the
same save. To isolate model loading, keep scheduling fixed and change
`parallel_models`.

On the Fire HD 10 in the distance 16 Menagerie check above, a single
`low,scheduling=parallel` run delivered 16.50 FPS with a 99.92 ms p95
presentation interval. The default serial runs delivered 28.24–28.38 FPS
with a 50.01 ms p95. Changing scheduling also changes task pool sizes
and skips thread pinning on Android. Disabling pinning alone gave
27.88 FPS with a 50.04 ms p95 in one run.

With serial scheduling and parallel model loading on Android, Bevy assigns
three eighths of available cores to background computation, rounded to the
nearest thread and capped at four. An eight-core tablet gets three threads,
so two model generators can work while leaving capacity for hair. Pools
with fewer than three threads use one generator. The player still gets
priority and only one finished rig is installed per update. Set
`low,parallel_models=off` to use the original pool allocation and one
generator on devices with limited memory.

In a Fire HD 10 debug check at distance 9, two generators reduced time from
first view to all models ready from 13.4 to 9.9 seconds in Peaceful Menagerie
and from 12.7–12.9 to 9.6–9.8 seconds in the crowd. Settled throughput stayed
near 25 FPS. Peak resident memory was typically about 20 MiB higher, with
one Menagerie run reaching 1,344 MiB against 1,190–1,193 MiB with one
generator. These are device checks on copies of the same saves.

Android also requests wgpu’s `MemoryUsage` allocation policy, including
during offscreen review. Smaller Vulkan memory blocks reduce unused space
while models arrive. This does not cap individual mesh or texture sizes.
In three debug runs per scene on the same Fire HD 10, peak resident memory
was 1,113–1,154 MiB in Peaceful Menagerie and 1,093–1,163 MiB in the crowd.
The earlier two-generator runs used 1,212–1,344 and 1,188–1,189 MiB
respectively. All runs retained the same number of posed actors. Peak
memory includes the native heap, graphics allocations and mapped files.

Offline review modes and scripted captures always draw with `full` on desktop,
so reference images do not depend on the environment.

## Missing models

Gameplay selects procedural recipes from disclosed, palette-approved asset IDs.
It tries the specific ID and then its dotted parents: a new
`creature.animal.equine.authored` can use the generic equine recipe. Display
names do not select anatomy, equipment, or item identity.

When no creature family is supported, a neutral, visible marker stands in for
the model. Its disclosed name, description, and interactions remain available.
Items fall back to their disclosed class (a potion bottle, scroll, weapon, and
so on); an unclassified item uses a neutral object marker. Unidentified items
use only their disclosed appearance asset and class. Adding scenario content
therefore does not require adding a matching 3D model.

## Session ownership

Default launches atomically reserve a new directory under the save root and
retain previous sessions, including when launches share a clock timestamp.
`--save-root DIR` changes that root; `--save FILE` explicitly selects a saved
game. Each private backend receives separate owner and read-only spectator
credentials through its environment. Credentials are not written to logs,
save directories, or command-line arguments.

The client owns only the backend it starts. Startup errors, normal exit, and
unwinding stop and reap that process. Joining an existing server leaves its
process lifetime with its owner. Quitting uses the shared client's durable
save barrier before stopping a private backend; failed or unconfirmed closure
returns a failing process status.

Startup applies every handshake and control-acquisition message to shared state,
then presents one settled initial view. Status explanations follow that view
before input becomes ready; normal gameplay updates retain their original order.

The worker admits one command at a time. Its event queue holds at most 64
notifications, preserves their order, and applies at most one view per frame
so deferred scene entities are available before the next reconciliation.
Commands retain the shared input context from the view used to interpret them.
The worker refuses obsolete stream, branch, cursor, readiness, or observation
contexts instead of restamping them with newer authority. Stream and branch
resets clear local errands, inventory selection, old narration, and transient
state cues.

## Independent maintenance

The [continuation plan](../../docs/plans/3d-art-continuation.md) records the
implemented art foundations, reviewed behavior, remaining challenges and next
shared modeling work. Art targets do not establish runtime equipment support.

Run its checks explicitly from the repository root:

```
python crates/client-3d/scripts/verify.py --profile debug
python crates/client-3d/scripts/verify.py --profile release
```

The gate includes model tests, procedural geometry tests, matching server/client
builds, and native acceptance through a real window and OS keyboard input.
Linux needs a native display and the build and display libraries in the
3D job in `ci.yml`. Hosted CI runs a single Linux debug
[build, launch, and input smoke check](../../docs/development/3d-compilation.md).
The full verifier runs locally and writes receipts under `.local/verify-3d/`.
Failed native processes keep diagnostics in that run's `process-failures/`
directory.
Process tests run through the shared test runner, which writes each outcome and
traceback to `process-tests-tests.jsonl` as it happens. A failed or timed-out
step prints the slowest tests and every recorded failure.

Run both profiles locally before relying on an art or gameplay change.
The full local run includes model lineups, the bestiary, outfits, equipment,
scripted reviews, the live playlist, and the model benchmark.

With explicit maintainer authorization for an unavailable local display, the
independent verifier also accepts `--waive-local-graphical MANIFEST` for either
profile. It reuses the [exact local graphical waiver contract](../../docs/development/testing.md#focused-iteration-and-local-mouse-exception): current discovered method IDs,
not class names or fixed counts, and an immutable validated manifest snapshot.
Non-graphical checks and both profiles remain required; CI rejects the option.
The pre-window invalid-appearance rejection is non-graphical and cannot be waived.
Receipt `tor-client-3d-verification-v3` separates `gate_passed` from
`clean_passed`; legacy `passed` remains equal to `clean_passed`. An authorized
waived gate may exit zero while both clean fields remain false. Missing or
mismatched actual waiver accounting and changed checked inputs fail the gate.
This mechanism grants no authorization itself and does not replace the hosted
Linux smoke check or the unchanged default local verification commands.

The core Cargo workspace excludes Bevy. Core CI plans that select 3D
compatibility run the same hosted Linux smoke check described above; there is no
standalone hosted 3D workflow. The local debug and release verifier owns
animation, geometry, and rendering qualification. When resuming 3D maintenance,
build and verify against the current shared protocol and client libraries. Run
matching server and client binaries from the same checkout.

For the renderer-free API, start with [the crate overview](model/src/lib.rs): it maps projection,
frame alignment, context-bound commands and the inventory/map/advancement reducers.
Its runnable rustdoc examples need neither a window nor a GPU. From the repository
root, build its API reference and run its examples with:

```sh
cargo doc --manifest-path crates/client-3d/Cargo.toml -p tor-client-3d-model --no-deps --document-private-items --locked
cargo test --manifest-path crates/client-3d/Cargo.toml -p tor-client-3d-model --doc --locked
```

Use `RUSTDOCFLAGS=-D warnings` for a warning-free documentation check, following the
[platform setup in the testing guide](../../docs/development/testing.md).
These focused commands are not substitutes for the independent maintenance gate above.

## Controls

Arrows, numpad or vi keys (`hjklyubn`) move relative to the camera. Combine
two arrows for a diagonal or hold to repeat. F2/F3 turn the camera in
45-degree steps. Drag horizontally with the middle mouse button or two
fingers to turn. The mouse wheel and two-finger pinch control zoom. Space waits, and PageUp/PageDown
or `<`/`>` climb and descend. F7 requests a return to your home plane when
available. Tab toggles the overlay map. M opens the map and journal,
I opens the pack, and A opens the usable items filter. F6 or Ctrl+Tab takes control. Esc closes the pack or
quits. Stepping into a hostile creature attacks it, as in the ASCII client.

Creature names share screen space. If names overlap, the hovered cell takes
priority, followed by hostile creatures and then nearer ones. At long range
the layout leaves extra space between names to keep silhouettes visible.
The Loot switch applies to ground items independently of creature names.

What already happened plays out before the next action. An action counts as
done only once the server has run everything due before your next turn, not
when it acknowledges the request, so every mob's move in a turn arrives and
plays together. Input then waits until that playback has finished. A turn
whose messages stop for three seconds reports an uncertain outcome instead of
waiting further. Acting early keeps that one action and
fast-forwards to the caught-up scene after a fifth of a second, then sends
it, so a quick tap in a fight is not lost. A newer action replaces the kept
one. It is dropped when a new hostile appears, hit points fall to a warning
level, the scene changes, or its target moves, and after four seconds. A
click-to-travel errand keeps walking while the picture stays within about
1.5 seconds of the game, so long walks are continuous rather than stepwise.

The Menu's Settings section has two toggles, both on by default and saved in
`.local/client-3d/settings.json`:

- **Peaceful mobs interrupt:** when off, a non-hostile mob entering view does
  not interrupt.
- **New mobs interrupt:** when off, a mob this character has never seen before
  does not interrupt.

A mob entering view interrupts unless a toggle that matches it is off, so a
hostile mob already seen always interrupts. Leaving view never interrupts.

The toggles govern fetch errands, and journeys you started. The server still
ends a journey when anything new appears. If every newcomer is excused and you
were not hurt, the client sends the same journey again, up to 50 times.
Wounds and other reasons still stop it.

Objects:

- More than four non-corpse ground stacks share a compact treasure pile and an
  always-visible stack count (not a count of individual units). Click the pile
  or its floor cell to choose one disclosed item with Take / Go and take; a
  nearer creature or ordinary item still receives its normal click. Escape
  closes the chooser; it also closes on focus/context loss or when the pile
  shrinks to four stacks. This never automatically picks up everything.
- Hold Alt to show ground-item names and exact quantities, or press F3 to toggle
  them without holding a key. Labels use only currently disclosed appearances,
  group items sharing a cell, and pass clicks through to the world. Crowded
  labels show an overflow count; zoom in to separate them. Labels hide while
  a panel is open or the window is unfocused. Like other keys, Alt/F3 cancel
  a pending click-to-travel errand. Count-only labels do not format discarded
  item names. Each label update prepares disclosed terrain and shaped meshes
  once, then tests each label ray against that frame-local context; camera and
  animated geometry changes still take effect without a new observation.
- Hover any cell for its name, description and what a click does; a frame of
  light marks it (gold: interact, red: attack, blue: travel).
- The cursor shows what a click does: a grasping hand over things to pick
  up (or doors to work), a walking figure over floor to travel to, crossed
  swords over a creature to fight.
- Click a hostile creature anywhere in view to walk up to it and attack, or
  an item out of reach to walk over and pick it up. The server's own travel
  takes the PC there (asked again if something in view interrupts it); only
  if travel is refused does it fall back to steps over the known floor. Any
  key calls the errand off.
- Click: attack an adjacent hostile creature, pick up an item within reach,
  open or close an adjacent door, climb the stairs you stand on, or travel to
  any known floor cell.
- G (or `,`) picks up the nearest item within reach; X opens or closes the
  hovered or an adjacent door.
- I (or Z) opens the pack. Carried items offer Equip, Remove, Eat, Drink,
  Read, Zap and Drop, and items within reach offer Take. Choices come from the
  server's disclosed interactions through `tor_client_common::items`, as in the
  ASCII client.
- The normal inventory has an icon grid and a separate Within reach section.
  Click an item to inspect its description, quantity, equipped state and actions.
  All, Gear and Usable filter carried items; Usable follows disclosed use
  capabilities. Arrows select items locally. Ctrl+F or the search field captures
  typing for a name search of at most 64 Unicode characters. Enter or the first
  Esc leaves search and another Esc closes inventory. D opens the all-items filter.
  The wheel scrolls inventory under the pointer without zooming the world.
  While the pack is open, number keys follow its action order through filters.
  Closing it returns the number keys to the world hotbar.
- I opens the pack and paperdoll. Its slots come from the server's disclosed anatomy, with
  repeated slot kinds kept separate. Select carried gear to compare remembered
  properties with an equipped item; click a matching slot to choose the comparison.
  Unknown bonuses stay unknown. Remove and Equip use the same item actions as the
  pack; a full set of matching slots requires removing an item first.
  Item actions appear directly below the compact item header, before property
  text and descriptions, so long inspection details do not push them out of the
  opening comparison view.
  A large live character preview appears beside the equipment panel. Use its
  Turn left, Front and Turn right buttons, or `[` / `]`, to inspect the current
  appearance. Turning the preview consumes no turn and preserves the actor and
  exploration camera. It follows the live model, including its loading stand-in,
  and closes with Equipment. Narrow windows keep equipment usable and hide the
  preview when there is insufficient room.
  The panel hides the overlay map without resetting its visibility preference.
  In the open world, Tab toggles the overlay map and Ctrl+Tab takes control.
  Switching pages clears search and resets scrolling.
- A device zapped along a direction waits for one: the next movement key aims
  it, relative to the camera like a step, and Esc stops aiming. A device aimed
  at yourself is zapped at once. A device that allows either offers Zap, which
  then waits for a direction, and Zap self.
- When the server asks which item to identify, the pack opens on that choice:
  pick one of the offered items, or decline.
- Discovered traps lie on the floor as plates with a glowing seam: amber while
  their family is unknown, then coloured and fitted with the mechanism they
  spring. The overlay map marks them orange. Clicking a reachable unknown trap
  studies it; known traps are never offered as a travel destination.
- When something holds the character, the pack lists each hold by its holder
  (or as unseen) with Escape.
- The pack also lists granted abilities beyond the basic attack, labelled
  with their cooldowns and supply needs. Self-only abilities act at once.
  Rays and steps take the next movement key. Abilities aimed at a creature
  take a click on one (yourself or an ally for supportive abilities). Esc
  stops aiming.
- Projectile abilities ask the server for their choices. The pack shows each
  page: a thrown source or an equipped launcher, then compatible ammunition,
  with Previous, Next and Cancel. Once a delivery is chosen, the next movement
  key fires it. The session binds every query to its own reply and drops the
  choice when the state it was made from changes.
- F10 opens a right-side character sheet with disclosed attributes and the
  server's advancement pages. The shared live portrait appears beside it;
  Home / End turns the portrait when the command line is empty. Brackets remain
  available for typed commands. On narrow windows the sheet expands and the
  portrait hides when there is insufficient room. Buttons browse Overview, Point pools, Skills,
  Talents, Expertises, Intellect thresholds and Ledger; Tab cycles those sections.
  Page Up / Page Down request the previous / next server page. Scroll the
  page to read long content; the command line stays visible below it.
  Point pools and skill/talent/expertise catalogs have graphical choice cards,
  including each disclosed talent form. Up/Down selects a card; Enter chooses a
  funding pool or requests a purchase preview. A separate fixed-footer button
  (F7) names and confirms the exact retained proposal, even while browsing other
  pages; empty Enter never commits it. Preview cards show disclosed health,
  resources, injury and consequences, with an explicit warning if the result
  would leave the character dead. Balance/refund details remain available
  for review. Stale, unowned or
  unsynchronized pages cannot dispatch choices, and confirmation also requires
  current action readiness. Navigation and controls preserve nonempty drafts.
  Type any [advancement command](../../docs/play/advancement.md) for replacement,
  growth, Intellect expertise or exact supplies; supply pages keep their own
  visible content over retained catalogs. Esc or F10 closes; typing never moves
  the character or turns the camera. Attributes remain read-only disclosed facts;
  no allocation budget or undisclosed prerequisite tree is invented.
- C opens the read-only detection charts (monsters, food, magic, mapping) the
  character has acquired. A number key opens one; Page Up and Page Down page
  it; Tab returns to the list. The connection fetches and checks every page,
  and browsing never takes game time.
- M or the menu's Map entry opens a combined map and journal. The large north-up
  map fits the disclosed current-level terrain: bright cells are visible, dim
  cells remembered, and dark areas unexplored. Tab separately shows or hides the
  see-through overlay map over the world.
  Places, History, Write note and Report tabs share this screen; Page Up / Down and the
  mouse wheel scroll the journal. Narrow windows stack the two panes.
  Click a known tile or use Up/Down to select a destination; Enter or the
  Travel button submits its exact disclosed key. Selection is local, and stale
  views or unavailable action readiness cannot submit a journey. Closed doors,
  known traps, occupied tiles and other levels are excluded. The server chooses
  the route and interruption policy.
- F2 shows the latest retained history, oldest first, beside the map.
- **Report** in the map/journal opens the note editor in play-test report mode.
  It saves an ordinary user-source note prefixed with `PLAY TEST REPORT` and a
  blank line. The nonblank body can use 4078 UTF-8 bytes; the heading uses the
  remaining 18 bytes of the note limit. Tab changes private / actor-visible
  audience, Enter saves, and Esc or Close cancels. The anchor remains the state
  where editing began. Clicking Report again preserves the draft. Reports do not
  capture screenshots; screenshot capture is a separate command. Ordinary notes
  keep their original text without an added heading.
- **Screenshot** (F12, or the HUD/map-journal button) captures this game window,
  including its current UI, as a private PNG attachment at the shown snapshot.
  It never captures the OS desktop and is separate from Report and Write note.
  Player observers may capture without taking gameplay control; spectator access
  cannot upload attachments. While GPU readback is pending, new server views are
  held so later pixels cannot be attached to an earlier state. Escape cancels
  before upload, and stalled readback expires after 15 seconds. One capture is
  allowed at a time; maximum dimensions are 4096×4096 and encoded size is 8 MiB.
  An upload acknowledgement is not a disk checkpoint: save normally to persist.
- F4 opens a note anchored to the current issued snapshot. It starts private; Tab makes it
  visible to everyone who observes the actor. Enter saves it. F4 also opens
  note editing from Places or History. M stays part of a note or rename draft.
- F5 lists the places the character knows and where each name came from. A
  number key picks one, then type its new name and press Enter.
- F8 resumes and F9 cancels paused or ongoing work, when the server offers
  either; the status line says when it does.
- Number keys 1 to 9, then 0, take the pack's first ten actions in order.
  Action buttons show available numeric shortcuts; filters do not change that
  mapping, so the pack can be played without the mouse.

Compared with the [ASCII client](../../docs/play/ascii.md), the 3D client
does not yet have the personal stats screen, the victory or death summary,
the message log, help, releasing control, running, or paging back past the
latest 40 history entries.

## Live interface

The game window opens at 1440×900, or smaller on a monitor that cannot fit
it with a taskbar and title bar, at the top of the primary monitor so no part
of the interface starts below the screen's edge.

The live interface keeps most of the window for the world. A compact framed
corner at the bottom left holds a red health globe, which shows only the
server's disclosed health with the exact value printed over it (unavailable
health reads `— / —`), beside the shared authoritative status rows for other
resource pools, conditions, attributes and objectives. The top badge
distinguishes Ready, Waiting, Working, Observing, Fallen and Disconnected; the
current prompt (status, F8 resume, F9 cancel, items to take here) sits beneath
it only while there is one.

New messages appear at the top left, up to the four most recent, and fade after
about six seconds; a new message brings them back. Fading only hides them: the
Journal keeps the retained history. The message strip does not block world
clicks.

The bottom-centre Menu button unfolds the actions: Inventory, Equipment,
Character (the existing advancement pages), Map, Places, Journal (retained
history), Screenshot and Wait, each labelled with its key. Choosing an entry
folds the menu again, except Wait, which may be pressed repeatedly. Wait
submits the existing wait action only when the controlled actor can act.
Inventory-specific bindings are listed under [Controls](#controls). Framed UI
consumes pointer input, including the spaces between menu entries, so using the
menu does not also move or attack in the world. Opening inventory eases the
camera toward the clear area beside it, keeping the player visible; closing it
returns the usual framing. This neither moves the actor nor consumes a turn.

Inventory selections follow disclosed item identities and are cleared when an
item disappears, becomes unreachable, is hidden by the filter, or the observation
switches actor, branch or stream. Filtering and selection do not send game actions.
Identification and projectile choices keep their priority prompt and original
number-key actions. Item symbols and framed stone/brass textures share bounded
procedural atlases, using disclosed models when available and category symbols
for unknown models. The bundled serif font has its [credits and license](assets/ui/NOTICE.txt).

The supplied six UI concepts guide further work. The combined map/journal and
graphical advancement choices are implemented; a full progression-tree design,
richer resource presentation and pause/accessibility settings remain unfinished.

## How it works

- Currently perceived terrain, creatures, and objects stay readable in
  darkness, with a cooler palette when the server reports no light. Explored
  terrain outside current sight uses subdued grayscale, based on the last
  sighting. Unknown terrain stays masked, even if a special sense discloses
  an actor there. Only actual illumination enables decorative lamps and
  emissive materials; the client does not change gameplay visibility.

- `portrait.rs` renders the existing displayed actor into one adaptive texture,
  capped at 768 by 1024 pixels. It shares mesh handles and animation, restores
  original render layers on close or actor changes, and includes newly prepared
  meshes without requiring another observation. The offscreen camera is inactive
  when closed. Exploration picking, following, cave cutaway, hair scheduling and
  frustum diagnostics exclude this camera. Camera fitting uses shaped bounds;
  loose hair/cloth culling envelopes remain rendered but do not shrink the figure.

- `net.rs` owns `tor_client_common::Connection` on a worker thread and builds
  requests exactly as the ASCII client does, sending the window a plain `View`
  (visible cells, aligned map memory, creatures, items, narration, HP and the
  shared status rows). The HUD shows those rows as the ASCII client does:
  attributes, hit dice, place and objective, then health, resource pools,
  gold, hunger, time, holds and combat state, including Dead and Victorious.
  Projectile choices and advancement pages also come from the worker, which
  binds each query to its reply. `model::advancement` projects bounded typed pages
  and the exact confirmation record; `progression.rs` builds graphical choices
  from those records without parsing prose. The shared reducer remains the final
  admission boundary for every preview and confirmation.
- The worker feeds every applied message to the shared
  [beat compositor](../../docs/architecture/clients.md#shared-beat-composition)
  and attaches the timeline spans each update added or retimed to its `View`.
  Messages are not paced; `playback.rs` times the presentation instead. One
  clock maps ticks to seconds (a 100-tick step takes a quarter second) and
  compresses idle stretches to at most 0.12 seconds. It never schedules a newly
  disclosed tick in the past.
  - **Steps:** a disclosed step walks its body from the previous cell to the new
    one over the step's span, so chained steps and travel are one steady walk.
    Another actor's step ends where its next disclosed activity starts.
  - **Combat:** strikes, hurts and deaths wait for their tick, starting early by
    the move's impact lead so the blow lands on the strike tick.
  - **Missiles:** a disclosed missile or ray flies straight along each run of a
    segment's own cells (`model::playback::straight_runs`), at a fixed cosmetic
    speed. A stepped off-axis path is one heading, and a bounce starts a new
    run. A hidden gap is not drawn: it only delays the next segment. The flight
    leaves at the caster's impact frame, and its target reacts when the flight
    reaches the target's disclosed cell, or at launch if that cell was not
    disclosed.
  - **Snaps:** goal changes without a step (resynchronization, teleport) keep
    the ordinary ease.
- Observations are in an observer frame that moves with the character. The
  window matches cell keys that appear once in consecutive views to recover the
  shift, so the world stays still and the camera glides after the player.
- Cave surfaces share their edges across cells and 8×8×8 mesh chunks. Flat
  shading and darker corners bring out the facets. The default cave has
  stratified slate, umber earth and patches of moss. Crystal clusters can
  cast teal or violet light on illuminated ground.
- Biome recipes give limestone its folded flowstone, ashlar its recessed
  carvings and basalt its ropy ridges. A disclosed face keeps the same
  decoration when the player returns. [Understone Passage](../../docs/reference/scenario-packages.md#understone-passage)
- When known rock blocks the camera's view of a currently perceived floor,
  item or creature, the shader lowers the obstructing column and caps it with
  a dark stone cross section. Remembered terrain stays dim, cool and gray, with
  its texture and shape. Most ceilings
  are omitted, but a visible ceiling edge can retain stalactites, coffers or
  hardened lava drips where it meets a disclosed wall.
- Creatures are reported by a body cell, so each is stood on the first solid
  cell beneath it. Hostile creatures get a red ring; a wound flashes the torch.

- Props (`props.rs`) share the cave's art direction: chunky, flat-faceted
  forms in one small palette (wood, leather, cloth, bone, iron, steel, bronze,
  gold). Painted mesh palettes use sRGB and convert to linear color at upload;
  overbright eye glints and material emissive energy keep their linear range.
  Sculpt occlusion multiplies decoded linear pigment, independently of its hue;
  runtime lights supply directional shade.
  A glowing accent appears only on magical or valuable things, in the
  crystals' teal, violet and amber. Models are built in code and cached:
  mace, greatsword and shorter blades, ring mail, bandage, ration, corpses
  tinted by creature, the dawn seal, copper/silver/iron tokens, the stone
  tablet, and fallbacks for every item class (potion, ring, amulet, scroll,
  spellbook, wand, gem, tool, pouch). Item recipes resolve from palette-approved
  appearance assets, with disclosed class as the fallback; names do not select models.
  The shared model cache retains live handles and reuses idle models within a
  128 MiB raw-mesh-payload budget and 1,024-key limit. Periodic pruning releases
  the least recently used idle handles; these limits do not bound live geometry,
  renderer staging or total GPU residency.
- Doors are stone doorways two cells high with an amber lamp, turned to fit
  the walls beside them; the plank leaf swings when the door opens or closes.
  Stairs up spiral around a pillar inside a teal rune ring; stairs down are a
  dark shaft ringed by stone and a cold blue rune. The equipped weapon hangs at
  the player's side, and every item on the floor carries a small glint.

- Scale follows the selected [Bold Storybook art direction](../../docs/art/3d-art-direction.md):
  stronger character presence, expressive heads, hands and feet, and deliberate
  family silhouettes. Cells retain their movement and support meaning.
- Creatures (`creatures.rs`) are cached jointed figures with sculpted connected
  masses, thin draped garments, flowing feather clumps and inset expressive eyes.
  Painted patterns preserve individual variation, including quagga stripes.
  Seven body plans cover the scenarios: bipeds (the
  player, sentinels, arcanists and mages, the ruin scout, stone guardian,
  hobgoblin, zombie, vampire and yeti), a bird (emu), quadrupeds (quagga,
  black unicorn), the centaur, a serpent (snake) and floaters (ember wisp,
  ice monster). Gameplay recipes come from disclosed asset IDs and their
  supported parents. The player holds the disclosed equipped weapon.
  Biped dimensions and limb shapes resolve once in `creatures/anatomy.rs` and
  feed mesh generation, joint placement, garment fitting and support motion.
  Slender and sturdy organic builds link shoulder, waist, hip and muscle shape;
  average bodies, vertical bone lengths and terminal sizes remain the anchors.
  Guardian and Yeti retain their separate mass recipes. These fitting rules are
  foundations for equipment composition. The offline wardrobe swaps fitted
  clothing and plate, including garment-owned necklines, tunic and peplum cuts,
  pigments and trim. Outer peplums attach to the selected torso shell's resolved waist
  section and fit over the transformed tunic surface,
  accounting for folds and thickness while retaining the fitted waist.
  Reusable surface-fitted baldrics have open buckle hardware. Closed front,
  back, shoulder and waist patches follow the combined tunic/outer-garment
  support and clear plate, tabard and heraldry. Female cuts retain
  their shaped neckline and fitted figure across mob bodies; zombie decay survives outfit changes.
  Torso ornaments, sewn edging, collar/gorget colors and hip pouches follow the selected outfit;
  native harnesses, jewelry and sashes no longer reappear on replacement clothes.
  The Ranger recipe supplies its own pouch across wearer families.
  Sequential outfit replacements preserve body identity and reuse unchanged
  head/hair assets; selecting Native restores the original clothing and key.
  Shared tubes sample their cubic paths by model-space error and radius,
  preserving authored knots and paint spacing instead of applying eight
  subdivisions to every smoothed segment. Tiny rings avoid unnecessary side
  doubling while keeping the authored minimum and existing maximum.
  Closed organic arms and legs use radius-aware surface-net sampling with
  constrained projection and bounded conforming refinement. Fitted shells and
  painted cut edges retain their authored sampling. Rounded cloth gathers share
  their source field with fitting, including the sleeve's underside mass.
  Limb bounds include offset muscles and smooth-union growth before padding.
  Upper-arm recipes resolve their narrower clavicle and elbow features on a
  finer initial grid. A 0.75 mm local field-error allowance is checked against
  independent one-millimeter physical-distance and silhouette requirements.
  Scalar field queries and analytic value/gradient queries share primitive
  expressions and ordered field composition. Projection and refinement normally
  obtain both values in one traversal; scalar-only queries omit derivative work.
  A rejected projected surface gets one symmetric-difference retry on the same
  grid before falling back to fine sampling, preserving the density at hard seams.
  Sculpted vertex normals retain their existing normal calculation.
  Live creature and found-corpse recipes prepare on a background worker,
  including fitting, loose hair and the articulated rig. A shared egg-shaped
  stand-in remains visible and selectable while preparation runs; movement,
  input and disclosed state continue updating. Completed results replace only
  the stand-in, preserving the actor's current animation and position. Obsolete
  results are discarded after disappearance or appearance replacement. The
  player loads first, then on-screen creatures, nearest first in each group.
  At most one completed rig is installed per update. With `parallel_models=on`,
  pools with three or more asynchronous compute threads can prepare two live models at
  once. The second worker drops its cache when the queue drains. The tablet
  profile and smaller pools retain one worker. Each worker keeps its own
  mesh IDs and detail cache together through installation. Within the existing
  cache bounds each worker favors recently used shared equine parts up to a quarter
  of the idle byte and key budgets. During parallel loading the two workers
  exchange frequent mesh recipes through a temporary pool capped at 256 keys
  and 32 MiB of mesh data. The pool is released after palette prewarming.
  For rigid batches the renderer shares a mesh only when every source part
  has the same recipe and slot in the same order. Joint entities, poses and
  picking bounds remain separate for every wearer.
  Unique deformation meshes move directly
  to the prepared rig, while cached sources remain available for reuse. A failed job
  retains its egg and reports an error. Offline art reviews and the model
  workload retain synchronous construction for deterministic evidence. Frame
  timing waits for all live models to finish and settle; eggs and failed jobs
  cannot qualify a finished-model crowd measurement.
  Independent shape, silhouette, topology and volume checks cover the sampler;
  its conservative fine-grid fallback remains available for unresolved curvature.
  Cached contact and hair sources retain CPU coordinates once; warm fitting
  reads them without publishing spurious mesh modifications to the renderer.
  A resolved head component names headwear, neck adornments, earrings and neck
  coverage. The same values drive its cache identity and mesh construction, so
  a new outfit cannot inherit an earlier outfit's choker or collar.
  Mage and RedMage join the swappable humanoids. Replacement outfits remove
  native robes, sash knots and sleeve bells; Native restores them. Casting
  identity remains independent of the worn outfit.
  Bipeds and centaur riders share organic upper-arm, sleeve and forearm
  surfaces. Rider build changes arm volume and shoulder spacing while preserving
  reach; shoulder caps move with the arm instead of remaining on the torso.
  Yeti body masses use a shared surface-coat component: continuous underfur
  with staggered, closed clumps combed along the body curve. Torso, hip and limb
  recipes supply dimensions and flow; shins carry fur instead of generic boot shafts.
  Shared shoulder armor uses a hollow faceted crown and an overlapping lower
  plate, fitted over the resolved arm rather than scaled from build alone.
  Modeling follows the [Bold Storybook definition](../../docs/art/3d-art-direction.md#proportions-bold-storybook):
  compact lengths, large anatomical heads and substantial hands/feet, adult faces,
  lean female bodies with moderate hips and tapered thighs, and alluring
  adult female clothing and accessories. Shared female pelvic breadth places
  the leg roots independently of thigh muscle volume; leg and garment generation
  use the same tapered shape across builds. Existing geometry still needs review
  against that definition across front, side, rear and action silhouettes.
  General gameplay worn-equipment integration and data-driven creature
  authoring remain future work.
- The Rogue bestiary: every monster in `scenarios/rogue-exploration` has a
  recipe of its own, drawn from the maintainer's concept sheets in
  [`docs/art/rogue-concepts`](../../docs/art/rogue-concepts/README.md). The orc,
  troll, leprechaun, nymph, medusa, phantom and wraith are dressed on the
  shared humanoid body, as women and men; the medusa's hair is a crown of
  weaving serpents and the phantom is drawn translucent as its normal look.
  The bat and kestrel are always drawn on the wing, beating membrane or
  feathered wings, and never plant feet. Kestrel and Griffin share
  closed feather vanes with tapered points, a narrow central ridge and thickness
  proportional to their width. Staggered short feather rows cover the wing arms
  and overlap the long flight feathers. Griffin, Dragon, Aquator and Xeroc
  retain four supporting legs. Jabberwock rears above bent hind legs with
  free grasping forelimbs, a connected chest and a counterbalancing tail.
  Support and grasp roles are explicit in the rig, so another reared creature
  can reuse support handling without inheriting a quadruped's planted hands.
  Profiled segments with rounded flesh terminations and claw palms supply
  reusable limb volumes. Xeroc's
  disclosed true form has a large articulated maw and thick overlapping shell
  plates; both jaws share an oriented fang-row component. Plates seat on the
  supporting convex body, with their own closed backs and thickness. Species
  recipes retain their proportions and placement choices. Aquator has connected
  shoulder and haunch masses, a broad cheeked skull and seated dark eyes.
  Aquator and Xeroc share splayed supporting limb profiles and broad planar
  soles, with webbed or blunt crawling toes. Walking and local action support
  retain authored lateral as well as fore/aft foot offsets. See the
  [composition procedure](../../docs/plans/rogue-creature-models.md#composing-future-non-humanoid-monsters)
  for adding monsters with these pieces. Ice Monster refinement is deferred
  while its character-sheet direction is reconsidered.
  The Emu uses a compact shared ground-bird stance, substantial hocks and
  tapered shanks, broad three-toed feet, a breast-rooted throat and a larger
  anatomical skull. Its mesh and support solver resolve the same landmarks.
  Both snakes have broad sculpted skulls, separate hinged lower jaws and paired
  fangs that fold inside the closed mouth. Jaw, tongue and head-floor placement
  share anatomy dimensions, including the head's support when fallen sideways.
  The Venus flytrap is rooted, swaying on a two-jointed
  stem supporting deep cupped trap lobes, staggered cilia and a broad fleshy
  leaf rosette. Rosette and stalk growths share a closed leaf blade whose
  breadth, arch, droop and rim color belong to the recipe. The rattlesnake rests in an extended S with its head and rattle raised,
  its rattle buzzing. A disguised xeroc remains the item the server discloses.
- Smooth equine bodies project a coarser grid onto the same sculpt and refine
  curves locally. Quagga retains dense sampling to resolve the coat stripes.
- Quagga, Unicorn and Centaur share compact equine support dimensions: shorter
  cannons, distinct fore-knee and hind-hock landmarks, and a standing height
  derived from their broad planar hoof soles. Ribcage and haunch masses balance
  those shorter supports. A shared closed hoof wedge has a defined heel and
  sloped toe. Horse and Unicorn muzzles join their nasal bridge and lower jaw
  in one sculpt, with the muzzle pigment applied to the surface. Centaur side-fall
  body height and arm support follow the barrel width rather than a fixed offset.
- Griffin has a larger anatomical skull beneath its raised crest, a sculpted
  feathered neck with surface-fitted groups, connected eagle shoulders and
  shorter bent supports above broad talons. Lion haunches, hocks and paws remain
  distinct. Griffin and Kestrel share closed ridged hooked mandibles, with each
  recipe choosing their size and pigment.
- Bat and Dragon wings share closed tensioned skin with curved scalloped edges,
  shallow inter-finger camber and a sealed thick perimeter. Explicit outward
  facing keeps the same pigments outside both mirrored wings. Aquator toe webs
  reuse the membrane fan at foot scale; Bat wing supports are more substantial.
- Dragon uses shorter bent supports, connected shoulder/haunch masses, broad
  four-toed claw feet, a larger anatomical skull and a sculpted neck. Dragon and
  Jabberwock share rendered head/jaw dimensions so the lower jaw and hinge stay
  correlated with the skull; both reuse the substantial claw-foot construction.
- Worn boots share a shaped leather upper and layered welt/outsole. Heeled
  choices add a real raised arch and tapered block heel, with heel and forefoot
  on the common sole plane. Flat choices retain a planted midsole. The same
  outfit-controlled last supplies robe contact bounds; bare, stone and furry
  foot recipes remain separate.
- Shoulder cloaks share a connected two-sided sheet with a closed, thick perimeter,
  gathered upper-back attachment and separate exterior/lining pigments. Clean and
  torn hems use the same construction. Native Vampire and Wraith cloaks and Ranger
  and Courtier replacements fit the resolved wearer; each cloak owns its moving
  mesh while reusing the material. Upper rows stay attached as the lower cloth
  follows the existing eased travel/turn swing. This is bounded procedural drape,
  without general cloth collision or simulation.
- Idles: at rest everyone breathes, shifts weight and looks about, with a
  fidget of their own every few seconds: the hero checks the blade, casters
  study a raised palm, sentinels settle the shield, the scout flips the dagger,
  the hobgoblin cocks its head at a sound, the zombie sways, the yeti beats its chest,
  the emu pecks, horses graze and stamp, the snake rears to taste the air. The
  orc cracks its knuckles, the troll scratches its scalp, the leprechaun flips
  a coin, the nymph opens a welcoming hand, the medusa flexes her claws, the
  wraith reaches, the dragon snorts, the griffin preens and the xeroc gapes.
- Animation: walk cycles paced to the distance moved use separate support and
  swing paths. A zombie drags a leg, a guardian or yeti lumbers, the emu stabilizes
  its head, horses change from a four-beat walk to diagonal trot, the snake
  travels on a wave, floaters bob with orbiting
  motes), turning to face movement and targets. The server's combat events
  pick the move for each ability by name: a strike with wind-up and
  follow-through, a heavy overhead smash with a shockwave (Rattling Blow), a
  cast that launches a bolt in the spell's element (Spark Lance), a hex of
  drifting violet motes (Falter), and a guard or ward with rising rings (Brace
  for Impact, Shell). Rogue signature abilities have their own motions: the
  dragon's breath pours from its open jaw, the medusa's confusing gaze kindles
  her eyes as her serpents rear, the aquator sweeps its tendrils to corrode,
  the wraith drains, a xeroc lunges from ambush and the rattlesnake's bite
  carries venom. Targets flinch when hit and sidestep a miss, timed to
  the blow landing; beasts rear and stamp or peck, the centaur thrusts.
- Faces and torsos are sculpted (`src/sdf.rs`): signed-distance shapes for cranium, jaw,
  cheekbones, brow, nose, lips, chin and ears blend into one surface, with
  carved eye sockets, meshed by surface nets per individual. Narrow mouth
  contours follow the actual face surface as separate fitted accents so their
  edges remain legible below the face mesh's sampling scale.
  Adult female eyes share an almond opening and socket-fitted globe; iris and
  pupil surfaces clip to that opening, and continuous lids carry a visible upper
  lash line. Ordinary pupils are round, while Medusa retains her slit. Glow
  changes only the iris material. Lower-lid rims and adult cheek/jaw planes still
  need style work.
- Lighting follows the art direction: a dominant shadow-casting warm key,
  weaker cool fill and rim, contact shading, and localized magical accents.
  Matte cloth, satin leather and metal have distinct material responses.
- Variety: every individual is rolled from the server's opaque shared
  appearance seed, independent of observer or interaction target. Corpses retain
  the captured creature recipe and seed across reloads. Live player appearance
  uses the same rule; player-selected traits await server-owned storage in
  [the presentation plan](../../docs/plans/presentation.md). People are
  women and men, of slender, average or sturdy build, with one of five skin
  tones, sculpted hair (men swept, cropped, tousled, slicked or tied back,
  some bearded; women long, ponytail, bun, braid or bob) in six colours and
  varied eye colour, their own clothing shades and, for casters and scouts,
  hood up or down. Adult women use a defined waist, balanced bust, moderate hips,
  naturally tapered athletic thighs and clear knees, with alluring fitted
  garments and shaped fantasy armor appropriate to each role.
  Sentinels bear one of four emblems (sun, star, crescent
  or flame) on tabard and shield. Helmeted sentinels show a braid; hooded casters show
  locks framing the face. Beasts vary in coat, stripes, bands, fur or stone,
  and size.
- Antics: after a minute with no keyboard or mouse input, everyone at rest
  starts to amuse themselves: the hero dances a jig or stretches and yawns,
  casters twirl the staff or float cross-legged, sentinels march and salute
  or polish the shield, the scout juggles the dagger or tiptoes, the guardian
  does the robot, the zombie's head falls off (it catches it), the vampire
  pirouettes, the emu and the quagga race in circles, horses rear and buck,
  the snake coils into a bouncing spring, wisps loop the loop. The leprechaun
  jigs or spins nearly out of sight, the nymph dances, the medusa sways like a
  snake charmer, the dead rise and drift or loom, fliers loop and roll, the
  dragon and griffin rear beating their wings, the jabberwock jabbers, the
  aquator hops, the xeroc spins on its shell and the flytrap dances or snaps
  at flies only it can see.
- Death: a creature seen to die collapses onto its back, limbs limp, head
  lolled (beasts on their side, legs slack); its glow fades to embers and any
  light it carried goes out. Soft regions stop active breathing while retaining
  passive motion and settling; revival restores their breathing. Its body stays as its corpse,
  turned to lie along open ground. Corpses found later are the creature's own
  model in that pose. With the same disclosed appearance and cell, a corpse keeps its rig and
  pose between views. Newly identified remains adopt their disclosed creature recipe.
- Form: solid model parts bake how closely their surfaces crowd each other into
  the vertex alpha, as three minus the remaining light, and brighten raised
  edges. The model shader darkens collars, belts and folds by it. It weighs a
  figure's light by a painter's key that follows the camera, up and to the left:
  warm on lit planes, violet in shadow, red through shaded skin. A dark contour
  parts overlapping limbs on the lit side and a thin cool edge does so on the
  other. Pigments keep part of their own color under the torch, and the
  brightest light rolls off before it clips. Metal takes light as it comes.
  Rock keeps its own palette.
- Light: each current cell carries server-owned illumination. Lit cells get
  warm room fill and decorative glow. Dark body awareness stays readable as
  muted unlit geometry; point lights and emissive accents are suppressed there.
  Remembered terrain stays dim. Shared map hydration restores terrain after
  reconnecting, without inventing live actors, item targets or door controls.
  The player's warm fill is artistic lighting, not a simulated portable torch.
- An intervening wall shows a solid cross section near the floor. Turning the
  camera restores the full wall when it clears the sightline. The character's
  current view determines which cells can open the cutaway.
- Overlay map: Tab shows or hides a see-through map of the character's level
  centred on the screen, turning with the camera so the camera's heading is
  always up (an N marker on the rim points north). It shows seen and (dimmer)
  remembered floor and walls, doors, stairs up and down, items, creatures
  (hostile in red) and a wedge for the camera's heading. It starts hidden,
  does not block clicks on the world, and is covered while the inventory or a
  full screen is open without forgetting the choice.

## Not done

The implemented advancement, ability, retained-history and note interfaces do
not yet provide full ASCII-client parity; see the remaining screen/action limits
under [Controls](#controls). Choosing a quantity when taking or dropping part of
a stack also remains unfinished (the whole stack moves). The interface polish
and pause/accessibility work described above remain separate from those current
capabilities. The independent verification gate covers the retained prototype
scope, not a completed redesign or performance target.

The scene draws one representative rig per disclosed actor target. Repeated
body cells and portal images do not create additional rigs. Mouse selection
uses transformed model bounds and finite, disclosed floor surfaces; it does
not retain procedural triangle data on the CPU for exact mesh picking.

Known ability IDs select motion recipes; unfamiliar techniques use a neutral
gesture. Display captions do not choose combat effects. A hurt reaction needs
a disclosed HP decrease or worsening injury between comparable views. An
applied status effect alone does not make its target flinch; damage that stays
within another actor's disclosed injury band may have no flinch.


The original blue `princess` dress remains available. `royal-princess` selects
the purple and gold reference gown: a low sweetheart bodice, detached sleeve
swags, lavender lining, two thigh openings around a central panel, and a jeweled
crown. On male figures it selects the courtier outfit. For the female review use
`--women --family Warrior,orc,nymph --outfit royal-princess`.

`royal-bride` and `royal-groom` add the paired wedding reference recipes.
The bride combines an ivory sweetheart corset, detached gathered sheer sleeves,
lilac skirt layers, a front opening and rear train, sapphire jewelry and a long
bordered veil. Male browsing substitutes the groom; exact bride requests reject
that substitution. The groom has a navy coat, exposed lion cuirass, epaulettes,
crossed waist belts, a sheathed ceremonial sword and an embroidered lined cloak.
Run [the royal wedding review](review-scripts/royal-wedding.json) through the
scene-script renderer for front and back views. A scripted
`{"type":"death"}` event (tick 1 or later) starts the real fall animation,
stops translation and cancels the current action without rebuilding clothing;
subsequent captures can inspect fall and settled-corpse composition.

The wedding pieces use the same body-fitted torso and limb supports as existing
outfits. Veils and regalia are separate optional recipe slots; an equipment helm
removes the veil, and replacement body armor removes regalia. Gathered sleeves
emit one sheer surface per arm joint. The veil's attachment follows the head,
and the sheet, edging and ornaments blend across the head, torso and train.
During death animations the train uses an animated support pose against a flat
plane at the actor's feet. It does not simulate cloth or follow uneven terrain.
These preview outfits do not add new server inventory items.

Gathered sleeve puffs can expose a contrasting lining between raised fabric strips.
The Bard uses red strips over cream lining on both body cuts, with female bell
sleeves and the separate male short-sleeve cut. Plain puffs remain available.

Brocade uses fitted thread curves on torso garments and skirts. Torso stitches
stop at neckline openings, bare shoulders, cropped hems, and native skin patches.
Fine motifs remain independent of the body mesh shading resolution.

Bell sleeves use a hollow cloth shell with a visible inner lining and thin hem.
Their folds grow toward the wrist, preserving the shared forearm fit; fitted
bracers retain their separate construction.

Belt pouches fit the combined waist and pelvic surface, including outer torso
layers. Their curved backs, rounded fronts and belt loops share that fit across
wearers instead of relying on a fixed depth.

Sleeve compression folds follow the inner elbow and taper at their ends, leaving
the outside of the joint smooth. The upper and lower cloth retain their eased,
overlapping supports while bending.

Fitted torso belts and buckles follow the torso during breathing and action poses,
so that a moving waist cannot pass through a band held on the separate hip joint.
Caster belts continue to share the dedicated robe attachment.


### Sylvan Duelist

`sylvan-duelist` adds the green-and-gold forest outfit alongside both princess
presets. Female wearers have two embroidered shoulder-to-waist panels, an open
center and torso sides, dark trousers, tall boots and leaf-pointed green cloth.
Detached upper-arm drapes replace the bell cuffs and rear cloak, over fitted dark
bracers. A green, gold-bound pointed waistpiece replaces the crossed leather belts.
Male wearers use the separate Ranger recipe. Review with
`--women --family Warrior,Mage,orc --outfit sylvan-duelist`; add `--jump` and
`--capture-every 0.5` for motion captures.

The reusable `Straps::Panels` cut resolves its width and path from the bust apex,
bust width, shoulder breadth and waist. Coverage, embroidery clipping and edge
binding share that cut; the renderer does not branch on the outfit name.
The detached sleeve uses one support-fitted seam and a shared cloth/trim grid;
its long tail follows the upper-arm joint, not a separate cloth simulation.
The pointed waist band resolves each height against actual torso support, so
its authored front dip and width are independent of body proportions.


For fixed-step offline wardrobe reviews, add `--review-step-hz 50` to a
`--lineups` command. Each rendered update advances presentation by 20 ms;
screenshot readbacks hold the pose. Rates 20-240 Hz are supported. Wall-clock
watchdogs still run normally. This is a clock option for existing lineups, not
the proposed scene-script runner or a guarantee of identical pixels.
