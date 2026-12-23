# 3D client performance and art review

The largest demonstrated steady-state win came from publishing fewer deformed meshes. The biggest remaining risk is the delay between starting a scene and seeing smooth motion. Optimize those separately. A cache that reduces startup work can leave steady frame time unchanged.

## What the measurements support

The historical measurements below are Windows RTX 2060 DX12 optimized development observations at different commits. The crowd runs used a local server, the same saved scene, view distance 34 and 101 visible actors. Compare within a row only. The offline captures run the actual renderer on a scripted clock. They measure work and geometry independent of real-time presentation.

| Investigation | Evidence | Decision |
|---|---|---|
| Distant idle hip panels, Full, eight seconds, same executable | Pacing off, 278 frames at 28.45 / 32.38 / 41.76 ms p50 / p95 / max. On, 394 at 19.99 / 24.00 / 43.04 ms. Extracted mesh payload fell from 12.18 to 5.11 MB per frame. | Keep the early exits for movement, actions, nearby actors and portraits. Measure bytes per frame before optimizing vertex math. Worst frame time still deserves attention. |
| Cold sculpting, 93cadfb5 to ce1ee0b1 | Reuse rose from 246 to 318 of 602 surfaces. Aggregate model work fell from 28.82 s to 20.73 and 21.96 s in two runs. Full p95 was 16.72, 16.89 and 17.34 ms respectively. | Reuse unpainted shape data and apply pigments per appearance. Separate aggregate work from elapsed time to control. |
| Equipment swaps, 37e976cc to 34e81467 | A shirt, boots, gloves and shirt-change sequence fell from 45 to 28 profiled builds. All four captured PNG hashes matched. | Key a part by its actual dependencies. Changing footwear can reuse the torso. A shirt changes the support for armor and straps. |
| Terrain, 96968067 to d9fcbb71 | Three initial construction samples per version. Median / p95 / max fell from 32.12 / 32.17 / 32.17 to 27.80 / 28.60 / 28.60 ms. | Retain shared neighborhood and face lighting samples. Also measure moving chunk boundaries where broader invalidation costs work. |
| Jump at 160fd763 | After the initial hold, 360 renderer intervals had 17.42 / 23.66 / 47.48 ms p50 / p95 / max. Two exceeded 33.33 ms, including the final sample. The hold itself took 473 ms. | The first pose is visible before motion advances. A hitch remains possible. Renderer cleanup intervals cannot tell how many frames the compositor discarded. |
| High-back cloaks, d9233fc5 to d57f73c3 | Two native replays through tick 93 at 50 Hz, shirt with leather and plate with cope. Each previously had 96 contact solves on each of two layers. Each now has one moving panel and zero solves. The shared arm surface had 52,848 and 28,320 triangles respectively. | Eliminate the unnecessary shoulder contact problem geometrically. The fabric still needs deformation, normals and uploads. No FPS extrapolation from solver counts. |

### Local feather geometry sampling

Unstriped vanes now use profile-knot sampling with a bounded silhouette error
instead of a fixed 32 longitudinal intervals. Striped feathers retain their
original uniform sampling. Larger vanes keep the old recipe if the error
budget would increase mesh complexity. In matched Linux optimized-development
cold model captures, the actual generated creature triangle counts changed as
follows (the same seed, body variant, and script on each side):

| Model | Before | After |
|---|---:|---:|
| Griffin | 148,384 | 142,024 |
| Kestrel | 36,532 | 33,412 |
| Emu | 129,004 | 127,912 |

These are source mesh counts, not distance-dependent GPU or frame-time
measurements. The Kestrel's barred primary meshes have unchanged corner
counts. The native tests check unstriped vane topology, emitted cross-sections,
profile error, and the preserved uniform sampling of stripes. Local visual
review uses the same Griffin roar, Kestrel talon strike and Emu peck scripts.
For reproducible counts, enable `TOR_3D_PROFILE_BUILD=1` and sum the generated
creature `3d_mesh_finish` corner counts (three corners per triangle); do not
treat the diagnostic timings as an Android or frame-rate benchmark.

### Local animal eye geometry

Non-emissive animal eyes use one continuous satin globe per socket, with
sample rings placed at the pupil and iris pigment boundaries. The former
four overlapping lobes generated 1,344 triangles per pair, including 1,008
satin triangles. The finished Snake and Rattlesnake skull tests verify 672
satin triangles per pair, separate from the chitin skull and matte brow.
The smaller source mesh preserves the pupil's silhouette and avoids protruding
pupil and catchlight geometry. Emissive eyes retain their distinct glow
material.

Matched local scripted scenes cover the bright and dark irises, side and
front views, and animation. The scripted renderer does not enable the
gameplay mesh-detail selector. The snake eye pair is below the compact rigid
clustering threshold of 768 triangles; these counts do not measure draw calls,
runtime level selection, or frame rate.

## Priorities

1. **Trace presentation and startup independently.** Correlate frame IDs across simulation, extraction, GPU submission and Windows presentation events. Compare the jump in a running session with a cold lineup. Capture the first controllable frame, first advancing pose, p95 and p99 intervals, longest consecutive run above budget, and actual presented and discarded frames. Keep the fixed pose script as a repeatable geometry check. Investigate first-use pipeline work and asset publication before extending startup holds.
2. **Compare animated crowds with the same number of visible garments.** High-back cloaks now use a static mesh and a small joint palette. Measure joint staging, propagation and GPU work alongside mesh uploads. Test moving and idle cost separately before extending this to native capes or fitted skirts. A simpler fallback is a lower resolution grid selected by projected size with hysteresis. Keep attachment rows and the torn edge.
3. **Separate shape, fit and finish.** Reuse deterministic anatomical landmarks and unpainted surfaces across wardrobes. Resolve visible layers before mesh generation. Suppress a covered duplicate harness, retain visible side straps, and keep hidden support where a neighboring part still needs it. Do not drop an entire shirt because a chest plate covers its center. Test restore after removal, body extremes and mirrored poses. Keep material grain in local coordinates. Use tapered folds, seam geometry and lining contrast to distinguish fabrics. Fine embroidery needs more detail than vertex color on a sparse grid can carry. Use the cope as a reference for placing detail on the existing surface before increasing tessellation.
4. **Budget terrain by visibility and motion.** Keep topology and silhouettes deterministic across chunk boundaries. Cache static material variation by world position and biome. Schedule distant decoration after nearby floors and walls, then measure movement through a seam, a light change, a door opening and pickup removal. Track remeshed chunks, peak resident bytes, upload size and p95 alongside screenshots. Reuse masonry edge profiles and vary wear, dampness and deposits by location. Keep contact edges and steps legible at tablet resolution.
5. **Extend the Android measurements.** The [Android measurement guide](../../crates/client-3d/android/README.md#measuring-uneven-frame-delivery) includes a SurfaceFlinger sampler and matched Fire HD 10 debug runs. Those runs measured completed presentations, not release performance or the cost of embedded versus PC-hosted play. The default Low profile starts at half linear resolution with adaptive scaling, no bloom, ambient occlusion or shadows, and simplified rock shading. Use the same save, camera, route and action sequence. Record device, SoC, OS, graphics backend, refresh rate, effective render resolution, memory and temperature. Compare a cold run with at least ten minutes of repeated movement. Use Android FrameTimeline and GPU counters where available. Lock scale for CPU vs fill-rate experiments, then restore adaptive scaling. Compare serial and parallel scheduling on the device. Preserve text resolution and close facial detail. Treat 16.67 and 33.33 ms as candidate budgets for 60 and 30 Hz. Windows Low cannot establish either on Android.

## Cloak construction and limitations

The nine named drapes use one lined grid gathered between two rear pins. The fitted torso supplies a rear envelope at spawn. A common eased swing releases the hem. The legacy wrapped fixture still exercises the contact solver in tests. The travel cloak and native wardrobe capes remain distinct. The hooded item retains its raised hood on compatible heads. The short back panel, colored bands and modeled folds approximate the references. They do not simulate fabric collision. Expect some hair, back accessory and skirt intersections during extreme motion. Review a side view and a moving strike as well as the back silhouette.

### GPU row skinning at 5b51ee9c

The two pinned rows share one joint. The remaining 19 rows have one joint each and counter-rotate relative to the swinging pivot. The nine equipped drapes no longer enter the mutable cloak solver. The two-sided mesh has 2,058 vertices and 12,336 compact indices. Its raw payload was 131,688 bytes per publication. Skinning requires 156,384 bytes once plus 20 joint matrices (1,280 raw bytes) per wearer. These are layout calculations. Joint staging, alignment, idle updates and transform propagation still cost work.

In three paired Windows replays against 282ccc00, each covering 93 motion steps, the cumulative CPU interval including drapes, segments and hip garments changed from 57.99 to 53.75 ms for a rear-view cope, 57.50 to 53.20 ms for a plate and cope turn, and 26.19 to 22.95 ms for a shirt and leather turn. One run per case per build cannot establish sustained frame rate or GPU cost.

All three rear lineup PNGs across the nine styles matched at rest. The largest observed difference in the center hem position over twelve pose comparisons was 0.562 mm. The new path rotates rest normals with each row, so moving highlights can differ from the CPU surface normals. The capture reads the installed skin and transforms. The focused run passed 210 Rust and five Windows process tests. Android ARM64 compilation passed. Device timing remains open.

### Embroidered cope

The opaque cope now shares a procedurally drawn 512 × 512 textile across wearers. A full mip chain filtered in linear light costs 1,398,100 raw bytes once requested. UVs replace vertex colors on that mesh, saving 16,464 raw bytes per instance without adding triangles or draws. The blue lining samples a plain strip. Spectral wearers keep translucent vertex colors. Check first-use texture generation and shader compilation on the tablet before expanding this approach.

The rear-view process test checks gold edges in two regions above the blue hem. Both regions had zero qualifying edges with the old vertex-painted trim. The new capture had 250 and 215. The final focused Windows run passed 228 Rust tests and six process tests. Android ARM64 compiled. No release or physical tablet timing is implied.

## Engine and comparison baseline

The comparisons above held Bevy at 0.16.1. The current [3D workspace manifest](../../crates/client-3d/Cargo.toml) uses 0.20.1. Do not compare current absolute stage timings with the older measurements as if the render schedule were unchanged. Use identical scenes and settings within a comparison and check startup, presentation, memory, thermals and the visual baseline separately.

## Verification scope

At a03f74a9, 200 selected Rust tests and five native Windows process tests passed. The short mantelet over plate narrowed from 0.753 to 0.502 world units. Both longer replay cases kept a 0.184 pin span with zero solves and zero fallbacks through the strike. The Android ARM64 check compiled. No physical tablet run, release comparison or broad verification tier was performed for this checkpoint. Desktop captures emitted a Bevy sampled-texture limit warning. Include adapter limits in device qualification.

## Reproduction points

- Use the client's `--frame-stats` option and `TOR_3D_PROFILE_BUILD=1` for live diagnostics. Toggle `TOR_RENDER_PROFILE=full,pace_hips=off` against `full` on identical copies of a closed save. Render and main schedule intervals overlap.
- The [native process tests](../../crates/client-3d/scripts/test_client_process.py) contain the equipment and pose scripts. Inspect `cloth_contact.layers`, `cloaks` and `solver_fallbacks` together. An empty contact workload alone cannot prove cloth is drawn.
- For release comparisons use the [performance harness](performance.md). The historical Windows samples are not release or tablet qualification. See the Android guide for separate on-device evidence.
