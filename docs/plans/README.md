# Project roadmap and design records

[Current status](../status.md) describes what ships. This page owns sequencing
and the gates for starting or extending work. [References](../README.md#current-reference-map)
own implemented behavior; the [issue tracker](https://github.com/Loquoc/thresholds-of-ruin/issues)
owns live tickets. A linked plan is not a commitment to implement it. Do not
interpret milestone history, a passing fixture, or an experiment as an active
delivery promise.

## Roadmap

| Work stream | Disposition and next gate |
| --- | --- |
| Current-tree maintenance | Fix confirmed regressions and update their owning reference and witnesses together. Use the [risk-based testing policy](../development/testing.md); selected CI lanes already run, with full coverage where the change requires it. Narrow further only when exact qualification still covers the affected contracts. |
| [Item generation, definitions and instances](item-generation.md) | **Refactoring implemented and checked locally.** [Qualification evidence](item-generation.md#local-qualification) records the arrow repair, persistence checks and remaining integration gates. The [ontology](item-ontology.md) separates future gameplay proposals from this change. |
| Server performance and parallel regions | Deterministic identities and draw streams, some serial-commit savings, and read/write instrumentation have landed. Speculative workers have not, and [do not go ahead for now](parallel-regions.md#serial-cost-and-the-phase-4-decision-december-19-2026): they gained too little. Reduce single-thread costs, measured in [shipped scenarios](../development/performance.md#play-in-shipped-scenarios-january-2-2027) as well as the generated fight. Require serial-equivalent outcomes and replay, plus measured wins with several active clusters and clients before enabling workers by default. Follow the [performance methodology](../development/performance.md), including save/restore, long histories and tail latency. |
| Ordered combat and presentation | Shared strike sequences and compositor playback already ship. Qualify ordinary combat and sequence-specific workloads separately. Only extend public phase disclosure when the server can expose it without guessing an opponent's final strike or revealing private timing. See the [compositor record](action-compositor.md) and [combat reference](../reference/combat.md). |
| Rogue content and balance | The Rogue-only package already has the tuned profile, depth-weighted roster, supplemental stock and food support. [Tuning](rogue-tuning.md) retains scoped evidence, not final balance. Independently measure deep-run survival, food/XP/recovery and [earned routes](../development/rogue-earned-route.md); a topology or recovery success is not survival evidence. |
| Rogue-o-matic | **Paused.** The save-backpressure recovery is shipped. If experiments resume, pin a current server, client and policy, measure acquisition separately from verified escape, and use paired development evidence to choose policy or reusable API changes. Use a separate, untouched cohort for [qualification](../development/rogue-o-matic-parity.md#fresh-campaign-qualification). |
| Opt-in leaderboard | **Deferred**, not part of local scoring or the bot API. Revisit [#140](https://github.com/Loquoc/thresholds-of-ruin/issues/140) after its prerequisite run measurements are freshly verified and the feature is explicitly prioritized. Keep local results available independently of any public service. |
| Presentation, 3D and tablet | Maintain the existing [semantic presentation boundary](presentation.md), [3D client](../../crates/client-3d/README.md) and [experimental Android build](../../crates/client-3d/android/README.md). Next fitting/animation work should name a visible defect and use local matched scenes; tablet performance claims need matched on-device measurements. Debug frame-delivery measurements are not release qualification or evidence of the 100+ creature target. |
| [Creature AI](ai-behavior.md) | **Approved; in progress.** New behaviors are the defaults. [Steps 0 to 6](ai-behavior.md#progress) are implemented, with creature needs (4d) deferred until homes, patrols and packs have been seen in play. Smaller departures are completed as [follow-ups](ai-behavior.md#follow-ups-to-the-delivered-steps). |
| Shared extensions | [Carrying, portable saved-game export and distribution](requirements.md), further [script hooks](scripting.md), temporary forms, and remote/multiplayer policy remain separately scoped. Each needs a defined contract, evidence and explicit scope before starting; do not infer them from a client, prototype or content feature that already ships. |

## Design and evidence index

| Document | Role / current reading rule |
| --- | --- |
| [Hosted CI reduction](hosted-ci-reduction.md) | Workflow audit, local ownership/admission/proof reuse/shared compilation and planned selection reductions |
| [Affected-observer index](affected-observers.md) | Per-action observer filtering for the 5 Hz goal: evidence, invariants, staging and measured results; Stages A, B and C implemented |
| [Shared requirements](requirements.md) | Unfinished reusable capabilities and their acceptance boundaries |
| [Action compositor](action-compositor.md) | Implemented beat/timeline plan and disclosure amendments; sequence follow-through is defined but not yet emitted |
| [Parallel regions](parallel-regions.md) | Partially shipped foundations and instrumentation; speculative workers and scaling qualification remain open |
| [Forwarding runtime](forwarding-runtime.md) | Design note for speculative AI-turn workers; not planned and probably not worth building, with gates before any implementation |
| [Creature AI](ai-behavior.md) | Approved senses, teamwork, judgment and ecology for creatures, with knowledge limits, compatibility, measurement and progress per step |
| [Rogue adaptation](rogue.md) | Accepted adaptation decisions and remaining full-run/calibration work |
| [Python bot API and Rogue-O-Matic](python-bot-api.md) | Historical implementation sequence and API goals; qualification and pause are tracked above |
| [Rogue tuning](rogue-tuning.md) | Shipped Rogue-only tuning and bounded historical acceptance; deep-run balance remains unqualified |
| [Consumables/devices](rogue-missing-consumables.md) | Implemented design record, canonical-owner map and remaining scope |
| [Spatial registry](rogue-spatial-registry-reconstruction.md) | Implemented reconstruction rationale/history; current architecture owns behavior |
| [Baleful Polymorph](baleful-polymorph.md) | Implemented baleful foundation versus future temporary modes/consent/roster |
| [Progression design](progression-design.md) | Accepted rationale and extended proposed catalog; not every proposed node is implemented |
| [Progression sequence](progression.md) | Historical phases and retained acceptance, not a command to restart completed foundations |
| [Scripting](scripting.md) | Accepted Luau runtime; original rationale and open questions beyond the first milestone |
| [Planes](planes.md) | Implemented coexisting planes, overlaps and generator identity blocks; the planes reference owns behavior |
| [Presentation](presentation.md) | Implemented vocabulary foundations plus future authoring/traits/player choices |
| [Scenario atmospherics](scenario-atmospherics.md) | Original place-design record; read the package and scripting references for shipped recipes |
| [Biome & atmospherics redesign](biome-atmospherics.md) | Redesign rationale and original milestones; the current package and scripting references supersede proposed syntax |
| [Appearance composition](appearance-composition-contract.md) | First slice versus proposed general disclosure/composition contract |
| [Faction liveries](faction-liveries.md) | Guard uniforms, issued shields and the ten-preset concept sheet |
| [3D art continuation](3d-art-continuation.md) | Implemented art foundations, visual-review limits and unfinished model work |
| [Model handoff](procedural-model-handoff.md) | Retained boundary/design and implementation handoff |
| [Model experiments](procedural-model-experiments.md) | Experiment evidence and alternatives, not universal implementation claims |
| [Rogue creature models](rogue-creature-models.md) | Visual recipe/design targets tied to concept sheets |

Completed checkpoint diaries are preserved through immutable reviewed-tree links.
Past local passes or graphical waivers do not qualify a changed tree. Research
about the pinned external Rogue edition remains [research](../research/rogue-5.4.4/README.md),
not an additional TOR ruleset. Starting a new implementation milestone or changing
compatibility still requires the maintainer's explicit authorization.
