# Documentation

Choose a task below. Current references describe this tree; plans describe
unfinished work; the Rogue research describes a pinned external game. When code,
tests and a guide disagree, investigate the contract and correct the discrepancy
rather than treating a historical plan as current behavior.

## Start here

| I want to… | Read |
| --- | --- |
| Start playing | [Repository README](../README.md), then [text](play/text.md) or [ASCII](play/ascii.md) |
| Resume an older save | [Current compatibility](status.md#current-compatibility), then [earlier cutovers](compatibility-history.md) |
| Play the Rogue starter slice | [Rogue presets and launch](play/rogue.md), [encounters and survival](play/rogue-mechanics.md) |
| Explore an ecology of rival factions | [Sunken Wilds](play/sunken-wilds.md) |
| Track a suspected server defect | [Server bug register](development/server-bugs.md) |
| Build a Python gameplay bot | [Bot client and Rogue-O-Matic](reference/bot-client.md) |
| Compare Rogue bot decisions and reproduce campaign trials | [Rogue policy studies](development/rogue-policy-studies.md) |
| Try the optional 3D prototype | [3D client guide](../crates/client-3d/README.md) |
| Play with sprites on Windows or Android | [Sprite client guide](../crates/client-sprite/README.md) |
| Spend points, learn expertise or respec | [Player advancement](play/advancement.md), [progression](reference/progression.md) |
| Understand the current game and limitations | [Gameplay](play/gameplay.md), [current status](status.md) |
| See what comes next or what is deferred | [Project roadmap](plans/README.md#roadmap) |
| Set up a development machine | [Setup](development/setup.md), [contributing](../CONTRIBUTING.md), [testing](development/testing.md) |
| Follow a request, wire session or combat action end to end | [Engineering reading paths and coverage](development/documentation-coverage.md) |
| Understand ownership and design | [Architecture overview](architecture/overview.md), [decisions and evidence](architecture/decisions.md) |
| Author a scenario or rules override | [Scenario packages](reference/scenario-packages.md), [generation](reference/generation.md), [creature rules](reference/creature-rules.md) |
| Integrate a client or automation | [Protocol](reference/protocol.md), [headless client](reference/headless.md), [CLI](reference/cli.md) |
| Work as an AI coding agent | [AGENTS.md](../AGENTS.md), plus the ordinary contributor/testing policy |

## Current reference map

| Concern | Authoritative guide |
| --- | --- |
| End-to-end ingress, tick phases and publication | [Simulation cycle](architecture/simulation-cycle.md) |
| Attack lifecycle, frozen/live operands and worked arithmetic | [Combat](reference/combat.md) |
| Autonomous priority and knowledge-limited tactics | [AI](reference/ai.md) |
| Actions, preparation, rules execution and scheduling | [Simulation](architecture/simulation.md) |
| Regions, portals, materials, bodies and gravity | [Geometry](architecture/geometry.md) |
| Eye-based sight, illumination, awareness and reference algorithms | [Perception](architecture/perception.md) |
| Active/frozen/detached state and content preparation | [Region lifecycle](architecture/streaming.md) |
| Canonical floor/room/passage sources, load-only preparation and retained roots | [Spatial registry](architecture/spatial-registry.md) |
| Durability, journals, checkpoints, recovery and history | [Persistence](architecture/persistence.md) |
| Disclosed client state, narrative, parser and memory | [Client architecture](architecture/clients.md) |
| Creature mechanics and shared catalog | [Creature rules](reference/creature-rules.md) |
| Stacks, transfers, consumption and knowledge | [Items](reference/items.md) |
| Equipment, capacity, corrosion and birth condition | [Equipment](reference/equipment.md) |
| Rings, potions, scrolls, charged devices and identification | [Magic items](reference/magic-items.md) |
| Growth/Haste, sensing/mapping, torch fuel and area-device effects | [Effect reference](reference/consumable-effects.md) |
| Body/personal HD, purchases, expertise, drain/restoration and earned growth | [Progression](reference/progression.md) |
| Baleful transformations and pending return | [Polymorph](reference/polymorph.md) |
| Steps, doors, stairs, travel and durable places | [Movement and interaction](reference/movement.md) |
| Coexisting planes, overlaps, shifting and plane movement modes | [Planes](reference/planes.md) |
| Package structure, validation, pinning and overrides | [Scenario packages](reference/scenario-packages.md) |
| Declarative recipes and generation groups | [Generation](reference/generation.md) |
| Gameplay hooks, effects and region dressing | [Scenario scripting](reference/scripting.md) |
| Complete message-family index, authority gates, paging and worked recovery | [Protocol lifecycle](reference/protocol-lifecycle.md) |
| Authentication, envelopes, serialization and stream recovery | [Wire protocol](reference/protocol.md) |
| Command-line arguments and environment | [CLI](reference/cli.md) |
| JSON-lines automation workflow | [Headless client](reference/headless.md) |

## Development procedures

- [Setup](development/setup.md): tools, platform/display prerequisites and environments
- [Testing](development/testing.md): required layers, local tiers, CI and evidence
- [Test objectives and owners](development/test-objectives.md): independent contract witnesses, affected selection and cadence
- [Rust API coverage](development/rust-api-coverage.md): public-surface inventory, source-contract work and runnable example coverage
- [World residency API checklist](development/world-residency-api.md): reviewed coordinate, region and named-link members with executable witnesses
- [Code-health register](development/code-health.md): evidence-led robustness, performance, maintainability and cleanup review
- [Test effectiveness](development/test-effectiveness.md): evidenced defects, stale-test failures and bounded counting
- [CI cost baseline](development/ci-cost-baseline.md): measured runner cost, elapsed time and comparison limits
- [Exact-tree CI proof reuse](development/ci-proof-reuse.md): selected/native seals, fresh main integration and conservative fallback
- [GitHub Actions usage review](development/ci-usage.md): workload, network and review boundaries
- [3D client performance review](development/3d-performance-review.md) covers frame pacing, procedural models and tablet priorities.
- [Hosted 3D smoke check](development/3d-compilation.md): build, launch, and native input
- [Reviewed CI test owners](development/ci-owner-review.md): assertion/resource mapping for the 53-class migration backlog and preserved escalation guards
- [Hosted CI reduction proposal](plans/hosted-ci-reduction.md): migration workflow review, local-only diagnostics and staged push/merge cost reductions
- [Service contract pilot](development/service-contracts.md): opt-in catalog host, assertion ownership and qualification experiment
- [Performance](development/performance.md): targets, workloads, comparisons and evidence
- [Server performance review](development/server-performance-review.md): active-AI findings,
  measured bottlenecks, refactoring constraints and acceptance boundaries
- [Arena](development/arena.md): combat diagnostics, evaluation, matrices and search
- [Bounded ordinary earned-route qualification](development/rogue-earned-route.md)
- [Wizard tools](development/wizard.md): privilege, inspection, setup and rewind
- [Workspace recovery and preservation](development/workspace-recovery.md):
  published Rogue handoff, missing-evidence boundaries and cleanup prerequisites

## Plans and external research

Start with the [plan status map](plans/README.md): implemented design records and
historical acceptance sequences are distinct from future proposals.

- [3D art direction and animation philosophy](art/3d-art-direction.md): working visual targets and quality criteria, with [generation prompts](art/target-prompts.md)
- [Procedural 3D art continuation](plans/3d-art-continuation.md): implemented foundations, review limits, challenges and next work
- [Procedural model refactor handoff](plans/procedural-model-handoff.md): current boundaries, proposed contracts and acceptance gaps
- [Observer-facing appearance composition proposal](plans/appearance-composition-contract.md): disclosure, shared records, client interpretation and migration acceptance
- [Faction liveries](plans/faction-liveries.md) covers the accepted design, ten presets and concept art.
- [Rogue creature models](plans/rogue-creature-models.md): 3D recipes for every Rogue monster from the [concept sheets](art/rogue-concepts/README.md)
- [Ghost models](art/ghost-models.md): legless spectral and solid variants, shared motion, and a native review scene

- [Remaining shared requirements](plans/requirements.md), including portable export
- [Rogue adaptation](plans/rogue.md): decisions and remaining content/survival work
- [Rogue tuning](plans/rogue-tuning.md): proposed calibration against a locked
  reference build, scenario mechanics profile and drought guarantee
- [Consumables and devices design record](plans/rogue-missing-consumables.md):
  implemented-owner map, retained rationale and remaining boundaries
- [Script extension design](plans/scripting.md): accepted Luau runtime and open questions
- [Coexisting planes](plans/planes.md): implemented planes, overlaps and generator identity blocks
- [Progression and creature construction design](plans/progression-design.md):
  edge-first talents, regeneration and constructed Rogue monsters, with its
  [implementation plan](plans/progression.md)
- [Presentation and atmosphere design](plans/presentation.md): implemented
  vocabulary and creature seeds, plus remaining traits, overrides and player choices
- [Rogue 5.4.4 research](research/rogue-5.4.4/README.md): pinned edition, rules and catalog
- [Stormlight starter armor comparison](research/stormlight-armor.md): pinned
  external reference, expertise effects and explicit nonconversion boundaries

[Status](status.md) owns shipped scope and compatibility; the [roadmap](plans/README.md#roadmap) owns sequencing. Research is neither an alternate TOR
ruleset nor a claim of executable parity. Useful rationale and historical evidence
are linked from [decisions](architecture/decisions.md) and the performance guide;
completed implementation diaries are not maintained as current references.

## Maintaining this documentation

The [source-backed review](development/documentation-review.md) records audiences,
old-to-new owners, corrections and prioritized engineering questions. The
[coverage map](development/documentation-coverage.md) distinguishes detailed
current contracts, joined reading paths and remaining qualification gaps.

1. Put each contract in one authoritative home. Other pages summarize briefly and
   link, rather than copying controls, schema fields, current status or policies.
2. Update behavior, limitations and verification coverage together. Replace old
   statements; do not append a new paragraph that contradicts an earlier one.
3. Update [status](status.md) when scope changes. It is the only current-format
   registry. Keep source-pinned research separate from current version assertions.
4. Keep architecture about boundaries and rationale. Put repeatable procedures in
   development guides, exact contracts in references and unfinished requirements
   in plans. Delete fulfilled plan items after preserving useful rationale.
5. Preserve meaningful negative results, measurement boundaries and uncertain
   findings with immutable evidence links. Keep classified, bounded failure
   findings in the [test-effectiveness ledger](development/test-effectiveness.md);
   routine pass counts, rollout status, local logs and session/deployment diaries
   belong outside maintained guides.
6. Check a new reader's path. Every Markdown page must be reachable from this
   index, directly or through another indexed page. Moves must update local links,
   heading anchors, source comments, help pointers and script references.
7. Mark fixed-edition research with `<!-- documentation-role: fixed-source -->`.
   It remains subject to link and reachability checks; only current-format
   comparisons exclude it. Do not use the marker to hide stale current guidance.
8. Complete wire envelopes use the `json client-message` or `json server-message`
   fenced-block tags. The protocol integration tests decode them through the real
   bounded protocol decoders. Label fragments explicitly; valid JSON alone does
   not establish a valid request. Keep target values and shell prerequisites clear.
9. Run documentation checks and relevant example tests, plus the verification
   required by [testing policy](development/testing.md). Structural checks cannot
   prove semantic accuracy; inspect code/test contracts and conflicting pages.

The checks live in [test_documentation.py](../scripts/test_documentation.py) and
[protocol documentation tests](../crates/protocol/tests/it/documentation.rs).
Source-adjacent Rustdoc owns API-local invariants; avoid copying Rust type layouts
into prose unless the example is tested and explains something additional.

- [Item identity, appearance, and remembered facts](reference/item-knowledge.md)
- [Rogue item model coverage](art/rogue-item-model-coverage.md)

- [ASCII effect animation](development/ascii-effect-animation.md): transient ray and projectile glyphs.
