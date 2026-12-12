# Testing and verification policy

A change is complete when its changed contracts have independent coverage and
its canonical CI assurance gate passes. This page is the authoritative policy;
[development practices](../../CONTRIBUTING.md) covers the rest of contribution.

CI distinguishes **prose-only**, **selected-contract**, **exhaustive**, and
**prior exact-tree PR coverage plus fresh main integration** results.
The [risk-based gate](#risk-based-ci-assurance) selects required owners from
complete change evidence; uncertain scope or ownership escalates rather than
silently dropping coverage. Exhaustive Windows/Linux debug/release verification
remains available and required for releases, explicit full runs and risk triggers.
During migration, periodic exhaustive checks run locally or by explicit maintainer
request. Dependency advisories can also be checked with an explicit scan.
A selected result is not a full-matrix pass. The narrow
[prose-only documentation path](#prose-only-documentation-changes) remains unchanged.

Start with [development setup](setup.md): Rust components, the pinned
Python environment, a graphical desktop and a local Git comparison base are
required for checks that use them. **Expedited, risk-based local iteration is the
default.** Required hosted CI provides final qualification; local checks target
the changed contracts, not a repeated broad-suite ritual. From the repository
root, `python scripts/verify.py` still defaults to the `push` tier; that CLI default
is not a requirement to run it before every push. Select the scope deliberately.
No tier substitutes for the test-writing obligations below.

## Find the requirement

- [Running checks](#running-the-checks): focused/quick/push/full and CI gates
- [Risk-based CI assurance](#risk-based-ci-assurance): selection, escalation and failure feedback
- [Test objectives](test-objectives.md): independent owners and retained extended witnesses
- [CI cost baseline](ci-cost-baseline.md): measured cost and honest comparisons
- [Evidence reuse](#verification-evidence-and-reuse): when an unchanged run counts
- [Test effectiveness](test-effectiveness.md): genuine defects, stale-test failures and honest counting
- [Exact local mouse exception](#focused-iteration-and-local-mouse-exception): one opt-in local waiver, never a CI waiver
- [Required layers](#required-test-layers): unit through real-process acceptance
- [Platform requirements](#cross-platform-requirements): native desktop and both profiles
- [Persistence and formats](#specialized-requirements): faults, replay and fixture updates
- [When to use TLA+](#when-to-use-tla): optional models for ordering-sensitive contracts
- [Performance testing](#performance-testing): reproducible release evidence and limits

## Principles

1. **Test-driven development.** For simulation rules, protocol behavior, and
   client interactions, write a failing behavior test first, then implement,
   then refactor with the tests passing.
2. **Test outcomes, not implementation details.** Assert what a player, client,
   or save file can observe. Don't copy the implementation into the test.
3. **Every changed contract gets coverage.** Follow
   [contract ownership](#contract-ownership), preserving feature acceptance and
   every unique boundary guarantee.
4. **Every bug gets a regression test.** The test must fail before the fix and
   pass after it. Keep its coverage permanently; a replacement must satisfy the
   [contract ownership](#contract-ownership) requirements.
5. **Windows and Linux are both first-class.** Windows is the primary platform.
   Selected CI retains genuine platform witnesses and affected owners; exhaustive
   cadence retains both complete platforms. Neither a Linux-only result nor a
   missing display silently qualifies a Windows/native contract.
6. **Profiles are distinct evidence.** Optimized builds can expose timing and
   ordering problems debug builds hide. Selected CI retains a release sentinel
   and affected release owners; full cadence covers both complete profiles.
   The debug (`dev`) profile keeps
   debug assertions and overflow checks but is lightly optimized
   (`opt-level = 1`, dependencies at 2; see `Cargo.toml`), which roughly halves
   the simulation-heavy process tests for about half a minute more per
   incremental rebuild.
7. **Performance is a tested requirement.** Profiling code, workloads, and
   report validators are maintained like production code (see
   [performance testing](#performance-testing)).
8. **Keep `main` green.** Don't merge failing, flaky, or permanently ignored
   tests. An acceptance scenario that isn't implemented yet belongs in the
   [roadmap](../status.md), not in an `#[ignore]` test.
9. **Report honestly.** A check that couldn't run is reported as not run, never
   as passing. Failed runs, skipped checks, and limitations are recorded and
   never hidden.

## Required test layers

| Layer | What it proves | Where it lives |
| --- | --- | --- |
| Unit | Individual rules and data structures behave correctly, including boundaries and overflow | `#[cfg(test)]` modules inside each crate |
| Crate integration | Public APIs of one crate work together | `crates/<crate>/tests/it/*.rs`, compiled as one binary per crate |
| Cross-crate integration | Simulation, world, and server behave correctly together | `crates/test-support/tests`, `crates/server/tests` |
| Service contracts | Production Service and raw encoded messages with Python-authored fixtures/assertions; distinct from transport and client acceptance | [Service contract pilot](service-contracts.md), `scripts/service_contract_tests.py` |
| Protocol | Real WebSocket traffic, authorization, disclosure, retries, and ordering; recorded samples of every required message kind round-trip exactly | `crates/server/tests/it/websocket.rs`, `wizard_websocket.rs`, `crates/protocol/tests` (samples recorded by `scripts/record_wire_samples.py`) |
| Persistence and recovery | Saves, checkpoints, crash rollback, corruption, and replay | `crates/server/tests/it/background_save.rs`, `checkpoints.rs`, `recovery_fixtures.rs` |
| Client model | Parsing, presentation models, input mapping, and shared client state | `crates/client-*/tests` |
| Actual-process acceptance | The real server and clients work end to end | `scripts/test_*_process.py` |
| Scenario packages | Authored content validates and loads, and every test package is named by a test | `scenarios/`, `crates/server/tests/it/scenario_packages.rs`, `scripts/test_scenario_references.py` |
| Package invariants | Every package rejects atomically, answers retries, replays exactly after a restart, and rewinds to its start | `crates/server/tests/it/invariants.rs` |
| Documentation | Local links resolve, guides are indexed, and stated versions match the code | `scripts/test_documentation.py` |
| Performance tooling | Comparison logic, workload report validators, and the performance ledger's format (never timing thresholds) | `scripts/test_perf_compare.py`, `scripts/test_workload_reports.py`, `scripts/test_perf_ledger.py` |
| Dependency boundaries | Crates only depend on permitted crates | `scripts/check_architecture.py`, `scripts/test_check_architecture.py` |

### Contract ownership

Add or extend tests for each changed behavior contract at the narrowest production
boundary that proves it. Every user-visible feature needs evidence of its
externally observable acceptance behavior, with real transport, persistence,
process and client witnesses for the guarantees it touches. Existing witnesses
may satisfy unchanged boundaries only with an explicit mapping of the relevant
source paths, assertions and test IDs. New unique guarantees and interactions
need new evidence; a generic invariant does not prove states it never reaches.

For focused local qualification, follow the changed production dependencies as
well as newly added tests. Include existing owners of affected restore fold
counts, retained build provenance, frozen plan witnesses and complete schema
field inventories even when their test files were not initially edited. Record
the selected test IDs and the contracts they cover; a new feature's tests alone
do not cover those older cross-cutting invariants. Build a small affected-contract
owner matrix (contract, source/fixture, test ID, required boundary): include
external scenario consumers such as `crates/client-3d/scenarios/menagerie`, not
just packages beneath `scenarios/`. Shared actor mechanics need ordinary actors
without creature stats as well as creatures where valid, and cross-feature cases
such as movement with traps, conditions and paid-action recovery. Establish the
supported contract explicitly; do not silently make every actor a creature to
avoid a failing boundary. Check the CI target order too:
fail-fast can hide later owning targets. For broad build, restore or schema
changes, run the directly affected integration target as a whole when its
runtime is small, instead of repeatedly filtering out older invariants. This
does not require a full workspace matrix locally.

Choose owners by the production boundary, not the test language. Python-authored
Service contracts exercise the production Service and encoder. The current host
does not prove socket behavior, authentication setup, durable-store recovery or
actual client behavior. Retain those independent witnesses. See the bounded
[catalog assertion mapping](service-contracts.md#catalog-assertion-ownership).

Keep regression coverage permanently, rather than requiring duplicate assertions
at every layer. Moving or removing a test requires reviewed assertion parity,
demonstrated bug detection and preservation of every unique boundary witness.
Matching names, passing counts or a faster run do not establish equivalence.
Moving assertions and changing execution cadence are separate decisions. The
[risk-based gate](#risk-based-ci-assurance) explicitly defers unrelated exhaustive
execution, but never grants permission to delete unique coverage or claim that a
smaller witness proves a boundary it does not exercise.

### Acceptance tests with real applications

**Actual-process acceptance** launches the real `tor-server` and affected clients
(text, native ASCII, and/or headless), drives the behavior, and asserts both the
server's authoritative result and what the client shows. Add or extend Python
tests in `scripts/` for new application-boundary guarantees; existing witnesses
may cover unchanged boundaries only under [contract ownership](#contract-ownership).
Do not repeat every backend scenario permutation at this layer when qualified
lower-level tests own it.

- Frontend features must launch the actual application. Parser,
  input-model, and presentation-model tests are required too, but they don't
  replace a launched client.
- Graphical tests use a real native window. At least one scenario per
  frontend feature should send genuine native keyboard (and, where relevant,
  mouse) events rather than only injecting events through the input model.
- Include save/resume, reconnect, spectator access, and rewind when the
  feature interacts with them: when a client holds state for the feature (map
  memory, place names, palettes, a pending intention) or presents it
  differently to a spectator. Server-side replay, restart, retry and rewind of
  every package are already covered by the
  [package invariants](#package-invariants); don't repeat them per feature.

Process tests share [`scripts/process_harness.py`](../../scripts/process_harness.py).
Derive each test class from `ProcessTestCase`, which builds the binaries once
per run and gives each test its own directory and save. Its helpers are grouped
by client:

| Helper | Use it for |
| --- | --- |
| `server(*args, wizard=, scenario=, ...)` | Start `tor-server` on a free port; sets `self.address` |
| `client()`, `act()`, `request()`, `command()`, `frame()` | Drive and read the headless client |
| `wizard()`, `wizard_command()` | Privileged setup through the headless client; the wizard never takes control |
| `play(client, steps)` | Play fixture steps (`{"move": ...}`, `{"take": ...}`) as ordinary actions |
| `text_client()` | The text client's scripted line interface |
| `adventure()`, `say()`, `send()` | The text client's interactive prompt |
| `window()`, `ascii_frame()`, `key()`, `native_keys()`, `native_press()` | The native ASCII client, through automation or genuine OS events |

Set `graphical = True` on a class that opens native windows. In a mixed class,
mark each audited headless/Text-only test method with the harness's
`@non_graphical` decorator. Include its setup and helper call paths in that audit;
a Text test with a native observer still needs a display. Every unmarked method
in a graphical class, including newly added methods, requires a display by
default. The display check runs per test, so non-graphical methods can run
without a display even when native methods in the same class are explicitly
waived. Direct `Process` launches of `tor-client-ascii` also require a display,
regardless of method classification or authentication outcome. This annotation
does not skip any test or authorize a waiver. Test modules never import each
other; anything two of them share belongs in the harness.

Long headless drivers that never inspect accumulated map memory may explicitly
use `client(omit_memory=True)`. This omits only the top-level diagnostic `memory`
field at serialization; current observations and all other reported fields stay
intact. It neither changes client state nor relaxes deadlines. Memory/disclosure
tests retain default full output; see the [headless contract](../reference/headless.md#current-observations-and-memory).

`act()` waits for the matching simulation lifecycle update after admission,
including an action that starts and pauses in one publication. For paused or
finished work it also waits for the ordered permission update. A pause does not
mean completion: the caller decides whether to resume the same paid intention;
Rogue walkthroughs use `settle_rogue_action()` for that policy.
`command()` returns at request acknowledgement. Native `key()` tracks the input
acknowledgement across frames and waits until queued work has executed. Use
`wait_for_simulation=False` when testing a queue control whose acknowledgement
must return while work remains queued for a later turn.

Choose the completion signal for the contract being tested:

| Driver intent | Required boundary |
| --- | --- |
| UI selection, cursor movement or deliberate early/queue input | Input acknowledgement; retain the default or explicit queue-only policy |
| Witness that paid work started | Matching lifecycle start; do not silently wait through combat, pause or recovery |
| Ordinary sequential gameplay | Establish admission before the first input, then require the completed effect and the authoritative admission permission before the next |
| Finished native paid action followed by another input | `native_press(..., wait_for_ready=True, wait_for_admission=True)` |

Admission alone can be true while paid work is still started; it is not a
completion signal. `key(..., wait_for_admission=True)` is suitable for immediate
ordinary transfers, while a paid-action caller also waits for its finished
state. Native admission waiting occurs after the key's release acknowledgement
and shares the original deadline. Travel `arrived` similarly needs admission
before the next gameplay input. Do not apply these waits to intentional
rejection, spectator, paused, dead or terminal-state witnesses. Review each
caller's precondition, completion signal and negative-case intent; use scripted
frames to distinguish acknowledged effects from later permissions without
sleeps or larger deadlines. Assert readiness, payment and the actual resulting
state separately where each is part of the contract; an accepted command, fixed
tick count or assumed random outcome is not proof of the effect. Legitimate
conditions may require bounded ordinary waiting or replanning in a driver, but
preserve combat decisions, action budgets and explicit rejection witnesses.
Do not turn a negative case into a success path by adding automatic waits.

### Scenario packages, fixtures and wizard commands

Positive gameplay fixtures should use explicit typed constructors/fields when
available, so required runtime fields become compile-time maintenance work.
Keep independently authored schema positives and malformed/missing-field raw
payloads: sharing a production serializer is not an independent schema oracle.
Expected values must come from an independently authored typed or literal contract,
not the production helper, lookup or serializer being tested.
Validate and exercise a known-valid positive baseline before cloning it and
changing only the dimension a negative test intends to reject. Assert that the
mutation fails for the intended reason; an already-invalid baseline or fixture
load failure does not prove that behavioral boundary. Preserve explicit rejection
cases when extending helpers or schema fixtures.

- Use ordinary validated [scenario packages](../reference/scenario-packages.md) for the initial
  setup of unit, integration, and process tests. Test-only packages live in
  `scenarios/tests/`. Keep action sequences and assertions in the test harness,
  and reference stable authored entity IDs and anchors.
- Use scripted [wizard mode](wizard.md) commands to test privileged
  behavior and deliberate runtime changes (for example: place a monster and
  equipment, teleport into position, then fight using ordinary actions). Test a
  wizard feature through its own privileged commands. Versioned process-test
  fixtures (wizard command lists and fixture walks) live in
  `scripts/fixtures/*.json`; load them with `load_fixture()`.
- Setup shortcuts must not bypass the behavior under test. A wizard-built
  scenario doesn't prove that a feature works, or is properly restricted, in a
  normal game, so normal-play coverage is still required.
- Use the headless client for setup and driving, including wizard setup.
  Use the text client only when the behavior under test is text input or
  presentation, and the native ASCII client only for its own input and
  presentation.
- Name a test package after the feature or situation it sets up (`doors`,
  `travel-hazard`), in lowercase words joined by hyphens.
- Checkpoint fixtures are ordinary saves created by reproducible setup
  sequences. They load through the normal path.
- Scenario certificates (`validation.json`) must be regenerated after any
  package source edit.

### Package invariants

[`crates/server/tests/it/invariants.rs`](../../crates/server/tests/it/invariants.rs)
plays every package in `scenarios/` and `scenarios/tests/` for a few turns,
the package's own AI included, and checks that:

- a deliberately stale command is rejected without changing disclosed state,
  history or accepted sequence;
- a retried request returns the original journal entry without acting again,
  both before and after reopening the save;
- a restart reproduces the disclosed states, while an internal package test
  compares authoritative game, revision, receipt, archive and index state;
- a wire-resolved queued admission survives reopening and can be cancelled;
- rewinding to the start restores all initially loaded actors' observations.

The internal package tests also exercise journal and checkpoint restoration.
These generic guards complement focused admission, execution, disclosure and
storage-fault tests; they do not certify every possible feature interaction.

A new package is covered as soon as it exists. Feature tests assert what is
particular to the feature and leave these generic checks to the invariants.

The invariants run in-process for a few turns from each package's opening
state, with the source package present and no real clients. A process test
whose name mentions restart, resume, rewind or spectators is therefore not a
duplicate when it checks something they never reach:

- resuming after the source package was deleted;
- a spectator observing over real transport;
- recovery after a process kill, a transport limit or a checkpoint tail;
- client-held or presented state;
- feature state reached mid-game.

A 2026-10-14 audit classified the 129 tests that name-matching flagged. Spectator,
source-deleted, arena-replay and recovery tests took 785 of their 910 seconds,
and none of them duplicates the invariants. The remaining 63 feature-state tests
averaged 1.4 seconds each. Trimming them would save about a minute of parallel
worker time while risking feature coverage, so none were removed.

### Test organization and names

- Name a test for the behavior it proves, as a sentence:
  `a_rejected_door_action_changes_nothing`, not `test_doors_2`. Rust tests
  don't take a `test_` prefix; Python test methods need it, followed by the
  sentence.
- Keep one behavior per test. Split a test when its failure would leave the
  reader guessing which of several behaviors broke; shared setup goes in a
  helper, not in one long test.
- Rust integration tests share helpers through each binary's support module
  (for the server, [`support.rs`](../../crates/server/tests/it/support.rs):
  `act`, `play`, `run_ai_turns`, `wizard`, `package`, `load`). Add a helper
  there rather than another private copy in a test file.
- Put a test in the file for the behavior's own subject. A file of mixed
  subjects is a sign to split it.
- Keep a short unit-test module inline. Once it grows to hundreds of lines,
  give it a sibling file beside its subject (`storage.rs` and
  `storage_tests.rs`, declared with `#[cfg(test)] #[path = "storage_tests.rs"]
  mod tests;`), so the production module stays readable on its own. The module
  keeps its name and its `use super::*` access, so test paths and filters do
  not change.

## Bugs and regressions

When you find or fix a bug:

1. Write a test that reproduces it and confirm that it **fails at the intended
   behavior assertion**. Validate fixture preconditions and include a positive
   control when rejection or unchanged state could otherwise pass vacuously.
   A fixture-load, startup or setup-budget failure remains a setup failure, not
   a first-red reproduction of later behavior. Keep the failing output locally
   as evidence. For a critical assertion without an available pre-fix run,
   demonstrate sensitivity with a bounded, isolated mutation that breaks the
   intended contract and fails that assertion, then remove it and confirm green.
   This is assertion-sensitivity evidence, not a claimed historical first-red run.
2. Fix the bug and confirm the test passes.
3. Add the test at the lowest layer that reliably reproduces the bug. For a
   user-visible bug, verify the affected acceptance path and extend its process
   witness whenever the regression or changed boundary is not already covered
   by an explicitly mapped witness. Follow [contract ownership](#contract-ownership).
4. If a performance investigation exposes a correctness bug, fix it with a
   regression test in the same way (for example, an invalid checkpoint encoding
   found during long-history profiling gets a forced-checkpoint restart test).
5. When a bug can't be fixed yet, record it with its reproduction in the
   [roadmap](../status.md) or feature guide. Don't add an ignored test.
6. Update the [test-effectiveness ledger](test-effectiveness.md) with the supported
   finding, regression and fix evidence. Also record failures caused by tests not
   being updated with an approved contract change. Keep production defects,
   stale fixtures/oracles, harness/infrastructure and unresolved cases distinct;
   retain first-red feature work and mutation sensitivity as separate evidence.
   Count a root cause once, preserve distinct failing method counts, and report
   repeated executions/platforms/profiles and subtests separately. A compact
   entry at the coherent fix checkpoint is enough; no per-run paperwork gate.

Before marking an affected PR ready, check for stale expectations at the
boundary it changes. If authored geometry or metadata changes, exercise fixture
builders that replace generated rooms. If the save identity changes, check both
the literal current-format pins and rejection of the previous format. If a
result moves from client inference to server-authored output, check that client
mocks carry the real outcome and exercise the user-visible behavior. Run only
the checks applicable to the changed contract.

## Independent 3D client

`crates/client-3d` is an independently maintained workspace. The core CI plan
can select a Linux debug smoke check for client and shared compatibility changes.
The check builds the 3D client and a local server, waits for a connected frame,
and exercises native keyboard input. The full debug and release verifier runs
locally for art, geometry, and gameplay correctness.

Native developer tests exercise real Bevy windows, captured frames and OS input.
They cover movement, door toggling, item fetching, combat, model fallback,
inventory durability, save ownership and connection failures. See the
[3D guide](../../crates/client-3d/README.md#independent-maintenance) for commands,
[hosted smoke coverage](3d-compilation.md) for the CI boundary. The verifier
prints the local receipt path with the tested configuration.

## Cross-platform requirements

- **CI:** [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml) runs the
  build and test checks on `windows-latest` and `ubuntu-latest`, and the
  platform-independent tooling and dependency checks once on `ubuntu-latest`.
  Both required platform aggregates validate the canonical selected/full plan
  before merge. Dependency advisories remain warning-only on PRs, so a newly
  published advisory does not block unrelated work; their main/full-cadence policy
  remains strict. The separate advisory scan is available by manual dispatch.
  Periodic local and explicitly requested hosted full checks retain the complete
  test owners; see [periodic verification](#periodic-verification-during-migration).
- **Graphical tests require a display.** Linux CI installs X11 libraries,
  Xvfb, xauth, and xdotool and runs the Python suites under
  `xvfb-run -a -s "-screen 0 1280x1024x24"`. Windows uses its native desktop.
  A missing display is a **test failure** by default. There is no automatic
  skip or headless-success fallback. An explicitly authorized local sandbox
  exclusion is recorded as **waived, not run**, as described below; CI rejects it.
- **Local Windows runs:** native mouse and keyboard tests need interactive
  desktop access. If a sandbox denies an OS call (for example `SetCursorPos`),
  that's an environment failure: rerun with desktop access and report it. Don't
  record it as a pass or skip it silently.
- **Platform-specific code** (native windows, file durability, paths) needs
  tests that run on both platforms, or a documented reason why one platform
  can't exercise it.

## Running the checks

Visual equipment capture and the repeated retained-ownership measurement matrix
are local-only tools. Their dedicated hosted workflows have been removed; this
does not remove correctness tests or their existing contract owners. See the
[hosted CI review and reduction proposal](../plans/hosted-ci-reduction.md) for
the migration audit and proposed changes to automatic push/merge workload.

**The tiers change when checks run, never the coverage obligations.** TDD,
[contract ownership](#contract-ownership), feature acceptance and regression
coverage still apply. A tier can only run tests that exist; missing coverage
leaves a change incomplete, however green the tiers look. Tiered runs save time
while the complete suite remains maintained and required by exhaustive cadence.

[`scripts/verify.py`](../../scripts/verify.py) runs these checks in tiers. It
writes each step's log to the gitignored local directory, checks exit codes, and prints a compact
table showing which steps passed, failed, or didn't run, with their durations.
Use focused checks during development and at coherent publication checkpoints.
Choose a broader local tier only when its extra coverage answers an identified
risk; required hosted CI is not a reason to duplicate its matrix locally. A higher
tier can cover a lower tier without a duplicate run on unchanged inputs:

| Tier | When to use | What it runs | Why it matters |
| --- | --- | --- | --- |
| Focused checks | During edits and at completed behavior checkpoints | Failing behavior/regression and affected unit tests during edits; affected integration, Service contracts and actual-process scenarios when the behavior is complete, repeated after changes affecting it | Establish a failing reproduction first and give fast feedback while retaining complete coverage before merge |
| `quick` | Optional broader affected checkpoint when the focused set leaves a concrete integration risk | Formatting and clippy for the affected packages, debug tests for the directly changed packages, the dependency check, an explicit scenario-compiler build, the Python tool tests, and the process tests the change touches, plus the smoke set when the change can reach every process test, minus [extended-cost process tests](#extended-cost-process-tests) | Catch broader regressions after focused checks and architectural review, before moving to another checkpoint |
| `push` (CLI default) | A justified broader local checkpoint or maintainer request; not required before each push | Everything in `quick`, plus workspace-wide clippy, warning-free API docs, the isolated simulation fixture gate and debug tests for every affected package; extended-cost process tests stay deferred | Catches regressions in what the change can reach, and the lint and doc failures CI would reject, in minutes rather than an hour. CI independently selects its required assurance gate |
| `full` | Only for a specific risk not resolved by smaller checks/available hosted evidence, investigation when CI cannot run, or a maintainer request | Complete platform suite in debug and release; separate tooling/dependency jobs are not included | Investigates broad/profile interactions when justified; not a routine local publication gate or a replacement for final-head CI |
| CI | **Required before every merge** | Canonical selected-contract or exhaustive plan, tooling/dependency checks and both platform aggregates; verified prose-only changes use the documentation path below | Report the actual assurance mode; only an exhaustive result proves the complete matrix |

### Risk-based CI assurance

Draft pull requests receive scope, documentation, lint and dependency feedback,
plus the Rust format and lint preflight below; core application lanes do not start. Both existing platform aggregates explicitly
reject draft qualification before checkout. Marking ready for review triggers
the normal plan, including any selected 3D smoke coverage. Conversion back to
draft cancels the prior run.
Main pushes, manual full runs and release qualification retain their coverage.
Keep a pull request in draft while iterating and batch pushes once it is ready:
each push cancels the running plan and starts it again. In the first week of
December 2026, runs cancelled by a newer push took about a third of all CI
runner time.

The Rust format and lint preflight is an early stop, not qualification. It runs
the full debug Rust partition's exact `fmt` and `clippy` commands through
[`ci_preflight.py`](../../scripts/ci_preflight.py), with `fmt` before any
compilation. It runs when the plan can change root Rust source: full plans, and
selected plans with the Linux Rust lane. Full profiles, Windows binary producers
and the selected Windows, release and 3D lanes wait for it to succeed or be
skipped. The selected Rust lane runs `fmt` and `clippy` first itself, and the
selected Linux lane already waits for it, so neither waits for the preflight.
Every partition and lane still runs its own lint steps. Post-merge proof expects
the preflight in full PR runs, and in selected PR runs exactly when the plan had
the Rust lane.

Minor/patch Dependabot version updates are grouped per ecosystem; major and
security updates remain independent. 3D smoke logs have a seven-day retention period. Application binaries and core proof receipt
retention are unchanged.

The objective is faster useful failure feedback and lower total execution cost,
not fewer assertions or a target test count. The [measured baseline](ci-cost-baseline.md)
separates compilation, setup, test work, elapsed time and runner-hours. It does not
establish a speedup for a changed workflow. The
[contract registry and objective guide](test-objectives.md) explain what each
boundary proves and which longer campaigns remain unique owners.

The workflow preserves the required `Rust (windows-latest)` and
`Rust (ubuntu-latest)` aggregate names. Their meaning is **the complete required
plan passed**, not that every possible profile ran. A missing, failed, cancelled,
waived, duplicated, stale or incomplete required result cannot become green.

| Assurance | Selection and meaning |
| --- | --- |
| Prose-only | The unchanged complete-diff prose classifier plus documentation/tooling checks; no application qualification |
| Selected-contract | Supported PR and main-push changes with complete Git scope and reviewed ownership; Linux/Windows tooling, plus explicit application/Rust lanes when required, real platform witnesses, release sentinel/affected owners, and any required downstream 3D compatibility |
| Exhaustive | Full profile/partition matrix on both platforms for on-demand hosted, release and required risk escalation; all existing full owners remain discoverable. Periodic local full runs qualify only their actual host |
| Prior exact-tree full plus fresh main | Only an otherwise-full main push with independently validated full-PR evidence for the identical merged tree and parents; fresh tooling, dependency enforcement and Linux integration still run. This is not fresh exhaustive execution |
| Prior exact-tree selected plus fresh main | An otherwise-selected main push with matching fresh selected PR contracts, lanes and test IDs for the identical tree/parents. Fresh tooling/dependencies and Linux integration still run; pure tooling integration has a no-build guard. This cannot qualify an exhaustive run |

Core plans with 3D compatibility include the
[Linux debug smoke check](3d-compilation.md). Its result is part of the
corresponding core proof when required.

Pure tooling changes use Linux and Windows tooling closure without compiling
unrelated Rust applications. Windows no-build tooling uses digest-bound Python
startup interception plus a required actual extensionless `cargo -V` probe;
this covers reviewed Python launch paths, not an OS sandbox or arbitrary native
or shell descendants. Process/helper changes add an explicit application
producer and real boundary owners. Semantic Rust/content changes add Linux
deterministic workspace Rust/Service coverage and affected debug/release process
boundaries. The registry's explicit `requires_apps` and `requires_rust` decisions
control these choices; an empty test list is not permission to skip a build or
claim a missing lane passed. Unknown dependencies still escalate.

The selected plan binds policy version, exact checked-out source/tree, current
independent discovery, changed paths, contract reasons and required lanes. PR
scope covers both branch changes from the merge base and the synthetic-merge
delta; supported main pushes cover the complete before/after range. A caller
cannot substitute an arbitrary narrow file list. Missing/shallow/ambiguous Git
history, unsupported events, unknown paths/owners/dependencies, invalid discovery
or missing fixed witnesses select full coverage or block qualification. New owner
registrations require review, not an automatic allowlist refresh to turn CI green.

Changes to verification controls, ownership/planning/receipt code, workflow,
Cargo/toolchain/features or build configuration force exhaustive PR execution.
The process harness is not such a control. A harness change selects every
process test on both debug platforms and in Linux release. It also selects the
Linux Rust/Service lane, because the Service contract tests import the harness.
The Windows release Python shards and the Windows and release Rust partitions
remain with the exhaustive cadence; Rust suites do not use the harness. The
selected Windows lane then runs the whole Windows debug inventory unsharded, so
its limit is 80 minutes.
An otherwise-full main push has only the narrowly proven exception below. Other
reviewed domains expand to their explicit broad/extended owners: topology and
paid discovery retain full ordinary routes; persisted authority/growth retain
replay and earned-route owners; transport retains real pressure/recovery owners;
optimized/performance behavior expands release coverage. Consult the registry
rather than guessing from file names. A reviewer can require more coverage for a
new cross-feature contract or uncertain semantic dependency. No override may
narrow a mandatory plan. This testing-regime rollout itself requires full CI.

The registry also records reviewed literal script references
(`PATH_REFERENCE_EDGES`): control and observation path lists, verifier and CI
launches, and test fixtures that read or name a script. Each edge makes its
consumer depend on the named file, which can only widen selection. A tooling
test fails when a script gains an unreviewed reference, so it gets reviewed in
the change that adds it rather than costing later PRs a full matrix. The
scripting crate selects Rust, applications and both long routes. Reviewed
protocol modules that carry observation, history, envelope or attachment
shapes are classified as route wire until a representation review narrows
them. TLA+ models under `specs/tla/` need only the tooling baseline, because
no CI step runs TLC.

Selected execution is a deliberate tradeoff: an unrelated regression outside its
mapped contracts can be found later by the exhaustive cadence. Fixed smoke is
not equivalent to the long earned or dark-maze routes, and independent discovery
proves inventory accounting, not the completeness of assertions. Preserve all
full tests until a separately reviewed replacement demonstrates assertion parity,
intended bug detection and every unique process/native/durability boundary.

A release candidate requires exhaustive qualification; do not infer a fresh full
run from selected or inherited post-merge assurance. Manual full verification remains available before publishing
a release, and release-event CI also uses full mode.

All active selected and exhaustive CI lanes execute fresh tests. The retired
pass-adoption and corrective-head machinery is removed, not kept as a dormant
alternate gate; Git history retains the experiment. The separate exact-tree
post-merge mode below does not revive those generic reuse paths. A binary artifact is reusable
code, not test evidence. Qualified ordinary
application builds may be shared between compatible consumers; Service-feature,
test, benchmark and ordinary application recipes are not interchangeable. Bind
source, toolchain/target/profile/features, build recipe and executable bytes before
launch. Missing or mismatched inputs must not silently select an older executable.

#### Periodic verification during migration

The standalone advisory scan runs by manual dispatch through
[`dependency-advisories.yml`](../../.github/workflows/dependency-advisories.yml).
It runs one Ubuntu job with a ten-minute timeout and the same pinned cargo-deny
action and root workspace advisory policy as core CI. A failure remains a failure;
there is no PR-style warning-only override. It checks the root workspace dependency
graph, not the independent 3D workspace. The scan builds no application, runs no
test suite and produces no test qualification or post-merge seal. Its job summary
states that boundary. Dependabot cadence and security-update handling are unchanged.

Core CI has no automatic exhaustive schedule during migration. Keep periodic
complete checks on the development machine with `python scripts/verify.py full`
and record the actual platform, profiles, toolchain, failures and missing coverage.
A local Windows result does not establish Linux qualification or the independent
3D suite. Use core CI's `workflow_dispatch` for a deliberately requested hosted
full matrix; published release events and risk/control changes also retain full
qualification. None of the test owners, native witnesses or required PR/main
aggregates are removed. Newly discovered full-suite failures feed back into
ownership under [failure feedback](#failure-feedback-and-escalation).

Actions remains disabled during local migration preparation. These workflow
definitions do not authorize enabling it, uploading source or dispatching a run.
No periodic local or hosted full run is implied merely by updating this policy.
Reintroducing an automatic exhaustive cadence requires a separate budgeted decision.

#### Exact-tree post-merge assurance

[`ci_postmerge.py`](../../scripts/ci_postmerge.py) retains its otherwise-full
ordinary-main-merge optimization. The distinct selected/native contracts in
[`ci_contract_reuse.py`](../../scripts/ci_contract_reuse.py) extend exact-tree reuse
without promoting their evidence into a full seal. Prose main pushes, PRs, manual
full runs and release events keep their normal policy. The full assurance label
remains `prior-exact-tree-full-plus-fresh-main`, never `exhaustive-matrix`.

A full PR can publish a qualification seal only after its required full groups
and both aggregates pass. The resolver accepts only the merged PR's newest
canonical successful run, completed before the merge and within 24 hours. It
independently checks complete GitHub job/artifact metadata, the digest-bound seal,
repository, exact tested and merged trees and parents, workflow bytes, policy and
current discovered inventory. All actual Rust/Cargo role identities must
agree; scope resolves the current compiler, and fresh integration rechecks it.
Missing, expired, ambiguous or mismatched evidence keeps the ordinary full plan;
there is no search for an older green run or arbitrary user-supplied proof.
Selected, prose-only and inherited post-merge results cannot produce a full seal
or chain qualification into another tree/run.

Main still runs fresh repository tooling, blocking dependency advisory checks,
a Linux debug application build, unfiltered protocol/client-common tests with
the required test-support feature, all currently discovered pure tests, and the
two fixed paired-stair and journal-only exploration persistence witnesses.
Both platform aggregates require the proof and complete fresh-main evidence.
They do not claim that Windows, release or the full process matrix executed again.
Before retaining coverage, scope encodes the plan compactly and checks it
against the smoke and aggregate readers’ byte limit. A plan that still exceeds
that limit keeps the normal fresh verification lanes.
Once the post-merge plan is selected, a failed/missing smoke result blocks its
gate; it is not silently turned into a pass or an older result.

This trades a redundant identical-tree matrix for explicit prior coverage and
fresh integration. It does not remove full tests or change release/full-run
requirements. Hosted proof acceptance and runner-hour savings must be measured;
local proof fixtures alone do not establish either.

Selected proof additionally binds the independently recomputed lane/test union
and actual per-lane compilers/configuration. Native proof requires all four clean
PR roles, then a fresh real Linux native witness on main. The new proof kinds
reject mixed attempts and install the sealed numeric compiler on main. Failure
or absence retains their normal fresh plan; failure after admitting reuse blocks
the required checks. [Proof reuse](ci-proof-reuse.md) records source/assertion
ownership, command/log/result validation, fork/cancellation handling and limits.

#### Explain a local selection

To inspect a proposed affected plan without building or running tests:

```sh
python scripts/ci_test_plan.py --base origin/main
```

Use an available, reviewed comparison ref. The explanation includes branch
changes from its merge base and tracked staged/unstaged changes; untracked source,
unavailable discovery or uncertain ownership conservatively produces full mode.
Inspect the reasons, contract IDs and exact lane test IDs rather than only the
mode. The output is explicitly `local-proposed-plan-not-qualification`: its HEAD
identity does not certify dirty inputs, it runs no tests, cannot set CI job
outputs, and does not satisfy the risk-based local checkpoint or any required
CI gate. A proposed full CI plan does not itself require duplicating it locally.

The optional `--output` chooses a local destination; the default stays in the
gitignored verification area. In CI, `python scripts/ci_test_plan.py` derives
scope from the trusted event and checkout rather than that local base argument.
[`ci_selected.py`](../../scripts/ci_selected.py) executes each required lane and
reconciles fresh receipts against a newly computed canonical plan. Use the
workflow's exact lane commands and environment for qualification; a hand-edited
JSON plan or a local explanation is not an accepted substitute.

#### Qualified application artifacts

[`ci_binary_artifact.py`](../../scripts/ci_binary_artifact.py) transports ordinary
application binaries within one reviewed workflow/run/attempt. Its manifest and
minimal executable archive contain the server, scenario/arena tools, and headless,
Text and ASCII clients. They do not bundle a Service host, Cargo cache, benchmark
examples, system runtime libraries, or proof that tests passed.

The producer uses a fixed ordinary-application recipe. Validation binds the clean
source SHA/tree, Rust/Cargo/native target, profile and fixed flags/features,
runner OS/architecture/image family and workflow identity; it checks exact archive
membership, regular-file constraints, bounds and per-executable/archive hashes.
The consumer gets only the validated binary directory. Missing native libraries
still fail at actual launch; there is no hidden Cargo fallback or substitute
older executable. The trust boundary is the same-workflow reviewed producer, not
a signature or independent attestation. The fixed recipe also binds supported
tracked Cargo configuration; external ancestor/Cargo-home configuration and
unreviewed compiler/linker overrides are rejected, not silently normalized.

The v2 runtime policy permits only hosted image patch-version drift within
the same image family; independent hosted jobs cannot reliably pin a patch during
rollout. Source, toolchain, target, recipe, OS, architecture and run **attempt**
remain exact. Both bounded image-version identities are retained separately in
the consumer's validation log after successful smoke, bound to the exact producer
manifest bytes; the producer's identity is never rewritten. A consumer-only retry
cannot accept an artifact from an earlier attempt: rerun the producer and its
dependent consumers together rather than relaxing those identity checks.
Mismatch diagnostics name only fixed, reviewed context fields.

An unrelated **full-mode** job retry may retain the already-successful Windows
execution cohort from the same workflow run and source. The aggregate requires
successful producer and shard matrix results plus six unique, success-only role
outputs (two producers and four shards), all naming one positive origin attempt
no later than the current attempt. It downloads only that exact cohort and checks
source/run/origin identity, complete fresh execution receipts and the independently
discovered current test inventory. Missing or mixed outputs or missing/invalid
evidence fail closed; there is no artifact search or older-cohort fallback. The
result records the original execution attempt separately from the aggregation
attempt, not a new execution claim. Selected-mode receipts do not use this path.
A newly rerun consumer still needs binaries from its own attempt; rerun the whole
producer/consumer cohort when necessary rather than mixing attempts.

CI consumers require `validate --smoke` before application tests. It exercises
five binaries' actual `--help` entry paths plus
`tor-scenario check scenarios/two-room`, comparing its result with the checked-in
certificate. Shared Windows producers also validate a fresh transport copy and
run these probes before uploading the original bundle, without another build.
Same-family compatibility is not a guarantee about every runtime dependency:
these noninteractive probes do not prove sockets, graphics or gameplay. Fresh
application tests still own those boundaries, and a missing runtime or failed
probe remains a hard failure, never an implicit rebuild or fallback.

The required Linux application producer supplies this artifact to Linux debug
Python; it shares the deterministic Rust owner when that coverage is required.
Selected Windows debug and Linux release keep their builds co-located. In the
full matrix, one ordinary application producer per Windows profile serves both
Python shards; independent Rust jobs do not wait on that producer. Preserve
Service-feature separation and actual client smoke tests after validation. A
shared build saves only work it actually replaces: measure build, transfer,
validation and runtime costs together before claiming an improvement.

#### Failure feedback and escalation

- A failed selected owner blocks its gate. Diagnose the earliest actual contract
  failure and keep the original result; do not normalize it away with deadlines,
  retries, stronger fixture actors, changed seeds or weakened assertions.
- A failed selected stage prints its failing test IDs and a bounded traceback
  tail of each in the job log, as the full verifier does, and on GitHub Actions
  also records each as an error annotation on the check run. The complete stage
  log stays in the lane's evidence artifact. To retry a selected run, use
  **Re-run all jobs**: a failed-jobs rerun cannot start the Linux debug Python
  lane, whose application artifact is named for the producer's attempt, and the
  aggregate requires every lane's receipt from the same attempt.
- On a local or hosted full failure, identify the responsible contract and whether the
  earlier selected plan should have included it. Preserve the failing evidence,
  assign the correction, and do not rely on that affected fast-path mapping until
  the missing edge/regression is fixed or exhaustive coverage is required for it.
  This feedback is currently maintainer-enforced: the planner does not query prior
  periodic-full health or automatically suspend selected mode. Before merging affected
  work, the maintainer must resolve the failure or require a fresh exhaustive run
  covering the affected ownership; a selected pass alone does not clear it. An
  infrastructure failure is not a behavioral pass or a reason to delete an owner.
- Add a cheap independent regression where it proves the defect, plus the unique
  real boundary witness where needed. A setup error is not an intended first-red.
  Selection defects need positive and negative change/ownership cases as well as
  exact selected-result accounting; test-count equality alone is insufficient.
- Record diagnosed outcomes in the [test-effectiveness ledger](test-effectiveness.md),
  including stale/unupdated tests and unresolved failures. Do not credit a setup
  failure as catching the later production behavior or multiply one defect by
  repeated jobs. Use the evidence to improve fixtures and selection, not to
  weaken security, strict decoding, rejection or native assertions.
- Recheck the exact final plan after source/control changes. Report selected and
  deferred coverage, full-cadence failures and local environment limitations.
  Main's selected pass does not close a separate failing exhaustive run.
- Compare updated cost only on compatible source/toolchain/runner/cache conditions.
  Include build/transfer overhead and both latency and runner-hours; timing hints
  may reorder work, never decide whether an assertion is required.

### Prose-only documentation changes

The shared predicate in [`scripts/ci_scope.py`](../../scripts/ci_scope.py) allows
only root `README.md`, `AGENTS.md`, `CONTRIBUTING.md` and Markdown below `docs/`.
It excludes `docs/reference/protocol.md`: its wire examples are inputs to real
Rust decoder tests. Code, tests, scripts, workflows, configuration, dependencies,
assets, executable files, symlinks and unknown paths are not prose-only; they
require the normal risk-based planner or its conservative full fallback.
Windows-reserved or ambiguous names also select full: prose paths use simple
lowercase components without spaces or trailing dots, except exact `README.md` files.
Add any new executable documentation input to the shared exclusion map when introduced.
The classifier itself and workflow changes therefore run full CI.

Before a local documentation-only push, inspect the entire proposed change,
including staged, unstaged and untracked files and both sides of renames, against
that predicate. If every change is ordinary prose, run these checks instead of
the Rust-building quick/push/full tiers:

```sh
python -m unittest discover -s scripts -p test_documentation.py -v
ruff check scripts
actionlint
```

CI checks the exact checkout and complete Git history. PR classification covers
both the whole branch from its merge base and the actual synthetic merge delta;
push classification covers the complete before/after range. Renames are compared
as deletion plus addition, so renaming code into Markdown cannot hide it. Empty,
missing, shallow, malformed, oversized or ambiguous evidence selects full CI.
Manual core runs and release runs remain exhaustive. The separate manual advisory
scan supplies no documentation or test qualification.

The documentation/link suite and tooling lint still gate prose-only CI. Only a
successful scope/documentation job may intentionally skip dependency and full
matrix jobs. The existing required `Rust (windows-latest)` and
`Rust (ubuntu-latest)` aggregates validate the selected path: they require those
intentional skips plus successful documentation/tooling checks, or successful
completion of every lane required by the canonical non-prose plan. Unexpected skips, cancellation and failures do
not become a successful documentation gate. Dependency jobs retain their existing
full-run advisory/policy rules. A prose-only pass is not full-matrix evidence and
cannot qualify later application changes or exact-tree full-run reuse.

### Full CI partitions

In exhaustive mode, CI runs four independent profile jobs on Linux and six on
Windows, selected with
`full --ci-profile debug|release --ci-partition rust|python`:

| Profile | Partition | Complete coverage |
| --- | --- | --- |
| Debug | Rust | Formatting, workspace all-target Clippy, the isolated simulation fixture gate, architecture checks, warning-free rustdoc, workspace Rust tests including doctests, and production Service contracts via `service_contract_ci.py` |
| Debug | Python/native | Every `test_*.py` suite, including tooling and actual-process/native acceptance |
| Release | Rust | Release workspace Rust tests including doctests, and production Service contracts via `service_contract_ci.py` |
| Release | Python/native | Every `test_*process.py` suite, including native acceptance |

Each Windows Python profile uses two isolated jobs with `--ci-python-shard 1|2`.
Whole test modules (including fixture and native owners) belong to one shard;
the exact union retains every current profile test, including newly discovered
modules. Each profile has one separate ordinary-application producer whose
validated artifact serves both Python shards. Each shard retains two headless
workers, a serialized native lane and the 40-minute job deadline; every selected
test still executes freshly. Artifact/receipt names include the run attempt.
The Windows aggregate independently discovers the current full inventory and
requires both successful, complete, source- and profile-bound receipts for each profile. Missing, cancelled,
failed or incomplete shards fail the gate. Shards cannot adopt unsharded prior
results. The workflow is the authoritative full job inventory; selected-mode
lanes never stand in for a missing full partition.

Linux debug Python likewise uses two isolated module-owned shards, each with
its own ordinary application/compiler build and the unchanged 40-minute deadline.
The Ubuntu full-mode aggregate requires their same-source, same-run, same-origin-
attempt receipts and independently checks their exact inventory union. Both
success-only shard attempt outputs and distinct tested-compiler fingerprints are
required; a mixed or incomplete cohort cannot qualify. Linux release Python
remains one complete owner. No assertion or per-test time limit changes with the
split, and selected/prose-only modes do not substitute for full shard coverage.

`--ci-partition` requires both `full` and an explicit `--ci-profile`. Each
partition selects complete coverage without consulting Git merge history.
Stages have explicit owners; an unclassified new stage rejects partition
planning rather than silently omitting coverage. Every required test stage and
environment belongs to its complete partition. Python partitions need explicit
ordinary application/compiler prerequisites before discovery. Unshared plans
build them locally; full Windows shards use `--ci-binaries` to validate the
same-attempt producer artifact instead. Only those application build stages are
replaced, never test execution; corrupt/mismatched/missing artifacts fail rather
than fall back to a guessed executable. The dedicated local/full debug compiler
prerequisite remains when no qualified artifact supplies it.

Ordinary application artifacts deliberately exclude benchmark examples. Full
Windows shards and selected assurance lanes use a separate, profile-specific
locked build phase for the examples required by their independently selected
test IDs, before Python workers start.
Full Windows shard 1 currently needs the nine maintained examples; selected
lanes build only their actual owners' subset, and tooling-only lanes build none.
The phase is required in the plan and receipt, runs without competing test-worker
builds, and stays within the existing job budget. Each owner's original build
check still runs (normally a no-op), resolves Cargo's reported executable, and
retains all runtime limits and report assertions. Binary transport does not make
this compilation cost disappear or qualify benchmark execution by itself.

The active-mob workload adds two real-process owners in
`scripts/test_performance_process.py`, both in `PerformanceProcesses`:

- `test_active_mob_producer_proves_all_live_regions_and_replay` runs
  `active_mob_bench --steps 8` and validates the complete 100-AI/20-region report,
  exact movement count and replay/storage proof, without a wall-clock target gate.
- `test_active_mob_headless_smoke_preserves_activity_and_source_free_restart`
  runs stock server/headless applications for 16 paced moves and four burst moves,
  requiring actual movement, private population/activity proof, explicit save,
  source-free restart equality and cleanup. It never asserts the 60-second
  release load target. Explicit correctness smoke may use debug artifacts; full
  load acceptance remains release-only.

Both IDs map to the same deduplicated `active_mob_bench` prerequisite. Each owner
still resolves Cargo's reported example path independently of the ordinary
application bundle. Pure driver/report tests cover incomplete or passive
populations, timing and provenance validation, and causal failure/cleanup
receipts; these are not substitutes for the real-process owners. See the
[active-mob guide](performance.md#active-mob-workload) for timing boundaries,
finite smoke liveness budgets and release acceptance limits. No existing
process deadline, test selection or coverage exclusion is relaxed.

Service contracts belong to the Rust partitions: their wrapper uses the exact
host executable emitted by the successful Cargo test command. Python partitions'
`test_*.py` discovery does not select this suite. Local quick/push runs use the
same wrapper when their selected packages include `tor-server`.

Without `--ci-partition`, each `--ci-profile` selects its complete profile. The
ordered debug/release union is the local `full` plan. A CI run
does not certify a local run, and one partition never satisfies the full or
exhaustive merge gate. Python/native jobs retain the pinned Python interpreter and native
Windows or Linux Xvfb display in both profiles. Rust-only jobs need no display,
but retain the Linux libraries required to compile and link the ASCII crate.
Profile caches remain separate. Artifacts and verification log directories
identify their profile and partition. The required `Rust (windows-latest)` and
`Rust (ubuntu-latest)` checks require every profile/partition on both platforms
in exhaustive mode. A cancelled or unexpectedly skipped constituent cannot pass;
selected, prose-only and exact-tree post-merge modes have their separately
validated plans above.

Full Rust jobs retain 60-minute budgets except Windows release Rust, whose
75-minute job budget includes a bounded 70-minute verification step and time for
setup and evidence retention. That lane completed a 59.1-minute verifier but was
cancelled at its former 60-minute whole-job limit; completed test output does not
qualify a cancelled job. Other full-profile verification steps remain bounded at
60 minutes for Rust and 40 minutes for Python/native. Windows Python shard jobs
retain their existing 50-minute whole-job budget around the 40-minute step.
These are infrastructure ceilings, not promises of spare capacity or changes to
individual test deadlines. Use the [current cost baseline](ci-cost-baseline.md)
and measured selected/full runs to assess headroom; older timings do not prove
current workloads fit. Cancellation, missing outcomes and partial passes do not
satisfy a required plan. `verify.py` does not run actionlint, Ruff or cargo-deny;
these retain their separate workflow ownership and advisory policy.

The Python authoring tools call the authoritative Rust scenario compiler.
Local quick/push/full debug plans build all ordinary workspace binaries before the tooling
workers start: composed campaign/encounter owners also need `tor-arena`, the
server and clients, not only `tor-scenario`. CI profile partitions retain their
independent producers and exact-run artifact validation. Selected CI gives those owners explicit
application requirements even when their classes derive from plain `TestCase`;
class shape or a non-process filename does not prove a test needs no binaries.
`CampaignProcess` and `EncounterProcess` are explicit application owners; their
source fixture/controller classes remain pure. Unknown owners still require
exhaustive coverage rather than an automatic registry refresh.
The [53-class source/assertion review](ci-owner-review.md) adds 50 tooling owners
and three inherited application owners without removing any test methods or
fixed process/native/release witnesses. Whole-inventory regressions exercise
ordinary selected scopes and preserve exhaustive escalation for unknown owners,
ambiguous dependencies, deleted source and verification controls.
Unrelated pure-tooling and prose-only gates need no compiler. The adapter never
silently builds a binary or falls back to a Python resolver.

### Development loop

Before expensive executable linking, run formatting, applicable cheap schema or
fixture validation, and an affected-target compilation/lint preflight, such as
`cargo clippy -p tor-server --all-targets --locked -- -D warnings`.
Use `cargo check` when compilation alone is the useful diagnostic; do not repeat
already-qualified unchanged preflights merely to run both. A successful check
neither updates runnable executables nor replaces a behavioral test. A Rust
test-name filter reduces test execution, not compilation/linking of its test binary.


#### Fast local Rust feedback

Use [`scripts/feedback.py`](../../scripts/feedback.py) for repeated edits to one
Rust target. It explicitly enables incremental compilation in its child process,
even when the shell setup exports `CARGO_INCREMENTAL=0`, and uses a separate
gitignored target directory. It keeps the manifest's existing optimization
settings; it does not add a profile or change CI. The default is two compiler
jobs, with debug information disabled as in the verifier.

```sh
python scripts/feedback.py -p tor-simulation --test it --check
python scripts/feedback.py -p tor-simulation --test it --filter health::
python scripts/feedback.py -p tor-simulation --lib --filter health::tests::
```

Choose exactly one package and `--lib`, `--test NAME`, or `--bin NAME`. Omitting
`--filter` runs that target's tests; `--exact` selects one complete test name.
Use `--features NAME` (repeatable) and `--no-default-features` when the selected
target requires an explicit feature configuration; these are recorded in the receipt.
A filter still compiles the whole target. `--check` is compilation-only and
cannot be combined with a test filter. Do the affected preflight before expensive
linking; do not repeat an already-qualified unchanged preflight just for ceremony.
`--no-incremental` is an explicit diagnostic comparison override, not a gate.
The helper leaves its parent's environment and normal target directory alone.

This is **local feedback, not quick/push/full or CI qualification**. CI invocation
is rejected. Empty test matches fail rather than masquerade as behavioral success.
The printed local log directory contains receipts for the selected command, toolchain,
configuration, source hashes, executable hashes and observed test counts. Input
changes invalidate the result. The helper uses the verifier's existing ownership
lock; keep each target directory single-owner and do not change checked inputs
while it is running. This lock is per worktree; coordinate ownership explicitly
across worktrees. Retain the tested checkout: receipts contain hashes, not a
standalone copy of untracked files. These focused receipts do not widen test coverage or replace
an optimized/release/platform gate.

For Python-only Service fixture/assertion edits, use a qualified unchanged host
as described in [Service iteration](service-contracts.md#iterate-against-a-qualified-host).
Rust implementation, protocol, host or feature changes require fresh affected
build evidence.

A bounded Linux pilot on `dc28b060` (Rust 1.99.0, two jobs, workspace opt1,
dependencies opt2, debug information off) compared the same simulation `it`
health selection with incremental off/on. A production edit changed the living
health subtraction to checked subtraction with an invariant assertion; a test
edit added a wide-injury healing boundary case. Each edit was then reversed.
Source contents matched between configurations, and all six/seven selected tests
passed, with 779 others filtered out. The hot edit-to-result observations were:

| Edit | Incremental off | Incremental on |
| --- | --- | --- |
| Production change / reversal | 121.73 / 123.46 seconds | 14.48 / 13.34 seconds |
| Test change / reversal | 76.19 / 78.01 seconds | 2.97 / 3.08 seconds |

This is one target and two transitions per edit kind, not a workspace-wide speedup
claim. Initial executable construction took 123.36 seconds; warming the incremental
variant took 135.86 seconds with external dependencies already built. Those are
not matched cold-build measurements. The combined experimental target grew from
about 157 MiB to 1.19 GiB. Full qualification, other targets, Windows and release
costs were not measured by this pilot. Keep qualification at coherent checkpoints,
and budget for both the incremental cache and the later qualification build.

#### Broader checkpoints

The default is a **risk-based local checkpoint**, not a mandatory local broad
suite before every commit or push. Briefly identify changed contracts, their
existing/new test owners and the highest-risk interactions. Use the smallest
complete local evidence set that informs the change; report what remains for
required hosted CI. Coverage obligations apply to the whole change, not to
running every layer locally after each edit.

1. Run applicable formatting, cheap schema/fixture/certificate checks and
   affected-target compilation/lint before necessary expensive links. Choose
   `check` or Clippy for the useful diagnostic, not both by habit. Prose-only
   edits use the [documentation path](#prose-only-documentation-changes).
2. Establish the intended first-red regression, then collect failures from the
   affected owners and batch coherent fixes before rebuilding. Confirm valid
   positive fixtures before negative mutations; never weaken strict assertions
   to obtain green. Security, privacy, persistence and ordinary-actor witnesses
   remain independent.
3. Run affected unit/integration owners and the Service/real-process witnesses
   needed for changed boundaries, including older cross-feature invariants.
   Shared schemas, persistence, rules and toolchains need their affected broader
   owners, not just new tests. Select targeted release checks for optimized,
   timing or ordering behavior. Run affected extended-cost tests explicitly;
   `quick`/`push` exclusions do not prove those routes.
4. Build each required target/profile/configuration once per coherent checkpoint
   and [reuse qualified evidence](#verification-evidence-and-reuse) when all its
   relevant inputs are unchanged. Rerun changed/uncertain dependencies, not
   unrelated green checks. A Rust filter does not avoid its owner's link cost.
5. Before publication, summarize selected and reused checks, failures and exact
   deferred/CI-only coverage. Fix known failures; do not knowingly ship a broken
   test or hide unrun work. Let the canonical final-head CI plan supply required
   platform/profile/native and cross-feature qualification. Pending CI is not
   a pass, and merge still requires its complete gate.

Use `quick`, `push` or local `full` only when the additional checks address a
specific identified risk, CI is unavailable for a needed investigation, or the
maintainer requests them. State the reason and choose the smallest useful scope;
unknown local ownership first calls for investigation and a broader affected set,
not automatic repeated full suites. Unknown ownership still escalates the
canonical CI plan. Do not run quick, push and full back to back, restart a broad
suite after each fixture correction, or repeat already-qualified preflights merely
because a push is due. A failing broad run stays failed; close its affected
corrections with focused evidence and disclose the unrun remainder.

Keep the intended package/feature configuration consistent within a checkpoint.
Cargo workspace feature unification can produce different dependency graphs and
test binaries from a scoped package build; scoped evidence is not workspace
qualification. For a bounded no-run build, derive explicit library, binary,
integration and test-enabled example targets from Cargo metadata: default
`cargo test --no-run` also builds non-test examples. Qualified application builds
are required for process tests; `cargo check` does not update executables.

Focused commands use the existing suite, not a new weakened tier. For example:

```sh
cargo test -p tor-server --lib checkpoint_rejects_terminal_effects_on_expired_pause_metadata --locked
python -m unittest discover -s scripts -p test_intention_process.py -v
```

The discovery form makes the shared process harness importable. Verify registered
filters and nonzero counts; keep command output and exit codes in the gitignored
local log directory. Do not overlap builds, suites or performance measurements on
the development host. Keep native graphical tests serialized.

This default changes local execution cadence, not tests, runner exclusions,
required hosted coverage, security or native acceptance. It does not authorize
silently skipping methods within an invoked suite. Explicit local exceptions
remain limited to their authorized task/scope; use the existing
[graphical waiver mechanism](#focused-iteration-and-local-mouse-exception) when
applicable and record waived failures as such. Hosted CI rejects local waivers.
The exact-head canonical plan and both required platform aggregates remain
mandatory before merge; a selected result is not exhaustive qualification.

### Failure diagnostics and timing evidence

Diagnose the failing phase and supported contract before editing expectations.
Use fixture validation, actor capabilities, authoritative lifecycle/results and
retained traces to distinguish a production defect from invalid setup or a driver
that mishandles legitimate gameplay. Fix the responsible owner; documented fixture
isolation must retain a valid mixed-feature boundary witness. Do not automatically
weaken an assertion, grant capabilities, remove hazards or increase budgets to
make CI green. If semantics are unresolved, record the question for the contract
owner rather than encode a convenient answer in the test.

The verifier invokes `scripts/test_runner.py`, which preserves ordinary unittest
selection, assertions, failures and exit status. Each Python stage writes
append-only JSONL timing records beside its text log; reruns use separate files.
The same `TOR_TEST_TIMINGS` stream flushes a bounded `diagnostic` record as soon
as a failure or error is reported, before teardown and artifact retention. It
includes the test identity, exception type and traceback tail, with explicit
truncation when needed. Its `seconds` is elapsed time since the runner created
the result, including errors before a test starts. These records are separate
from the single final test outcome and do not change failure, skip or waiver
accounting.
Test durations include per-test setup and cleanup. Suite duration additionally
includes module/class setup; errors before a test starts appear in suite totals,
not as invented test executions. Shared binary builds have their own records. These
measurements are diagnostic evidence, never wall-clock pass/fail thresholds or a
reason to remove cases. The verifier also records machine-readable stage results:
`gate_passed` includes only explicitly authorized gate waivers, while
`clean_passed` requires every planned stage to pass without a waiver. Waived and
not-run stages are listed separately, along with the tier, profile and scope.
Deferred extended-cost process tests are listed in `deferred_process_tests`; a
`quick` or `push` pass never stands for them. An interrupted method is recorded as `interrupted`, never `passed`; an interrupted
suite has no successful suite result and cannot be reused as a completed gate.
Report measured Cargo compile/link elapsed time separately from test execution.
When only the aggregate Cargo interval is measured, label it compile/link; do not
invent separate compilation and linker timings. State any included setup or
cleanup, and distinguish summed test durations from elapsed suite wall time.

Failed actual-process tests retain their synthetic save, scenarios, captures and
process diagnostics: command/profile, PID/exit state, full stdout, separate stderr
and startup-stage JSONL. Successful synthetic directories are removed. Large
text logs may be losslessly compressed; saves are never truncated. When copying
to the artifact destination, large logs are compressed directly from the source
in bounded chunks, without another raw copy on disk. Saves, sidecars and other
files retain their bytes and metadata. The original remains available until the
complete staged directory is published; a failed transfer removes its staging
directory and leaves the source evidence in place.
Stopped-session rollover and live segmented capture have different ownership
proofs. At the fall-credit test's existing restart boundaries, retention first
requires every owned process to have finished stopping, a known child exit, a
joined reader and closed child/queue handles; it rejects unowned process
directories. Only then may the existing compressor replace complete logs after
verifying their decoded bytes and publishing the retained-log manifest. It does
not add gameplay stops, saves, waits or relaunches. See the
[fall retention guards](../../scripts/test_fall_credit_process.py) and their
[actual-caller regressions](../../scripts/test_fall_credit_retention.py).
A supervisor's disappearance alone proves neither those child exits nor capture
completeness. Never apply a stopped-only compressor to a live pressure session.

The slow-spectator pressure test opts only its normal player's diagnostic stdout
into 8 MiB lossless capture segments (`TOR_TEST_SEGMENTED_STDOUT_BYTES` in that
launch's harness-only `extra_env`). The option is removed before child launch.
The stalled spectator, network relays, wire-byte pressure formula, action counts,
20,000-turn bound and deadlines are unchanged. Complete-record FIFO publication,
Unicode output, consumed transcript offsets and full decoded evidence stay intact.
A separate compressor repacks only sealed byte segments with no producer writer
or FIFO/diagnostic reader; fsynced, atomically published manifests precede removal
of those segment originals. POSIX additionally fsyncs the directory. Windows does not expose that
directory-sync operation here: this is not a universal power-loss durability
guarantee. It never compresses a live raw segment, drops records or changes
client output flags.
Offline readers verify ordered segments and both compressed and decoded hashes;
source-reader failures and unjoined readers cannot mark a prefix complete.
Ordinary captures are unchanged.

Capture fixtures must satisfy the same owned canonical-directory contract as real
process launches. Canonicalize a test-owned temporary directory once at the
fixture boundary; do not weaken storage's alias, symlink or root-identity rejection
to accommodate a platform's temporary-path spelling. Test both the valid adapter
and raw noncanonical rejection without writes.

Keep each stream's byte contract distinct. Ordinary stdout explicitly writes LF;
segmented stdout preserves UTF-8 LF bytes and logical offsets. The existing
separate stderr text writer uses native newline translation, so its exact-byte
oracle uses the platform newline. Exercise real LF and CRLF text writers while
retaining the complete stdout/FIFO/archive assertions; normalizing all output
would conceal a broken exact-byte capture contract. These boundaries are covered
by [the capture tests](../../scripts/test_segmented_process_capture.py).

Only per-segment staging is bounded: an arbitrarily fast producer, slow storage
or incompressible output can still exhaust total disk space. Keep the existing
free-space guards; compression is not permission to relax them. Compression can
change scheduling, so pure capture tests do not substitute for the actual unread
spectator connection/stall/disconnection assertions. Retained manifests and
segments are part of the process diagnostics, not a new gameplay save format.

Repeated earned-route attempt snapshots use lossless compact JSON. Every full
snapshot, checkpoint, byte limit, flush/fsync and atomic replacement remains;
only whitespace changes, not report fields or qualification evidence.
During verification, these artifacts belong under that run's log directory so CI
uploads them with the logs (`TOR_TEST_ARTIFACTS` supplies the destination). Direct
runs print their retained directory. Ordinary process waits retain their default
15-second deadline and enforce elapsed time even with queued output or a slow
predicate. A bounded diagnostic tail points to the complete output. Startup
breadcrumbs identify scenario selection, journal locking/opening, replay,
simulation creation and listener readiness. A timeout is still a failure: a
missing or slow breadcrumb does not establish a root cause by itself.

Native input acknowledgement is not necessarily completed gameplay: ordinary
ASCII UI checks may intentionally stop when an intention starts. Tests that send
sequential gameplay commands use `ascii_input_completion(..., wait_for_ready=True)`
to wait for readiness after active preparation, queued/started intentions and
recovery. Paused work and death remain observable. Keep the enclosing action and
wall-time bounds; do not cover a readiness race by adding unbounded input retries.

Use `native_press(window, native_keys(window), name, reported)` for sequential
genuine key presses. It waits for the presented input acknowledgement, posts
key-up and waits for that press's fresh native-release diagnostic within the
same deadline. Posting a key-up does not prove the native window consumed it.
The client confirms a stable released level before the helper repeats a key.
The helper returns the latest actual presented frame observed through release,
preserving simulation/readiness progress that arrives during the wait. Its
default still permits started work; use `wait_for_ready=True` for sequential
gameplay. Cleanup attempts key release without masking an earlier failure.
Raw `native_keys()` remains available for held modifiers and specialized input
tests. Its portable `PageUp`/`PageDown` names map to Windows extended navigation
keys and X11's `Prior`/`Next` keysyms. These diagnostics do not inject input,
redraw idle frames or replace the genuine native acceptance tests.

Opt-in save-worker barriers make responsiveness tests prove that a writer is
held before the foreground request completes. These hooks are inert without the
explicit test environment and have a 30-second watchdog with observed entry and
exit. Mixed headless/native test modules use separate classes so a focused
headless check does not require a display. The barriers do not change the
normal save/durability contract. Preserve the failing save before cleanup; do not
issue an extra save after a test fails merely to shut the process down.

When a test compares images or asserts that nothing changed, include a positive
control proving the relevant content/path was exercised. An absent frame or
expired transport wait is not evidence of rejection. Keep resource bounds,
version rejection and independent reference oracles when consolidating setup.

### Verification evidence and reuse

A successful full run can cover narrower local checks without an additional
push-tier run only when the tested inputs, toolchain, build profiles and test
configuration are unchanged. Neither run is a prerequisite for the default
risk-based local checkpoint. Record the checkout commit, uncommitted changes,
relevant environment/configuration,
commands, profiles, exit codes and log location, plus the binary paths and content
hashes for executable-dependent evidence. Reuse requires identical relevant
source, fixtures, configuration, toolchain and qualified binaries; an unchanged
binary alone cannot qualify changed source. A commit that only records exactly
the tested file contents does not invalidate the evidence.

Give each live worktree its own `CARGO_TARGET_DIR` in a private build directory.
Assign one exclusive owner to each target directory. Hand off the source snapshot,
active command/session and target explicitly; do not start another build or edit
relevant source, fixtures or configuration until the owner confirms completion
of the current build/test checkpoint. Other workers can review or prepare patches
outside the checked inputs meanwhile. Do not duplicate full target builds across
workers, including in separate target directories, for the same checkpoint.

If a disk-bounded environment explicitly hands a shared warm target between
worktrees, retain the outgoing source-input manifest and compare it with the
receiving checkout before reuse. Cargo can otherwise mark an older workspace
variant fresh when the receiving files predate the cached artifacts. Refresh
only changed local input mtimes (including an owning crate input when a source
file was removed), preserving before/after content hashes and protected binary
copies. Confirm that Cargo rebuilds the affected crate/dependency boundary. Do
not broadly delete warm caches or substitute a full test run for this freshness
guard; qualify the changed contracts through their normal focused checks.

A pre-overwrite artifact inventory must include ordinary application outputs,
normal examples and binaries supplied through `CARGO_BIN_EXE_*`, not only test
executables. Cargo may build these for integration tests even when they are not
selected test targets. Record exact profile/features and source provenance;
matching package names or old fingerprints do not prove that the same executable
exists or is independently retained.

For a no-build process selection, inspect transitive launch helpers as well as
test methods. `TOR_TEST_BINARIES` prevents the ordinary harness's build fallback,
but is not a universal build prohibition: the
[benchmark helper](../../scripts/performance_process_support.py) builds examples
explicitly. Classify those owners separately before launching a bounded suite.
Any permitted compiler version/metadata query must be distinguished from a build;
do not count a guard-refused launch as gameplay failure or a successful test.

Determine run status from the owned process session and saved completion/exit-code
receipts. A process list from another shell or container may be isolated; absence
from `ps` proves neither completion nor failure and does not justify a replacement
build. If the owned status is unavailable, report it as unknown. Filtered regression
runs must verify the intended test names and a nonzero matching count; an exit code
of zero with no selected tests is not verification evidence. Report wrong-filter
or zero-test runs, fixture/setup failures, infrastructure failures, blocked and
unrun checks separately from behavioral failures and passes; none proves the
intended regression was exercised.

Do not infer validity from a timestamp, a previous green result or a matching
branch name. Source, tests, fixtures, scenario packages, generated certificates,
lockfiles, build configuration or toolchain changes invalidate affected evidence;
rerun affected local checks and the required final-head CI gate after changes
to their inputs. Failed, incomplete, waived or targeted runs do not count as a successful full run. Report waivers
separately; they do not remove ordinary CI coverage.

A superseded CI run may be canceled, but preserve its partial, failed, canceled
and not-run results accurately; it is not a qualification pass. Cancellation
must not obstruct the newer run. The required gate selected for the final head
must still pass.

At the same local stable checkpoint, a narrow correction does not require repeating
checks whose complete source, test, fixture, dependency, toolchain and configuration
inputs remain unchanged. Record the original immutable state, the corrected state,
content hashes and the dependency-based affected set. Rerun the changed behavior
and its affected checks, and identify targets the earlier run did not reach.
Complete those locally when the justified local scope still requires them;
otherwise report them as CI-only, pending required hosted qualification. Preserve
the original failed or interrupted result unchanged. A separate coverage ledger may reconcile completed, input-qualified checks with the fresh
results; it must identify every required target and explicitly retain any local
waiver. It is not a claim that the original gate passed. Failed checks, newly added
tests, uncertain dependency boundaries and missing targets cannot be covered by
reuse. Broaden verification whenever the changed boundary requires it. The exact-head canonical CI plan remains mandatory before merge; reuse cannot
turn selected evidence into an exhaustive result.

This permits rapid focused iteration without automatically rerunning a broad
local gate after each narrow commit. Use a broad local checkpoint only for an
identified risk or maintainer request, then close corrections with the smallest
complete affected evidence set. Reuse is not needed to invent a broad local gate
that the risk-based default does not require.

The final commit must pass every lane of its canonical selected or exhaustive
CI plan. Evidence reuse does not remove, ignore or permanently exclude tests, and
only an exhaustive plan proves the complete Windows/Linux debug/release matrix.
Active CI executes fresh lanes; a local reuse ledger is not its substitute.
Separate test replacements require the reviewed parity evidence described in
[contract ownership](#contract-ownership). Changes to harness parallelism, timing
or test selection need their own reviewed implementation and tests (`test_parallel_tests.py`,
`test_verify.py`); this policy does not silently change the runner or CI.

When a feature is implemented or a bug is fixed, add its tests to the suite
in the same change, at the layers described in
[required test layers](#required-test-layers) and
[bugs and regressions](#bugs-and-regressions):

- **New feature:** add or extend tests at the owning production boundaries,
  preserving externally observable acceptance behavior and unique real-application
  guarantees under [contract ownership](#contract-ownership).
- **Bug fix:** a regression test at the lowest layer that reproduces it,
  confirmed to fail before the fix, plus the affected acceptance evidence
  required by [bugs and regressions](#bugs-and-regressions).
- **Latency-sensitive behavior:** extend the performance workloads and
  contracts (see [performance testing](#performance-testing)).

The debug plan also invokes the simulation fixture contract in an isolated package
command, so another workspace member cannot hide missing fixture dependencies.
The full workspace still runs the fixture assertion in both profiles.

Simulation's internal fixture helper is private and `cfg(test)`-only. External
integration fixtures parse the bundled TOML with a dev dependency and call the
public production `Ruleset::validate` API. In particular, `tor-test-support` must
not enable a simulation fixture feature: that previously changed the production
simulation library's feature identity when moving from isolated simulation tests
to workspace tests. Keeping parsing in the test binaries removes that source of
feature churn without adding crate edges or bypassing validation. It does not
promise identical artifacts across every command (other dependencies and profiles
still matter), and no numerical build-time saving is claimed for this change.
The manifest boundary has a regression in `scripts/test_check_architecture.py`;
`simulation_slice` checks the local fixture document and invalid-bound rejection.

Put new Rust integration tests in the crate's single test binary
(`crates/<crate>/tests/it/`) as a module listed in `tests/it/main.rs`. Put new
process tests in `scripts/test_*_process.py`, where every tier finds them
automatically. A process test for a new client binary also needs an entry in
`verify.py`'s `CLIENT_BINARIES`, and `scripts/test_verify.py` must cover it.

Use the [pinned Python environment](setup.md#python-test-environment)
for both the verifier and direct Python tests. With it activated:

```sh
python scripts/verify.py quick
python scripts/verify.py            # push tier
python scripts/verify.py full --rerun-failed
```

The local default comparison base is `origin/main`. Fetch it before verification,
or supply `--base` with an available reviewed baseline. CI profile options are
partition selectors, not a local shortcut around missing setup.

JSON fixtures and other non-Python inputs under `scripts/` conservatively select
the process suite. The protocol reference is an explicit input to the Rust real-
decoder documentation tests, so changing it selects `tor-protocol` and its reverse
dependents even though ordinary prose changes are inert for Rust selection.

The affected packages are the changed crates plus every workspace crate that
depends on them. Shared inputs (`Cargo.lock`, toolchain, scenarios) and any
path the script doesn't recognize select everything, so a tier can run more
than it needs but never less. `push` runs debug Rust tests for every affected
package. `quick` runs them only for the directly changed packages; their reverse
dependents get all-target Clippy in `quick` and their tests in `push`, and the
summary names them. Shared inputs still select every package in both tiers.

In `quick` and `push`, a change to a client, or to a process-test module or
helper script, runs the process tests that can reach it. A client counts only
when the change edits it directly: one reached through reverse dependencies (a
protocol change reaches every client) is the broad case below. A change that can
reach every process test (a runtime crate, scenarios, shared script data or the
test infrastructure) runs those plus the smoke set, `SMOKE_PROCESS_TESTS` in
`verify.py`: fast suites that start every client and cover movement, items,
doors, intentions, checkpoints and package loading. `full` and full CI always
run every process test. Local tiers are feedback filters, not the canonical CI
assurance plan. Both required platform aggregates must validate that final plan
before merge.

#### Extended-cost process tests

`quick` and `push` defer extended-cost process tests to `full` and CI. The set is
the reviewed `EXTENDED` routes in `ci_test_contracts.py` plus `LOCAL_EXTENDED` in
`verify.py`: tests measured at two minutes or more in a local debug run, such as
the performance tests that build release benchmark examples. Deferral changes
when a test runs, never whether it exists or what it asserts. CI selection is
unchanged: `LOCAL_EXTENDED` tests remain ordinary CI owners, and CI selects the
reviewed `EXTENDED` routes by domain as before.

Deferred tests leave the runner's selection before it is recorded (`--exclude`
in `test_runner.py`), so they are neither run nor reported as skipped. Every
deferred ID is printed, written to `summary.txt`, and recorded in the selection
receipt and as `deferred_process_tests` in `summary.json`. A name that no longer
matches a loaded test fails the step, and CI rejects the option. A change that
edits a test module runs all of that module's tests. Pass `--with-extended` to
run the deferred tests locally, for example when a change targets one of their
routes. Add a test to `LOCAL_EXTENDED` only with a measured duration.

### Parallel test execution

The Python steps run in parallel through `scripts/test_runner.py --workers N`
([`parallel_tests.py`](../../scripts/parallel_tests.py)). The verifier picks
`N` from the CPU count and free memory (`--test-workers` overrides it; `1`
runs serially). Parallelism changes when tests run, never which tests run or
how they are counted:

- Each test runs once in a fresh worker process. A class or module that
  defines its own fixtures (`setUpClass`, `setUpModule`) runs as one batch;
  other tests are scheduled individually, and short ones are packed together.
- Classes with `graphical = True` run one batch at a time in their own lane,
  alongside the headless workers, so native windows never compete for input.
- Test modules the change touched start first, then the longest tests, using
  [`test_durations.json`](../../scripts/test_durations.json). Durations only
  order the work; they never select tests or set deadlines. Refresh them from a
  run's timing records with `python scripts/verify.py ... --record-durations`
  or `python scripts/parallel_tests.py <timings.jsonl>...`. The verifier's
  summary also lists the five slowest tests of each Python step. Supply the
  Windows/Linux debug/release timing files together: each test's slowest
  passed observation in that refresh wins, independent of file order. An
  observed test replaces its previous hint; absent tests retain their hints.
  Refresh after adding expensive acceptance tests rather than leaving them at
  the three-second unknown-process estimate. Before publishing, check that
  the longest new methods become standalone early batches; retain the exact
  selected test IDs, fixture grouping and graphical lane isolation.

  The [PR 122 measurement](https://github.com/KCall360/thresholds-of-ruin/actions/runs/38718998419)
  illustrates why: an unrecorded 845-second Windows earned-route method was
  packed into a late 75-method batch. Updating ordering hints does not remove
  that acceptance or reduce its deadline. Its actual CI wall-time effect must
  be measured; summed test durations are not elapsed runner time.
- The output keeps unittest's `FAIL:`/`ERROR:` lines and ends with one
  `Ran`/`OK`/`FAILED` summary whose counts match a serial run. A run succeeds
  only when every selected test has exactly one result (or, with fail-fast, is
  reported as not started). A worker that cannot launch, exits without
  recording a test, leaves truncated or malformed records, reports a duplicate
  or foreign result, lacks exactly one suite summary consistent with its
  records and exit status, or exits with failure although its results passed fails
  the run with a `BATCH ERROR` line, and any unrecorded test fails visibly with
  its own `ERROR:` line. Timing records from
  every worker are merged into one file that ends with one suite record, so
  waiver accounting and `--rerun-failed` work unchanged.

Process tests must therefore not depend on each other's order or share mutable
state outside their own directory; the harness already gives each test its own
directory, save and server port. `verify.py --fail-fast` stops starting tests
after the first failure for quicker local feedback; such a run never satisfies a
gate unless everything ran and passed.

The script chooses `CARGO_BUILD_JOBS` from free memory, refuses to start while
another cargo or rustc process is running, and never overlaps its own steps.
`--rerun-failed` reruns failed Python tests once. The step stays failed, and
the summary says whether the rerun passed, so an intermittent failure is
visible instead of hidden.

A lower tier never replaces a higher one when that one is required, and no tier
replaces CI. The canonical plan must pass on the final commit before merging;
when it requires exhaustive mode, the full Windows/Linux matrix below remains
mandatory. These individual commands are diagnostic references, not a replacement
for the verifier or its required stages.
The `full` tier includes:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked --features tor-server/service-contract-host -- -D warnings
python scripts/service_contract_ci.py --profile debug --workspace
python scripts/service_contract_ci.py --profile release --workspace
python -m unittest discover -s scripts -p "test_*.py" -v
python scripts/check_architecture.py
```

Also build the API documentation with warnings denied, as CI does:

```sh
cargo doc --workspace --no-deps --document-private-items --locked --features tor-server/service-contract-host
```

Set `RUSTDOCFLAGS=-D warnings` first (`$env:RUSTDOCFLAGS = '-D warnings'` in
PowerShell). To run the process tests against optimized binaries, set
`TOR_TEST_PROFILE=release` and run `python -m unittest discover -s scripts -p "test_*process.py" -v`.
Python is used only for development checks.

The tooling and dependency checks use tools that aren't part of the Rust
toolchain. Install the pinned versions from
[`.github/requirements-lint.txt`](../../.github/requirements-lint.txt), and
`cargo-deny` with `cargo install cargo-deny --locked`, then run:

```sh
actionlint
ruff check scripts
cargo deny check
```

What full CI runs on both platforms:

| Step | Command |
| --- | --- |
| Formatting | `cargo fmt --all --check` |
| Lint | `cargo clippy --workspace --all-targets --locked --features tor-server/service-contract-host -- -D warnings` |
| Python checks and debug process tests | `python scripts/test_runner.py discover -s scripts -p "test_*.py" -v` |
| Dependency boundaries | `python scripts/check_architecture.py` |
| API docs | `cargo doc --workspace --no-deps --document-private-items --locked --features tor-server/service-contract-host` with `RUSTDOCFLAGS=-D warnings` |
| Isolated simulation fixture | `cargo test -p tor-simulation --test it --locked fixture_contract::` |
| Rust tests and Service contracts (debug) | `python scripts/service_contract_ci.py --profile debug --workspace` |
| Rust tests and Service contracts (release) | `python scripts/service_contract_ci.py --profile release --workspace` |
| Release process tests | `TOR_TEST_PROFILE=release`, `scripts/test_runner.py` with `test_*process.py` discovery |

What full CI runs once, on Linux:

| Step | Command |
| --- | --- |
| Workflow lint | `actionlint` |
| Python lint | `ruff check scripts` (bug-focused rules in [`ruff.toml`](../../ruff.toml)) |
| Dependency advisories | `cargo deny check advisories` for the root workspace (warning-only on PRs; fails on `main`, explicit full runs and the separate manual advisory scan) |
| Dependency policy | `cargo deny check bans licenses sources` (policy in [`deny.toml`](../../deny.toml)) |

If any check can't run locally, say so in the PR and explain why. CI is still
required on the final commit before merging.

## Specialized requirements

### Determinism and disclosure

- The simulation must be reproducible from its seed and journal. Tests compare
  replayed, restarted, and rewound state with the original, and check the same
  seed yields the same results.
- For probabilistic mechanics, keep a fixed positive and negative outcome sample
  (for example, hit and miss), with explicit preconditions and exact observable
  effects. Bounded offline seed discovery is acceptable when justified and its
  chosen seeds/setup are recorded; normal tests never search or retry until the
  desired outcome occurs. These witnesses prove outcomes, not probability rates.
- Test that clients receive only disclosed observations: hidden items,
  identities, geometry, AI memory, and other actors' private commands must never
  appear in protocol messages, history, or error responses.
- Rejected commands must be atomic: test that they change no state, time,
  receipts, or history.

### Persistence and recovery

- Storage changes need fault-injection tests at every write boundary: errors
  and real child-process termination before and after append, checkpoint
  installation, history retention, rotation, and commit.
- Test crash rollback of acknowledged-but-unsaved play, explicit-save barriers,
  duplicate and conflicting retries, retained branches, private annotations,
  and permanent wizard marking across restart.
- Corrupt or unsupported saves must fail closed with the file left unchanged.
- Process-kill tests establish transaction recovery, **not** hardware
  power-loss durability. Don't claim otherwise. See
  [background saving](../architecture/persistence.md) for the durability contract.

### When to use TLA+

Use TLA+ when correctness depends on the order of events, such as a save
finishing as commands arrive, a retry after a restart, or competing claims on
the same supplies. Start with one invariant and the smallest model that can
test it. State the bounds, assumptions, and behaviors left out. Pin the TLC
version, include a local run command, and check that the model both reaches
the scenario of interest and catches a deliberately broken variant.

Treat a passing model as evidence about the design within those bounds, not
proof that the Rust implementation matches it. Turn useful findings into
ordinary regression tests. The [retry and recovery pilot](../../specs/tla/retry-durability/README.md)
led to a real server test for retrying a saved, suspended action after restart.
The [ordering experiments](../../specs/tla/ordering-experiments/README.md)
cover the ASCII weapon handoff and finite supply claims. The
[preparation availability model](../../specs/tla/preparation-validity/README.md)
checks witnessed reuse across clones and rewinds; it led to recording only
available answers and to the clock and region-freeze regression cases.
The [scheduler reuse model](../../specs/tla/scheduler-memo/README.md) checks
the next-actor witness the same way. Dropping the clock, the frozen actors or
the input-boundary actors from that witness each produces a counterexample.

TLC is optional and is not a required CI check. Keep the implementation
regressions in their existing test suites; a passing model does not replace
those tests or qualify any CI lane.

### Formats and fixtures

Every protocol (wire) or save/archive version update must add a corresponding
new versioned golden fixture to the repository in the same change as the version
update. This is required for every such version increment, including when the
only serialized difference is the version field. Record
`crates/protocol/tests/fixtures/wire-v<version>.json` for each wire version and
`crates/server/fixtures/saved-scenarios-v<archive-version>-<ruleset>.json`
for each save/archive version using the real recorder or current storage writer
described below. Saved-scenario metadata embeds the rules identity, so a rules-only
identity change also requires a newly generated golden under that archive/rules
pair; it does not require an artificial archive-format increment. Published
archive-only and archive/rules fixture files remain untouched. The existing
archive 70 / historical rules identity 60 pair explicitly retains its original
archive-only filename; this exact-pair naming exception is not a fallback
for another rules identity or archive version.
Review and commit the generated fixture, then run the ordinary comparisons with
recording disabled. A locally generated, uncommitted fixture is not sufficient;
neither is reusing, renaming, relabeling or rewriting a published older fixture.
Historical fixtures remain byte-for-byte unchanged. These requirements concern
serialized-contract versions, not dependency package versions. Independently
versioned fixture schemas retain their own versioning rules below.

Polymorph's current wire book also requires a genuine known `direction_or_self`
affordance and a paid `baleful_polymorph` diagnostic with only `target` and
`changed`, not merely an older snapshot/diagnostic message kind. The recorder
uses the ordinary headless self-Zap/source-free-reopen case for its exact request
and snapshot, plus one minimal authored self-ability diagnostic case. Selected
form IDs and body/advancement ledgers are not wire sample material. Both process
cases and their cleanup must succeed before either sample is published.

The physical dagger/arrow and persistent utility-condition wire samples use
headless production-process owners, not presentation clients:
`ProjectileProcesses.test_headless_projectile_payment_recovery_and_source_free_restart`
and
`RogueUtilityWandsProcesses.test_persistent_first_contact_utility_state_reopens_without_source_headless`.
They preserve actual admitted actions, payment, source-free reopening, raw server
messages and complete cleanup. The independent Text/native projectile tests
still own menus, preview/confirmation and narration. The utility Text test still
checks persistent status rendering at both pre-save and reopened boundaries.
A headless recording does not count as either client's acceptance coverage.

Polymorph and Detection/Mapping recording likewise use dedicated headless
process owners. Polymorph records a genuine paid self-Zap and replays the exact
captured client request after source deletion, retaining privacy, charge and
identity assertions. Detection retains paid positive/empty attempts, full paged
history and source-free spectator reconstruction. Their original Text acceptance
methods remain unchanged and own command translation and chart rendering;
headless success is not credited as Text UI verification.

The remaining Amulet escape, self-device, weak Drain refusal, hallucination,
torch and discovery fixture sources also have explicit headless owners. They
retain actual production admission, time/resource changes, observer-visible
state, raw server envelopes and applicable source-free reopening. Original
Text acceptance methods remain separate: prompt selection, prose, chart or
status formatting and native input are client contracts, not fixture-generation
prerequisites. Recording must not launch Text or ASCII merely to drive a server
state transition. Qualify those client assertions separately in their own tests.

The `zz.work_replacement` wire sample is recorded by
`AsciiMessageProcesses.test_headless_drink_replacement_records_authoritative_work_facts`
through the actual server and headless client. It owns the paused-attack/replacement
intention identities, potion consumption and tick payment, and the unchanged raw
`own_work_changed` Outcome. The recorder waits for the complete test and cleanup.
The separate unchanged
`AsciiMessageProcesses.test_drinking_replaces_a_suspended_attack_in_one_message`
owns native menu input and exactly one combined narration line without a duplicate
interruption message. It remains graphical and runs in normal CI. A successful
wire recording does not qualify that native UI test; unavailable local display
coverage must still be reported separately, never as a headless UI pass.

When the protocol version changes, rerun `python scripts/record_wire_samples.py`
to record `crates/protocol/tests/fixtures/wire-v<version>.json` and review its
difference: every change in it is a change to the wire format. The required-kind
manifest includes waiting messages and explicitly identifies the full
`update.observation` kind as unrecorded by the delta-only sample scenario; full
observation serialization remains covered by separate protocol tests. Changes to
this exclusion require review. Current-writer comparisons must use the current
golden fixture. Preserve published historical fixture bytes as evidence, never
relabel or hand-edit them into current-format fixtures. Test unsupported versions
and malformed schemas by mutating current canonical fixtures or constructing
minimal invalid cases; historical evidence does not authorize compatibility readers. Independent fixture versions follow their own
schema, not the aggregate protocol or save version.

The project supports only the current protocol, save format, and ruleset (listed
in the [roadmap](../status.md#implemented-scope)). When a format changes,
update code, fixtures, scenario certificates, and tests together, and keep the
tests that reject older versions. Don't add compatibility readers to keep old
fixtures loading. `scripts/test_documentation.py` checks that the versions stated
in the docs match the code.

Saved scenario metadata has a golden fixture produced by the current storage
writer, selected by both archive version and supported rules identity with no
historical fallback. After an accepted save-schema or rules-identity change, set
`TOR_RECORD_SCENARIO_FIXTURES`
to the new fixture's absolute path and run
`cargo test -p tor-server --lib current_writer_matches_golden_scenario_fixture`.
Review the generated diff, unset the variable, and rerun the ordinary schema
tests. Recording is an explicit fixture-update mode; normal tests compare the
writer against the committed fixture and round-trip it through the strict reader.
Obsolete package metadata remains covered by rejection tests.

## Performance testing

Performance is an ongoing requirement, not a finished milestone. The provisional
targets, measurement model, and open work are in the
[performance plan](performance.md); reproduction commands are in the
[performance harness](performance.md).

### Keep profiling tools useful

- Maintain the instrumentation, versioned workload fixtures, real-client
  drivers, and report validators as production code changes. If a change breaks
  a benchmark or validator, fixing it is part of that change.
- When a feature adds latency-sensitive behavior, extend the workloads to cover
  it, with small and large cases for each relevant scale dimension (history,
  regions, actors, items, remembered cells, and so on).
- Never silently change what an existing workload version measures. Add a new
  workload or version instead, so older baselines stay comparable.
- Periodically check that representative profiling runs still produce
  actionable measurements.

### Targeted checks for each change

Run targeted **release-build** before/after comparisons for changes to
simulation, perception, persistence, protocol delivery, or client
application/rendering:

1. Choose cases that exercise the changed behavior plus a representative
   existing interaction (for example `latency_bench --case r8-a1-h100-memory` and
   `--case r64-a8-h100-memory`).
2. Run base and head release binaries interleaved on the **same machine and
   configuration**, with no builds or test suites running at the same time.
   [`scripts/perf_compare.py`](performance.md#before-and-after-comparisons)
   does this: `python scripts/perf_compare.py main --case r8-a1-h100-memory`.
3. Record the cases, sample counts, p50/p95/maximum latency, relevant
   operation and byte counts, and limitations.
4. Investigate material regressions and tail spikes before calling the feature
   complete. Don't relax targets to fit a new feature.

The full benchmark matrix isn't required for every change. Expand it when
results are inconsistent, a regression is unexplained, or a change affects
several subsystems. Documentation-only changes don't need benchmarks.
Profiling never replaces the correctness tests above.

### What CI enforces, and what it doesn't

- **Enforced in CI:** deterministic operation counts, scale ratios, byte-growth
  bounds, and report-validator contracts (for example, waits construct no scenes;
  one-hop horizon queries expand one region regardless of catalog size), and
  the performance ledger's format. Put stable scaling regressions in automated
  tests.
- **Diagnostic only:** wall-clock timings. They depend on the machine, so
  they're recorded with the change rather than used as pass/fail gates.

### Measurement discipline

- Keep timing boundaries explicit. Separate application work from diagnostic
  or reporting overhead, and don't compare end-to-end client intervals directly
  with server-only phases.
- Keep failed and incomplete runs. A rejected prefix is not a passing run.
- Not reproducing a tail spike doesn't mean it's fixed. Don't subtract
  unexplained intervals or attribute them without evidence.
- Record the machine, storage volume, toolchain, source commit, and binary
  hashes with measurements. Wall-clock timings are comparable only on the same
  machine, storage, build profile, and workload version; operation and byte
  counts are deterministic.
- Keep raw samples and logs out of Git. Publish each accepted measurement set's
  raw data as a GitHub release asset (ask the maintainer first), add its
  headline cases to the
  [performance ledger](performance.md#performance-ledger), and
  summarize the results, cases, and limitations in the relevant feature guide.
  See [publishing raw measurements](performance.md#publishing-raw-measurements).

## Focused iteration and local mouse exception

During individual edits, run failing behavior/regression tests and affected unit
tests. Run integration, Service contracts and real-process acceptance tests at
completed behavior checkpoints, repeating them after changes to the covered
behavior. Use the [risk-based local checkpoint](#broader-checkpoints), not a
mandatory quick/push/full run at every checkpoint. Coverage of
[every changed contract](#contract-ownership) and the final-commit canonical CI
gate remain mandatory before merge. A native waiver never changes selected/full
CI obligations.

The standing local waiver is
`test_travel_process.TravelProcesses.test_native_underscore_and_mouse_click`. `python scripts/verify.py push --waive-local-mouse` records that
exact test as a waived
local failure if it fails, preserving its diagnostics. It never waives another
test, a build failure, or any CI failure. CI runs the unchanged test normally.

When the maintainer explicitly permits skipping impossible graphical tests in a
local sandbox, use `--waive-local-graphical MANIFEST` with `full`, the only
local tier that selects every test.
The manifest is local evidence, not a committed test filter. It must contain
exactly `reason` (a nonempty string describing the verified display blocker and
authorization) and `tests` (a list of exact unittest method IDs). Audit each
listed method's native display requirement and preserve the original failure
diagnostics. Do not list a headless method just because its class also contains
graphical methods. The flag itself does not grant permission to skip tests.

The verifier snapshots that manifest in its log directory. Only named methods
on classes declaring `graphical = True`, without `@non_graphical`, can be
excluded. Waiver admission uses the same per-method classification as the
harness display check; unknown, duplicate, already-skipped and non-graphical
IDs reject the run. Unlisted methods, including
newly added tests, still run. Entirely waived classes do not start native class
fixtures; mixed classes retain their fixtures and other methods. No original
test class or method is modified. Separate waiver markers run after the ordinary
cases, whose relative order is preserved. The runner records each excluded ID
with outcome `waived` and its reason, and the verifier
checks the exact count and IDs before accepting the local gate. Such a gate has
`clean_passed = false`, even when all non-graphical checks pass. Neither missing
display variables nor a zero Python exit status can authorize a waiver.

This option disables the verifier's automatic Xvfb wrapper for that local run.
Every non-graphical check remains required. Both the verifier and direct test
runner reject the flag when `CI` is set, and the verifier also rejects it for a
CI profile partition. The normal CI matrix runs every graphical test unchanged;
all jobs on the exact final head must pass before merging.

The independent 3D verifier supports the same exact manifest contract through
`python crates/client-3d/scripts/verify.py --profile debug --waive-local-graphical MANIFEST`
(and separately `--profile release`). It snapshots validated authorization before
any stages and checks the runner's actual waiver records. Its v3 receipt keeps
`gate_passed` distinct from `clean_passed`, with legacy `passed` strictly clean.
The ordinary no-waiver commands and CI obligations are unchanged. A local waiver
never removes non-graphical pre-window rejection checks or hosted native coverage.

Paid public-plan acceptance uses `test_public_plan_process.PublicPlanProcesses`
for ordinary headless/Text payment, entitled observer spectators, immutable
history, pause/save/reconnect and rewind. Its separate
`PublicPlanNativeProcesses` class selects the authored ability through the real
ASCII menu and checks the presented historical stats row. The fixture grants the
generic capability directly; these checks do not certify the final Warrior talent
prerequisite chain. `record_wire_samples.py` records an actual paid snapshot from
the same ordinary fixture. Never hand-edit a prior recording to add the new fields.

### Measuring verification cost

Use the [cost baseline guide](ci-cost-baseline.md) and
[`ci_cost_report.py`](../../scripts/ci_cost_report.py) to compare complete execution
inventories. Report elapsed latency and runner-hours separately, retain failed
and retried work, and label missing timestamps or incomplete inventory as limits.
An ordered candidate-after-baseline comparison benefits from warmed binaries and
OS caches; test-stage cost alone is neither whole-workflow latency nor unbiased
cold-start performance. A lower duration never justifies dropping a contract.

The old Windows shadow-candidate measurement command and manual workflow input
are removed with the pass-reuse experiment. Their implementation remains in Git
history, not as an alternate current qualification path. Current measurements
must preserve profile/shard accounting and the selected-versus-full distinction;
a partial profile cannot stand in for a complete baseline.

### Reporting verifier receipt completeness

The verifier's existing summary now includes reporting-only receipt completeness
for its own invocation. It reconciles the planned/executed stages, actual command,
working directory and allowlisted environment fingerprints. Python's original
selected IDs are recorded once in the existing timing JSONL and reconciled with
one passing outcome each and a terminal count; the summary references that file's
digest instead of copying the records. Missing, malformed, duplicate, interrupted,
skipped or waived evidence is incomplete and never overrides command exits.
Rust retains the normal successful Cargo invocation as its trusted boundary;
the summary also preserves the precise Service host artifact/result, without a
second Rust runner or test inventory. The selected runner independently binds
its canonical plan, exact source and fresh lane outcomes; full partition receipts
retain their complete-stage and test accounting. The retained
[`ci_observation.py`](../../scripts/ci_observation.py) helpers still supply bounded
checkout/probe and allowlisted environment data to the verifier and binary-artifact
validation. Separate workflow before/after-observation jobs are removed. Such
metadata is not atomic or authenticated provenance: reviewed-code trust still
applies, installed package metadata does not prove package bytes, and native
library bytes, volatile display state and unlisted inputs remain outside it.
This uses the same trust in reviewed CI/test code as a normal full run, not stronger
attestation. Completeness is not full-matrix qualification or permission to reuse
or skip work, and prose-only results never become full-run evidence.

### Why CI does not adopt passes from other runs

Premerge, corrective-head and main runs execute every lane of their own canonical
plan freshly. The same-run full Windows retry cohort described above is retained
execution, not cross-head/cross-run adoption or a fresh test claim. The previous
exact-tree and expectation-only pass-adoption tools,
registries and implementation-only tests are removed; Git history preserves them.
The removal is not authority to delete gameplay coverage, fresh-gate assertions,
receipt completeness or unique process/native/durability witnesses.

Reusing a pass removes another opportunity to detect nondeterminism and adds
proof/API/receipt complexity. A matching Git tree or cache hit never established
every volatile machine input or guaranteed a cost saving. Source identity, exact
selected outcomes, clean lifecycle completion, toolchain/profile and input
provenance remain necessary checks where applicable, but none turns a reused
binary or old result into fresh test execution. Dependency caches and validated
application artifacts may save compilation; neither is a test pass.

Current corrections rerun their canonical selected or full plan. Failed,
incomplete or composite old receipts cannot turn a fresh lane green; reports keep
their original fingerprints and are never rewritten to qualify another head.
The [local unchanged-input evidence ledger](#verification-evidence-and-reuse)
remains a separate, explicitly bounded development practice. Reintroducing CI
pass adoption would require a reviewed design, negative tests, measured benefit
and an explicit policy change, not an undocumented runner option.

### Source-aware dependency cache trial

The pinned Rust cache action does not include this virtual workspace's root
`Cargo.toml` in its member-manifest hash. A cache created before the development
optimization settings changed was therefore still an exact hit, and its
immutable contents could not be refreshed with the new dependency variants.
Cargo rebuilt incompatible artifacts correctly; cache success was never test
qualification.

CI's shared key includes an explicit root-manifest hash, profile, partition and
the build recipe produced by [`scripts/ci_build_key.py`](../../scripts/ci_build_key.py).
The recipe is a shared profile envelope, not the exact execution of each shard.
It uses the existing verifier plan and Service host's Cargo command builder,
and includes the canonical maintained-example prerequisite for Python partitions,
preserving Cargo arguments and verifier environment overrides.
It normalizes only the checkout prefix and recognized Python launcher identity;
it does not hash complete workflow/verifier files. Reporting-only and logging
edits therefore need not discard dependency caches. The pinned action still adds
OS/architecture, Rust versions, compiler environment, member manifests, lockfile,
Cargo configuration and toolchain-file identities. Effective debug-information
and incremental flags remain visible before the action computes its key.

Unknown top-level commands or unavailable recipe inputs disable cache restore
and save for that job; the unchanged full verification still runs. This is a
cache-population hint, not a dependency resolver or verification certificate.
Known Python test/architecture stages are opaque: the recipe does not inspect
their bodies for hidden builders. Today's process-harness app build matches the
explicit workspace-binaries prerequisite; the debug scenario-tool prerequisite
is included too. A future hidden builder can require additional dependency
variants without changing this key. Cargo still checks artifact freshness, but
an exact cache hit will not save newly built variants, so watch for repeated
dependency compilation and update the explicit recipe when introducing builders.

Dependency-only cache cleanup remains in place; these caches do not retain
workspace outputs. Successful main jobs and same-repository `pull_request` jobs
may save caches; failed jobs, forks and `pull_request_target` may not. PR writes
use GitHub's natural merge-ref scope, not a default-branch override: those caches
are reusable only by that PR, not main or other PRs. See GitHub's
[cache access restrictions](https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching#restrictions-for-accessing-a-cache).
Full-matrix keys still distinguish platform, profile and partition. The selected
application-artifact transport above is separate from this dependency cache and
is not reusable test evidence.
The first successful eligible job can seed a new cache in its own scope.
Workspace compilation still runs. Measure subsequent independent fresh-checkout
runs, including restore size/time, dependency recompilation and whole-job time,
before claiming savings; an initially cold run is not that comparison. A matching
cache key never qualifies tests.
