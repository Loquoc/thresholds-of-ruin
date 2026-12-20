# Scenario compilation boundaries

The scenario format describes content and world structure. It does not implement a
second action or combat engine. The compiler validates and pins optional
[Luau sources](../reference/scripting.md); the server invokes them through
bounded hooks. The [package reference](../reference/scenario-packages.md)
owns supported syntax and limits; [status](../status.md) owns version identities.

## Source, compiled inputs and mutable state

1. **Source frontend:** strict TOML, bounded local modules, explicit namespaces and
   imported rule catalogs. Unknown fields, duplicate identities and unresolved
   references fail. Source locations and raw closure hashes are diagnostic and
   provenance data, distinct from simulation identity.
2. **One compiler:** resolve imports and stable-ID overrides, lower typed catalog
   views and generator presets, check references and resource bounds, and validate
   geometry through the existing world/simulation constructors. Python authoring
   and arena tools invoke the Rust resolver instead of reproducing its semantics.
3. **Immutable compiled inputs:** canonical resolved catalogs, authored region
   inputs, compact procedural descriptors and versioned generator contracts.
   Declared script digests join the certificate, and the model hash covers
   scripted inputs. Validation publishes a complete artifact before its certificate. Content export
   copies this input bundle; it does not create potential procedural terrain.
4. **Runtime:** resolve a stable logical address from the world seed, prepare a
   bounded group on demand, and publish through the normal region lifecycle.
   A named stream depends on seed, generator contract and stable identity, never
   exploration order or the source file's position. Revisit restores mutable state
   rather than regenerating it.
5. **Save:** retain versioned compiled inputs and mutable records. Unvisited
   authored inputs may remain in a matching immutable bundle; a development
   package without one captures its authored inputs once under a size bound.
   Original source filenames and rule import availability are not recovery inputs.
   Retain compiled bundles needed by existing saves: revalidation publishes a new
   identity and does not garbage-collect older bundles. Automatic retention policy
   is separate from compilation because deleting a bundle can strand unvisited
   authored content.

Explicit authored graphs remain supported. Grid-chain families are one bounded
procedural operator, not the universal shape of a scenario. Their logical ports
compose with authored chambers and other families. Random port ownership and
placement are separate from connection identity. A seeded finite extent is a
pure topology decision; an open family's operational budget is a resource limit,
not a secretly generated final floor or victory condition.

## Item creation

A typed item definition supplies an ordinary recipe unless its key has an
explicit replacement. Additional recipes reference a definition in the same
source unit. Lowering checks the original table, limits expanded size and
retains keys for placement, wizard selection and population weights. Low-level
archetypes remain a combined authoring form. Both paths compile to
[`ItemRecipe`](../../crates/simulation/src/item_recipe.rs), with a resolved
definition and separate initialization. Saved pending work keeps those inputs.
A live stack keeps the realized state, a diagnostic origin and its definition.
Checkpoint restore shares structurally equal definitions without consulting
the installed package.

Device capacity constrains both initial draws and continuing charge knowledge.
Ordinary trap ammunition retains its recipe key without an equipment roll.
At death, the body captures the actor, tick and appearance privately. Only
the existing appearance projection reaches authorized observers. The death
clock and actor ID never become authored definition properties.

## Syntax decision

TOML remains the sole declarative schema frontend because the hard examples can be
expressed as named catalogs, tagged operators and references without executable
expressions. Keeping one frontend avoids divergent coercion and error rules.
This is a schema decision, not a commitment that TOML is a runtime or save format.

- JSON is appropriate for canonical machine-generated compiled inputs and tool
  output. Its lack of comments and repeated punctuation make it less convenient
  for these hand-authored catalogs.
- YAML anchors would add another implicit reuse/merge mechanism alongside explicit
  imports and overrides; they would not solve identity or domain modeling.
- A custom DSL or embedded language would require parsing, typing, tooling,
  determinism and resource contracts without evidence that current operators need
  it. Add a typed operator when a concrete general capability requires one; keep
  gameplay scripting in the separate Luau hook API, not in TOML fields.
- Maintaining equivalent TOML, YAML and JSON authoring frontends now would expand
  the compatibility and diagnostic matrix without improving the compiler boundary.

## Validation and evolution

Validation proves bounded structural invariants and authored geometry, then records
sampled generator coverage. Sampling does not prove every seed. Each runtime group
still undergoes construction and invariant checks before publication. Limits apply
before expensive work: source closure bytes, metadata size, address arithmetic,
validation cell work, graph queries and retained preparation all have explicit caps.

The source, compiled-input envelope, generator contract and save archive have
separate version responsibilities. Older prerelease saves and scenario formats are
explicitly rejected in this transition. Bundled sources and golden save fixtures
move together. Compiled rules, compiled regions and portable package metadata each
have their own current-only envelope. Direct import must validate that envelope
even when an outer archive or source certificate has a current identity.
Theft and quantity definitions change the rules-document and portable-package
payloads. Rules carry checked rider selectors and source-owned relocation gates;
packages also carry explicit item magical/currency capabilities, Gold-interest
policy and room/item/birth-stock quantity expressions. The consumer resolves
contextual quantities to checked positive u64 ranges before a prepared action
can sample them; generated floor depth is an explicit argument, not a simulation
dependency on a server generator. Source integer quantity shorthand lowers to one
canonical form and does not permit older compiled or saved records.

The independent region-input and rules-document shapes, ordinary disclosed
protocol and physical storage framing are unchanged by the treasure/throwing
content extension. Mixed-room source declarations and thrown weapon profiles
change the portable content package; runtime room receipts and frozen thrown
payloads change the logical save/rules epoch. Region items still reference
archetypes rather than embedding weapon profiles, and RulesetDocument does not
contain those catalog declarations. Their independent envelopes do not advance
merely because the package/save epoch does. Runtime item definitions, concrete
AI policies and frozen theft plans still require the new strict logical save
shape. Explicit nullable gates and currency capabilities cannot be filled in by a
compatibility default. Rule-document serialization is a versioned compiled/save
contract even when an unchecked Rust derive could accept a changed vocabulary.
Historical inputs are rejected, not imported.

Required evidence includes source-order/comment identity tests; bad references,
unknown fields and path safety; integer overflow and work bounds; equal random
access under different exploration orders; authored/procedural composition;
source deletion and compiled-bundle relocation; corruption failing closed;
materialize-once mutation recovery; and real compiler/server/client processes.
See the [testing policy](../development/testing.md) for final gates.
