# GitHub Actions usage review

The original usage review was written for the November 11, 2026 account migration. GitHub limits hosted
runner activity to work associated with the software project and also considers
whether runner burden is proportionate to its benefit. Its acceptable use policy
addresses bulk automation and inauthentic activity driven by rewards. The rules
below are this repository's conservative operating policy. GitHub determines
enforcement. [Additional Product Terms](https://docs.github.com/en/site-policy/github-terms/github-terms-for-additional-products-and-features#actions),
[Acceptable Use Policies](https://docs.github.com/en/site-policy/acceptable-use-policies/github-acceptable-use-policies).

| Workflow or jobs | Project purpose and reviewed boundary |
| --- | --- |
| Core scope and tooling | Read the checked-out source, classify the diff, check local links, and lint Python and workflow files. Prose changes can avoid application builds. |
| Rust format and lint preflight | One Ubuntu job runs the full debug Rust partition's `cargo fmt --check` and `cargo clippy` before expensive lanes start. It runs for drafts and only when the plan can change root Rust source. It is an early stop, not qualification. |
| Core dependency jobs | Scan this workspace's dependency graph for advisories, bans, licenses and sources. The advisory result is warning-only on PRs and blocking on main and explicit full runs. |
| Full profiles and Windows build/test shards | Compile and verify this project's supported OS/profile combinations when risk, a published release, or explicit dispatch calls for full coverage. Application binaries move between jobs in the same run to avoid duplicate compilation. |
| Selected Rust, Linux, Windows and release jobs | Run reviewed contracts for the changed source. Application builds and release tests depend on the selected plan. Draft PRs skip application jobs. |
| 3D compatibility | Build the repository's client and server and run one Linux debug launch-and-input smoke test with a local display and loopback server. Art review, model rendering studies and the full native verifier stay local. |
| Post-merge integration and qualification | Read this repository's GitHub PR, run and artifact metadata to qualify exact-tree reuse. Run fresh integration when reusing proof. Missing or invalid evidence falls back to fresh verification. No cross-project harvesting. |
| Manual dependency advisory scan | One read-only Ubuntu job with a ten-minute limit, checking the root workspace. The recurring trigger was removed. Dependency checks also remain in core CI, and Dependabot's dependency update configuration is separate from Actions. |

The workflow inventory is `ci.yml` and `dependency-advisories.yml`. Core CI runs
on main pushes, PR readiness and update events, explicit dispatch and published
releases. Neither workflow runs on a timer. Both cancel superseded runs and use
hosted runners with job timeouts. A full plan can admit 14 application jobs:
seven core profile jobs, two Windows binary producers, four Windows test shards,
and one 3D smoke job. They wait for one Linux lint preflight job. The longest configured individual timeout is 90 minutes.
These are limits, not measured usage. Keep the selected plan, bounded fixtures
and reusable build outputs, and use manual full
runs when they answer a concrete release or regression question. See the
[CI cost baseline](ci-cost-baseline.md) for measured hosted runs and their limits.

## Network and artifacts

- Checkout and GitHub API reads support this repository's source and qualification.
  Checkout disables persisted credentials. Workflow permissions are read-only,
  and the GitHub token is scoped to jobs that read repository or run evidence.
- Cargo, Rustup, pip and apt retrieve build and test prerequisites. Cargo-deny
  consults dependency and advisory metadata for this project's manifest. These
  contacts are inputs to project verification. The pinned cargo-deny action uses
  a digest-pinned Rust/Alpine base image, Alpine package mirrors and the
  cargo-deny GitHub release download. Its optional credential inputs are unset.
  The pinned Rust cache action uses GitHub's cache provider. Review upstream
  behavior when either pin changes.
- GitHub artifacts hold verification logs, receipts and binaries needed by this
  project. Plans and seals expire after two days, transported binaries after one
  day, and diagnostic logs after seven or fourteen days. They serve test handoff
  and investigation. Release uploads and external publishing are outside these jobs.
- Test scenarios and process fixtures exercise this project. The full suite still
  has bounded regression witnesses that invoke named benchmark binaries. They
  assert properties of the project's reports and behavior. Large comparative
  runs, long retention studies, arena searches, and worn-equipment render
  reviews stay on the developer machine. The retired diagnostic workflows must
  remain out of hosted CI.

No reviewed job implements third-party website automation, reward collection,
engagement, mining, or general-purpose compute. No job exposes a generic command
input or a long-running service. A workflow whose only observable outcome is an
external interaction or a data/render batch belongs outside Actions under this
repository's rule, even if it could be made cheap.

## Before changing or running Actions

1. Identify the source, release or repository dependency change being verified and
   the assertion the job produces. Read the current GitHub terms linked above.
2. Follow the workflow into local scripts, selected tests, build hooks, pinned
   actions and dependencies. Account for destinations, credentials, triggers,
   timeouts, maximum fan-out, artifacts and retention. Keep external access to
   necessary project dependencies and repository services. Use a local fixture
   instead of a live third-party service for behavior tests.
3. Update this review for any changed behavior. After human review, update the
   affected SHA-256 entries in `scripts/testdata/ci-usage-review.json` and run
   `python scripts/ci_usage_review.py`. The checker reports new, missing or
   changed reviewed files. It runs locally and before CI planning or a manual
   advisory scan. A failed or absent review stops core dependency and build
   admission even when scope would otherwise fall back to exhaustive CI. Do not
   refresh hashes simply to make a check pass.
4. For a new workload or higher frequency, justify its cost against the project
   benefit and use the smallest representative test. Check actual runner minutes
   and artifact growth when evaluating a hosted rollout.

The hash check detects drift in the workflow inventory, dependency configuration
and listed CI entry points. It does not inspect transitive execution or enforce
network access. Review the full diff, including changed tests and build hooks,
even if the checker passes. During migration, Actions remains disabled and
publication requires the maintainer's authorization.

## November 14 dependency refresh

The maintainer explicitly approved Ruff 0.17.3 to 0.17.4 and SQLAlchemy 2.1.6
to 2.1.8, including refreshed review hashes after the sampler consistency fix.
These patch updates retain the existing lint and bounded arena-test purposes,
package registries, runner types, permissions, triggers and artifact retention.
SQLAlchemy remains wheel-only and hash-pinned. Its strict sampler allowlist is
updated together with rejection tests for the superseded environment and history;
no compatibility fallback or test gate is relaxed. The two requirements hashes
record these reviewed inputs. Hosted CI still qualifies the final PR head.

## November 15 Linux release verification budget

PR #11 run 43697031043 exhausted the 40-minute Ubuntu release Python job
limit twice without a failed test: 659 and 681 of the same 770 selected tests
completed successfully. Build time was 332 and 329 seconds. The ordinary
room-topology acceptance witness completed in 1,552 and 1,557 seconds. The
same complete inventory passed in 2,088 seconds including build in run
43686561081, leaving too little runner-variance headroom at the former limit.

The maintainer-approved correction limits this single unsharded Ubuntu release Python job
to 60 minutes and its verifier step to 55 minutes, reserving time for setup and
evidence upload. Other job limits, all test-level action/time/output budgets,
selection, two test workers, receipt completeness, and required gates stay
unchanged. No jobs, triggers, permissions, network destinations, artifact
retention, display tests, or workload are added. The longest configured job
remains the existing 75-minute Windows release Rust owner. This is bounded
headroom for ordinary project acceptance, not permission for extra diagnostics.
The maintainer explicitly approved these two timeout changes and the matching
CI review hash update on November 15.

## November 16 diagnostic-validator ownership review

The two new model report validator test classes are ordinary pure-Python
repository correctness tests, not hosted model generation or performance work.
Reviewed their assertions, reporter imports and shared validator: synthetic rows
only, with no native process, rendering, benchmark, network or artifact producer.
Explicit class registration repairs complete-inventory planner failures while
preserving unknown-owner escalation and full verification for control changes.
No workflow commands, runners, external dependencies/destinations, permissions,
triggers, caches, retention or budgets change. Updated only the reviewed
`ci_test_contracts.py` hash after this source review. The cord correctness tests
exercise bounded geometry/animation contracts; exploratory timing, geometry
exports and parameter sweeps remain ignored/local, not new hosted workloads.

## November 16 bot process selection review

The verifier now selects `test_rogue_bot_process` for changes to
`tor-client-bot`. The process tests use a local Python extension and a
loopback server. The maintainer reviewed this selection change. It adds
no workflow triggers, runner types, network destinations, or uploads.

The maintainer also reviewed three planner registrations in
`scripts/ci_test_contracts.py`. The bot session tests exercise a real local
application. The policy and cohort summary suites use Python fixtures.
The registrations preserve the existing discovery and fallback rules.

## November 17 Luau scripting runtime dependency

The maintainer explicitly authorized scenario scripting with Luau, a
compatibility-breaking package format bump, and the runtime dependency. The new
workspace crate `tor-scripting` depends on `mlua` 0.12.2. It uses only the
`luau` and `vendored` features, so `mlua-sys` builds the pinned
`luau0-src` C++ sources through `cc` during the ordinary Cargo build.

All new crates come from crates.io under licenses already allowed by
`deny.toml`, which is unchanged:

- MIT: `mlua`, `mlua-sys`, `luau0-src`, `lua-src`, `luajit-src`, `which`,
  `redox_syscall`.
- MIT or Apache-2.0: `parking_lot`, `lock_api`, `bstr`, and the small support
  crates.

`lua-src` and `luajit-src` are optional backends. They appear in the lock file
and the all-features license graph, but they are not built.

The build script compiles bundled sources only. It downloads nothing at build
time and reaches no network destination beyond the existing crates.io registry.
The hosted Windows (MSVC) and Ubuntu images already provide the needed C++
compilers, so no workflow step, runner type, trigger, permission, cache,
artifact or retention changes.

The added hosted cost is one C++ library compile per cold Rust build. Its tests
are bounded repository correctness tests: the sandbox, budgets, determinism
goldens, and scenario hook fixtures. They are not benchmarks or generated
workloads. No reviewed hash changes for this dependency.

## November 18 Ruff dependency refresh

The maintainer authorized handling the current Dependabot dependency updates,
including fixes and publication, with merging conditional on passing CI. PR #24
updates only the pinned Ruff package from 0.17.4 to 0.17.5. Reviewed the actual
requirements diff, the repository's Ruff configuration, the lint job and its
installation command against the current GitHub terms linked above. Ruff still
checks only this repository's Python tooling with the same non-preview bug-finding
rules; no autofix, new workload or external interaction is enabled. Installation
uses the existing pip package registry, and actionlint remains unchanged.

The existing Ubuntu lint job, ten-minute timeout, read-only permissions,
checkout behavior, workflow triggers, application gates, runner fan-out and
artifact retention are unchanged. The original PR run already passed the
repository tooling lint job; admission stopped because the reviewed requirements
hash had not yet been updated. This review records the new requirements input,
not a gate exception. Required hosted CI must still qualify the final head.

## November 19 outcome-script test registration

Scripted outcomes register one planner owner in `scripts/ci_test_contracts.py`:
`test_outcome_scripts` (class `OutcomeScripts`). Reviewed its source: it reads
the checked-in scenario packages and the canonical outcome scripts, and writes
one generated script into a temporary directory. It starts no process, server,
renderer or benchmark, reaches no network destination and produces no
artifact. No workflow commands, runners, triggers, permissions, dependencies,
caches, retention or budgets change. Updated only the reviewed
`ci_test_contracts.py` hash after this source review.

## November 21 peaceful menagerie test registration

The peaceful viewing hall registers two planner owners in
`scripts/ci_test_contracts.py`: `test_peaceful_menagerie` (class
`PeacefulMenagerie`) and `test_peaceful_menagerie_process` (class
`PeacefulMenagerieProcesses`). Reviewed their sources:

- `test_peaceful_menagerie` reads the checked-in `peaceful-menagerie` and
  `rogue-exploration` TOML, and starts nothing.
- The process owner uses the shared process harness to launch the ordinary
  `tor-server` and `tor-client-headless` on loopback, and sends 30 waits. It is
  an ordinary short process test, like the other package process owners.

Neither reaches a network destination or produces a retained artifact. No
workflow commands, runners, triggers, permissions, dependencies, caches,
retention or budgets change. Updated only the reviewed `ci_test_contracts.py`
hash after this source review.

## December 23 Sunken Wilds test registration

The Sunken Wilds register one planner owner in `scripts/ci_test_contracts.py`:
`test_sunken_wilds` (class `SunkenWilds`). Reviewed its source: it reads the
checked-in `sunken-wilds` package and its Luau script, and imports
`scripts/generate_sunken_wilds.py`, which writes the generated package files
into a temporary directory for comparison. It starts no process, server,
renderer or benchmark, reaches no network destination and produces no
artifact. The scenario's server behaviour is owned by the existing Rust
integration binary. No workflow commands, runners, triggers, permissions,
dependencies, caches, retention or budgets change. Updated only the reviewed
`ci_test_contracts.py` hash after this source review, with the maintainer's
approval.

## Python SDK and bot launch selection

Changes to the five reviewed Python SDK modules select the tests of the
package's consumers. The evaluator follows ordinary imports as well as the
cohort runner's file copies and the process fixtures that launch the bot.
Replaying PR #35 selected the Linux debug build, Linux and Windows debug
Python tests, and one Linux release Python test. Unknown SDK files and
unexplained runtime references still require exhaustive verification.
This review changes test selection within existing jobs and budgets.

## November 21 skipped matrix names in selected post-merge reuse

PR #42 qualified the exact tree in selected CI. Main still ran fresh
selected verification because the Jobs API returned two distinct
skipped full-matrix jobs with the same display template and added
grouping parentheses to its expression. The evidence check confused
that representation with a malformed or duplicate active role.

This change accepts only the observed grouped spelling of that known
skipped template. It requires the exact number of completed skipped
records and distinct positive job IDs. Active jobs still require
exact canonical names and conclusions; run, head, attempt, tested tree,
receipt, toolchain and artifact verification remain unchanged. Missing,
extra, unfamiliar, promoted or unproven records continue to fall back
to fresh CI. Main still runs its fresh integration checks for eligible
proofs. No workflow trigger, shell command, action, permission, runner,
dependency, network destination, artifact, retention or test workload
is added or changed. This restores the existing exact-tree reuse path
instead of repeating the selected matrix when the proof is valid.

Reviewed against the current Actions terms, actual PR #42 job metadata
and qualification evidence, and the unchanged Actions runner and
transport paths. Refresh only the selected contract resolver's reviewed
source hash. Unit and transport regressions exercise the observed
placeholder and reject missing, duplicate, promoted or foreign rows.

## November 25 retained plan byte budget

PR #69 qualified on Linux and Windows, but main run 45522920374 could not
read its 2,153,018-byte retained plan before the smoke tests. Compact JSON
fits the same plan in 1,941,728 bytes without changing any test identity
or qualification digest. The producer now checks that compact encoding
against the existing reader limit before choosing retained coverage. If
it still does not fit, the ordinary fresh verification plan remains enabled.

This does not add jobs, triggers, permissions, network destinations, artifact
retention or test workloads. It keeps the existing external evidence limits
and both post-merge readers, and avoids an unusable retained plan rather than
treating missing smoke evidence as success.

## December 2 cargo-deny action update

Dependabot PR #145 updates the pinned action in both dependency workflows.
The upstream wrapper diff changes only the cargo-deny release selected by
its Dockerfile, from 0.22.0 to 0.22.2. The base image, entrypoint, inputs,
release destination, commands, permissions, triggers, runner types,
timeouts and artifacts are unchanged. The embedded patch releases correct
scoped advisory emission when several crate versions are present, exit
status across output formats, workspace dependency accounting for source
replacement, and malformed package-spec handling. They add a diagnostic for
ignored advisories with a compatible patched release; this candidate does
not set a new override or change the existing explicit direct and transitive
unmaintained advisory coverage. The manual check remains advisory-only.
See the upstream [0.22.1](https://github.com/EmbarkStudios/cargo-deny/releases/tag/0.22.1)
and [0.22.2](https://github.com/EmbarkStudios/cargo-deny/releases/tag/0.22.2) notes.


## November 25 cargo-deny action update

Both dependency workflows update the same pinned action, from 2.1.1 to
2.1.3. The wrapper inputs, base image, release download path, permissions,
destinations and check invocations are unchanged. The embedded cargo-deny
moves from 0.20.2 to 0.22.0. Its default for unmaintained advisories now
covers direct workspace dependencies only, so the policy explicitly keeps
`unmaintained = "all"` to retain transitive coverage. The 0.22.0 advisory
check reported the old `instant` exception as unused. The current workspace
uses `minifb` 0.29 and no longer locks `instant`, so the stale exception is
removed rather than masking a future reintroduction. Vulnerability, unsound,
yanked, license, ban and source checks are otherwise unchanged. See the
[upstream default change](https://github.com/EmbarkStudios/cargo-deny/pull/924).

## November 25 Python dependency refresh

Dependabot PR #75 updates Ruff to 0.17.6 and the arena test environment to
Optuna 5.1.0, NumPy 2.5.5, SQLAlchemy 2.1.9, and PyYAML 6.0.4. The lint
job still installs its tools from the existing Python registry and lints only
repository tooling; actionlint and Ruff's configuration are unchanged. The
arena environment still installs only hash-pinned wheels and runs the existing
bounded test contracts, not a hosted arena search. The sampler and wheel lock
agree on exact versions, and the CLI rejects retained sampling histories from
the superseded environment instead of attempting an inexact replay.

No workflow commands, jobs, runners, triggers, permissions, outbound
destinations, timeouts, caches, artifacts, or retention change. The usage
check stopped the original run before application verification because both
dependency manifests changed; the tooling lint job itself passed. The two
updated review hashes cover only these manifest changes. The final PR head
still requires hosted qualification.

## Rogue-o-matic policy test selection

The planner now selects the existing cohort checks when any of nine extracted
Rogue-o-matic policy or session modules change. It also recognizes
`RogueReferencePolicyTests`, which checks the pre-refactor policy against
in-memory observations and session fixtures. Both changes use the existing
test jobs, runner limits, dependencies, and artifact retention.

## November 27 mirrored-source test registration

The architecture check gains one planner owner class in
`scripts/ci_test_contracts.py`: `MirroredSourceTests` in the existing
`test_check_architecture` module. Reviewed its source: it compares two pairs of
checked-in Rust files byte-for-byte and writes small fixture files into
temporary directories. It starts no process, server, renderer or benchmark,
reaches no network destination and produces no artifact. No workflow commands,
runners, triggers, permissions, dependencies, caches, retention or budgets
change. Updated only the reviewed `ci_test_contracts.py` hash after this source
review.

## November 27 failure details in the job log

`scripts/verify.py` now prints a bounded excerpt of each failed unittest after
its summary: the failure header and the last 40 traceback lines of at most five
tests, with runs of identical lines collapsed. Reviewed the change: it reads
the failed step's log that the same run already wrote, and writes only to
stdout, so the excerpt appears in the hosted job log. It starts no process,
reaches no network destination, and adds no artifact, upload, cache, runner,
trigger, permission or dependency. `summary.json` receipts keep their schema.
Updated only the reviewed `verify.py` hash after this source review.

## November 27 disk guards

`scripts/verify.py` adds a `No space left on device` environment hint and, before
any build, prints a warning when the repository's disk has less than 10 GB free.
Reviewed the change: the check calls `shutil.disk_usage` on the checkout and
writes only to stdout. The hint matches text already in the failed step's log.
Neither changes a command, exit status, artifact, upload, runner, trigger,
permission, dependency or receipt. Updated only the reviewed `verify.py` hash
after this source review.

## November 28 plane performance report test registration

The dedicated coexisting-planes performance validator registers one planner
owner class in `scripts/ci_test_contracts.py`: `PlanePerformanceReportTests` in
`test_plane_performance_report`, plus the `plane_performance_report` script edge
to `perf_compare` and `test_plane_performance_report`. Reviewed its source: it
validates in-memory synthetic benchmark rows against `plane_performance_report`
and checks `perf_compare.parse_cases`. It starts no process, server, renderer,
or benchmark, reaches no network destination, and produces no artifact. No
workflow commands, runners, triggers, permissions, dependencies, caches,
retention, or budgets change. Updated only the reviewed `ci_test_contracts.py`
hash after this source review.

## Rogue decision trace tests

The reviewed inventory registers `DecisionStreakTests` for the Rogue trace
analyzer. It reads synthetic decision traces and invokes the project's
analysis CLI against temporary files. The source references also associate
the fall and position study modules with the existing local game-server
tests, and the player module with the cohort tests. These entries let the
existing planner select the affected tests.

## December 2 arena packaging dependency update

Dependabot PR #147 moves packaging from 26.3 to 26.4 in the arena test
environment. The existing install remains wheel-only and hash-pinned; keep
only the universal wheel SHA-256, not the source distribution. Packaging
26.4 needs Python 3.10 or newer, satisfied by the supported CI runners.
The sampler's exact dependency allowlist moves in step with the lock. A
retained sampling history stamped with packaging 26.3 is rejected unchanged
by the existing environment match instead of being silently replayed under a
different environment. This does not change game saves or the protocol.
The Python tool job does not perform an arena search on hosted runners.
No commands, jobs, triggers, permissions, outbound destinations, runner
types, timeouts, caches, artifacts, or retention change.
See the [upstream release](https://pypi.org/project/packaging/26.4/)
and [wheel listing](https://pypi.org/project/packaging/26.4/#files).

## December 2 ASCII window runtime

The ASCII save-and-close confirmation switches to Winit so the client can
handle native close requests before the window is destroyed. Winit loads
`libxkbcommon-x11.so.0` dynamically when opening an X11 window. The ordinary
Linux graphical lane in run 46881830479 did not install that package; the 3D
job on the same Ubuntu image explicitly installed it as a previously absent
package. Add `libxkbcommon-x11-0` to the existing ordinary Linux Xvfb setup
using the same apt mirror and bounded install already used there. The 3D setup
already includes it. The maintainer approved this prerequisite for the PR.

The change does not add jobs, runs, permissions, destinations, or artifacts.
Existing native process coverage verifies that both close paths confirm and
that failed saves leave a usable window for retry; the normal Windows desktop
lanes verify their own native input and close behavior.

### December 2 ASCII dependency review

The maintainer approved ISC for exactly `libloading 0.8.9`, used through
Winit's X11 keyboard loader. The workspace remains GPL-3.0-only and carries
the dependency's copyright and permission notice. The exception does not
allow ISC generally or qualify another version. Bans, sources, advisories,
and remaining license checks keep their existing policies and job scope.
The ordinary lockfile also replaces yanked `pin-project-lite 0.2.17` with
`0.2.19` without changing other resolved versions. No workflow changes,
expanded jobs, or new dependency sources were introduced by this review.

### December 4 zstd license exception

Save format 79 links Zstandard through `zstd-sys 2.2.0+zstd.1.6.0`. The maintainer
approved this C dependency for the storage change. Its license expression is
`BSD-3-Clause AND BSD-2-Clause`; the BSD-2-Clause part covers only zstd's
legacy-format decoders, which `tor-server` does not build because it disables the
`zstd` crate's default `legacy` feature. `deny.toml` therefore allows BSD-2-Clause
for exactly that version, and `THIRD_PARTY_NOTICES.md` carries the BSD-3-Clause
Zstandard notice. The exception does not allow BSD-2-Clause generally or qualify
another version. No workflow, job, permission, destination or artifact changes.

## December 4 protocol module split and lean-frame test registration

`scripts/ci_test_contracts.py` follows the split of `crates/protocol/src/wire.rs`
into `crates/protocol/src/wire/`: the route-wire prefix and the protocol source
owners name the new module files instead of the removed file, so changes to the
same wire code select the same contracts as before. It also registers one
planner owner class, `LeanHeadlessFrames`, in the existing
`test_process_harness` module. Reviewed its source: it restores synthetic lean
headless frames in memory through `scripts/headless_frames.py`. It starts no
process, server, renderer or benchmark, reaches no network destination and
produces no artifact. No workflow commands, runners, triggers, permissions,
dependencies, caches, retention or budgets change. Updated only the reviewed
`ci_test_contracts.py` hash after this source review.

## December 4 save-tools dependency for zstd save frames

Save format 79 compresses save frames with zstd. Python process tests and
save-inspection helpers decode those frames through `scripts/checkpoint_payload.py`,
which uses the standard library's `compression.zstd` on Python 3.14 and the
`zstandard` package otherwise. The new `.github/requirements-save-tools.txt` pins
`zstandard==0.25.0` (BSD-3-Clause) for Python older than 3.14, wheel-only and
hash-pinned to the CPython 3.11–3.13 PyPI wheels. Each existing arena/test
environment install step in `ci.yml` adds this file to its same
`pip install --require-hashes` command. The package comes from the same PyPI
registry those steps already use; it runs only inside the verification tests of
this repository's saves. No jobs, triggers, permissions, runner types, timeouts,
caches, artifacts, retention or outbound destinations change. Updated the
reviewed `ci.yml` hash and added the new requirements file to the review record.

## December 6 Windows release verification budget

PR #175's Windows release Rust verifier hit its 70-minute step limit twice
on the same head (run 47669009631). The optimized builds took 66m 01s and
66m 33s, versus 49m 00s on PR #174. The partial logs reached Rust doctests
and show no failing test before cutoff. They do not qualify either attempt.

With maintainer approval, only the exhaustive Windows release Rust step moves
from 70 to 80 minutes and its enclosing job from 75 to 90. The separate job
headroom allows setup, receipt validation, and evidence upload. No changes to
commands, required checks, runners, triggers, permissions, other budgets,
caches, artifact sizes or retention. The updated workflow hash covers only those
two limit changes. The exact new head must still pass full hosted qualification.

## December 7 selected-lane failure details

`scripts/ci_selected.py` now prints a failed stage's verifier note and the same
bounded traceback excerpts that the full verifier prints: at most five failing
tests, each with its last 40 traceback lines. `scripts/verify.py` moves that
printing into one shared `failure_details` helper. When `GITHUB_ACTIONS` is
`true`, each excerpt is also written as one `::error` workflow command, with
`%`, carriage return and newline escaped so log text cannot start another
command; this applies to both the selected and the full verifier. Reviewed the change: it reads only the failed stage's log that the same
run already wrote and writes only to stdout. GitHub records the annotations on
the existing check run, within its limit of ten error annotations per step. It
starts no process, reaches no network destination, and adds no artifact, upload,
cache, runner, trigger, permission or dependency. Receipts keep their schema.
Updated only the reviewed `ci_selected.py` and `verify.py` hashes after this
source review.

## December 8 CI burden reduction

A review of the 136 core CI runs from December 1 to 7 (PRs #113 to #185)
recorded 21,700 runner-minutes. Runs cancelled by a newer push used 34%.
Full plans forced by control files used 55%, and full plans forced by registry
gaps used 27%; these overlap. Lint failures in the first minutes of a job left
the rest of the matrix running for about 1,300 runner-minutes.

Changes and their review:

- A new `preflight` job on `ubuntu-latest` with a 20-minute limit. It checks
  out the exact source without persisted credentials, installs the stable Rust
  toolchain with rustup, restores a Rust dependency cache, installs the same
  apt packages as the Linux Rust partition, and runs `scripts/ci_preflight.py`.
  That script runs only the verifier's own `fmt` and `clippy` commands. The new
  preflight cache key, keyed by the root `Cargo.toml` hash, uses the existing GitHub cache
  provider, the same successful-job and ref-scoped `save-if` rule, and no
  failure saves. It adds no permissions, artifacts, triggers, runner types or
  network destinations.
- Full profiles, Windows binary producers and the selected Windows, release
  and 3D lanes wait for the preflight to succeed or be skipped. This adds a few
  minutes before those lanes start and stops them when lint fails.
- The selected Windows lane limit moves from 60 to 80 minutes. A process-harness
  plan now runs the whole Windows debug inventory in that lane. Full-mode shard
  timings put it near 51 minutes at the median and 66 at p90, including app
  builds. Other selected lanes are unchanged.
- The planner no longer treats the process harness as a full-forcing control,
  and the registry records reviewed script references, protocol modules, the
  scripting crate and TLA+ models. These select fewer full plans; they add no
  job, runner or destination.
- `ci_postmerge.py` and `ci_contract_reuse.py` expect the preflight job in the
  PR runs they validate. They read the same run and job metadata as before.

Contributors are asked to keep pull requests in draft until ready and to batch
pushes. Updated the reviewed hashes for `ci.yml`, `ci_contract_reuse.py`,
`ci_postmerge.py`, `ci_test_contracts.py` and `ci_test_plan.py`, and added
`ci_preflight.py` to the review record. The exact head must still pass full
hosted qualification.

## December 8 selected Linux package setup

PR #191 runs 48104210763 and 48111116560 timed out in the selected
Linux debug Rust job before the verifier ran. The first hit the install
limit; the second hit the update limit while downloading translation indexes
from a different Ubuntu mirror. Neither attempt provides test evidence.

The maintainer approved skipping unused translation indexes and extending
only this step's update and install limits from two and three minutes to
four and six minutes, respectively. The package list, Ubuntu archive sources,
HTTP request timeout, retry count, hard-stop grace period, and enclosing
60-minute job limit are unchanged. These existing build and native-test
prerequisites are fetched only once per selected run; the extra allowance
does not add a retry or a runner. No changes to tests, merge gates, triggers,
permissions, caches, artifacts, retention, or other lanes. The workflow
hash records this scoped review. A full plan does not exercise this selected
step; verify package setup in the next ordinary selected run for PR #191.

## December 13 rules draw oracle registration

Keyed rules draws register one planner owner class in
`scripts/ci_test_contracts.py`: `RulesDrawOracle` in the existing
`test_survival_process_helpers` module. Reviewed its source: it computes
SplitMix64 stream states for literal seeds in memory with
`scripts/rules_draws.py` and compares them with known answers. It starts no
process, server, renderer or benchmark, reaches no network destination and
produces no artifact. No workflow commands, runners, triggers, permissions,
dependencies, caches, retention or budgets change. Updated only the reviewed
`ci_test_contracts.py` hash after this source review.

## December 15 parallel-regions test ownership review

The maintainer approved the registration of two existing Python test owners in
PR #226. `SpawnedIdentity` exercises region-keyed ID arithmetic in memory;
`VampireSettleTests` uses synthetic client frames to check that combat settlement
waits for the matching picture. These tests do not launch a child process,
server, or window, use the network, or produce artifacts. No workflow commands,
jobs, runners, triggers, permissions, dependencies, caches, artifact retention,
or time budgets change. The existing full qualification requirements still
apply. Only the reviewed `ci_test_contracts.py` hash was refreshed.

## December 16 Ruff dependency refresh

Dependabot PR #233 updates the pinned Ruff version from 0.17.6 to 0.17.7.
The new lint check flagged a projectile test helper's loop variable shadowing
the imported `resource` module. Renaming that variable preserves the output
and avoids changing or suppressing the lint rule.

The existing pip install and read-only `ruff check scripts` command remain
unchanged, as do the Ruff configuration and actionlint pin. The Ubuntu job,
ten-minute budget, permissions, triggers, caches, retention, and application
gates are unchanged. Only the reviewed lint requirements hash is updated;
required hosted checks still apply to the final head.

## December 18 faction livery test ownership review

The maintainer approved registering `FactionLiveryProcesses` in
`scripts/ci_test_contracts.py`. Three process tests validate a small local
scenario, run a loopback server and check captured equipment through save
recovery, visible text descriptions and native ASCII shield glyphs. The
fixture checks that private faction assignments stay out of client views.
The three tests took 8.5 seconds together on the Windows development host.
They use the existing process harness and graphical test lane. No additional
jobs, external destinations, credentials, dependencies, triggers, runner
types, timeouts or artifact retention changes are needed. Only the reviewed
test contract registry hash changes.

## December 18: ASCII tutorial test owners

PR #243 registers the tutorial's existing Python test owners. TutorialContent
compares local authored files. RogueTutorialProcesses uses the existing server
and headless client over loopback, with temporary saves, to exercise scripted
lessons through ordinary game actions. No new external destination, dependency,
workflow, trigger, runner, permission, cache, artifact, or time budget is
introduced. Existing test discovery already runs this module in full CI.
Only the reviewed planner registry hash changes; the final PR still needs
its automatic qualification.

## December 23: bot tactics test owner

The planner registry gains one Python test owner, `test_rogue_tactics`, and the
ownership of two policy modules it covers, `rogue_tactics.py` and
`rogue_layout.py`. The tests read authored catalog files and staged
observations. They start no server, open no connection and finish in under a
second. Existing discovery already runs the module in the tooling lanes. No
workflow, trigger, runner, destination, dependency, permission, cache, artifact
or time budget changes. Only the reviewed registry hash is updated after this
source review.

## December 24: bot exploration test classes

The planner registry names two more classes in `test_rogue_tactics`,
`FloorClearingTests` and `UnseenBodyTests`. Like the rest of that module they
run on staged observations, start no server, open no connection and finish in
under a second. Existing discovery already runs the module in the tooling
lanes. No workflow, trigger, runner, destination, dependency, permission,
cache, artifact or time budget changes. Only the reviewed registry hash is
updated after this source review.

## December 24: strikes-per-attack test class

The planner registry names one more class in `test_rogue_encounter_study`,
`StrikesPerAttack`. It checks how the study counts the strikes of an attack, using
in-memory builds. It starts no server, opens no connection and finishes in under a
second. Existing discovery already runs the module in the tooling lanes. No
workflow, trigger, runner, destination, dependency, permission, cache, artifact or
time budget changes. Only the reviewed registry hash is updated after this source
review.

## December 28 Windows debug Rust verification budget

On [PR #266](https://github.com/Loquoc/thresholds-of-ruin/pull/266), the
[Windows debug Rust job](https://github.com/Loquoc/thresholds-of-ruin/actions/runs/52242220282/job/161555057715)
hit its 60-minute limit after 7,574 Rust tests and 32 of 47 service checks
passed. Test compilation alone took 39m 57s on a cold cache. The cancelled job
cannot qualify the PR. The full attempt used about 397 runner-minutes across
concurrent jobs.

With maintainer approval, the full plan now allows 70 minutes for that
verification step and 75 for its job. This adds at most 15 minutes to one job
and leaves five minutes for setup, receipt checks and evidence upload when the
step uses its entire budget. The review covered the Actions terms and acceptable
use policies linked above, the verification commands and their dependencies.
The workflow hash update covers only these two limits and their explanation.
All test deadlines, other job budgets, triggers, runners, permissions, network
destinations, caches, artifacts and retention stay the same. Both platform
checks still require complete evidence for the new PR head.

## December 28 Python dependency refresh

Dependabot PR #257 updates the pinned arena-test environment from PyYAML 6.0.4
and tqdm 4.70.1 to 6.0.5 and 4.70.2, respectively, and the tooling linter from
Ruff 0.17.7 to 0.17.8. PyYAML's patch corrects merge-key regressions and limits
base-60 integer parsing; tqdm's patch addresses environment overrides and
logging. Ruff updates the existing lint implementation. Published PyPI metadata
confirms the replacement hashes for all non-yanked wheels; source-distribution
hashes are excluded, retaining the existing wheel-only, hash-verified policy.
The published licenses remain MIT for PyYAML and Ruff, and MPL-2.0/MIT for tqdm.
The sampler's strict version allowlist matches the manifest; tests reject
retained sampling histories and environments with either superseded version.

The review considered the current Actions terms and acceptable use policies
linked above, the existing pip installations, `ruff check scripts`, and bounded
arena-test contracts. The update adds no workload, changes no workflow command,
trigger, runner, network destination, permission, timeout, cache, or artifact
retention, and does not introduce hosted arena searches. The initial CI run
stopped at the manifest review check; the tooling lint passed. The maintainer
approved this scoped dependency and CI review on December 28. Only the two
requirements hashes are refreshed; the final PR head must still pass its
automatic CI qualification.

## December 30 perception protocol module

The new `crates/protocol/src/perceived.rs` holds typed perception and history
facts. `scripts/ci_test_contracts.py` lists it beside `outcome_facts.rs` as an
owned protocol source and as route wire, so a change to it selects the same
protocol, persistence, floor-route and earned-route coverage as the facts it
extends; `test_ci_test_contracts` pins that selection. The change selects
existing tests only. It adds no workflow command, trigger, runner, network
destination, permission, dependency, cache, artifact, timeout or workload. Only
the reviewed `ci_test_contracts.py` hash was refreshed after this source review.

## December 30 zstd wrapper patch review

Dependabot PR #268 updates the workspace lockfile to
`zstd-sys 2.2.1+zstd.1.6.0`; the separate 3D consumer lockfile still resolves
`2.2.0+zstd.1.6.0`. All 110 files of the two packages' bundled native
Zstandard source, and their license texts, match byte-for-byte. The updated
Rust build script still excludes the legacy decoder directory unless the
`legacy` feature is enabled. The actual server graphs for Linux GNU, Linux
musl, Windows MSVC, and the all-features workspace graph show only the
`zstd-sys/std` feature, with no legacy decoder feature.

The maintainer approved a version-specific exception for this patch on
December 30. The previous exact exception remains for the 3D consumer;
the second exact exception permits BSD-2-Clause solely for this additional
wrapper release. The distributed Zstandard notice is unchanged apart from
listing both wrapper versions. The general license allowlist, CI commands,
workflows, triggers, permissions, runner budgets, destinations, caches and
artifact retention remain unchanged.
The linked Actions terms and acceptable use policies were reviewed; only the
`deny.toml` input hash is refreshed.
