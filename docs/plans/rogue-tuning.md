# Rogue tuning plan

This is the tuning design and acceptance record for the standalone `rogue`
package: pacing, food pressure, monster danger by depth and progression. The
starter `rogue-exploration` package is a separate scenario. The [roadmap](README.md#roadmap)
owns remaining work; earlier milestones and measured results are retained below. It
builds on the functional content described in the [Rogue plan](rogue.md) and
[player guide](../play/rogue.md), and specializes
[progression phase 7](progression.md#phase-7-rogue-behavior-targets-and-arena-tooling).
Each milestone below needs the maintainer's approval before it starts, and the
milestones that change a format need approval of that format decision too.
Every milestone follows the [testing policy](../development/testing.md).
The live-content activation on `rogue-exploration` is separate from this plan: it
adds stock and layouts to the starter package, while the Rogue-only `rogue` package
below implements this plan's mechanics profile, build lock and tuning.

## Goal and boundary

The target is recognition, not executable parity. Only Rogue's mechanics are
active in the Rogue scenario, running on TOR's engine: ticks, 3d6 checks with
edge, eye-based sight, persistent floors and paired stairs stay as the
[adaptation decisions](rogue.md#adaptation-decisions) record. Targets compare
ratios of actions and per-floor quantities, which survive the change from Rogue
turns to TOR ticks. Rogue's RNG, AC and XP equations, and regenerated floors are
not targets.

**No mechanic is removed from the game.** A scenario declares which rules and
mechanics it enables or disables. Rogue disables what Rogue lacks and enables
what only Rogue needs; every other scenario keeps today's behavior.

## Starting point

The bundled package already selects all 26 species, wandering population,
traps and secret entrances, potions, scrolls, rings, wands and staves,
equipment, gold, Rogue's nutrition constants, the Amulet and surface escape.
The live-content activation adds 17 previously catalog-only items, rare treasure
rooms, room omissions and dark-room mazes using explicitly provisional policy.
It leaves earlier stages, kits and rules intact; torches remain catalog-only and
Polymorph keeps its existing emu/snake/troll destinations. Almost every number
that shapes a run is marked provisional:

| Area | Current value | Location |
| --- | --- | --- |
| Presets | Warrior and Mage; mace, ring mail, 3 bandages, 1 ration; one racial plus one class HD | `scenarios/rogue-exploration/scenario.toml` |
| Upgrades | Player chooses a purchase at each earned HD | same, `future_growth = { kind = "selected" }` |
| XP | Threshold `100 + 100 × (tier − 1)`; reward `25 + 5 × relative tier`, 1–1000 | `crates/simulation/data/default-ruleset.toml` `growth` |
| Threat | 70 per HD, 5 per rank, 10 per talent, … | same, `growth.threat`, plus Rogue overrides |
| Health recovery | Period `max(200, 1200 − 40 × (HD − 1))` ticks | same, `health_recovery` |
| Care | Universal Bind Wounds in `default_abilities`; bandages | same, `constants`, `bind_wounds` |
| Respec | 600-tick preparation, costs one ration | same, `advancement` |
| Nutrition | Rogue's 1300/2000/300/150/−852; regeneration also costs nutrition (rates 1/1) | `scenarios/rogue-exploration/rules.toml` |
| Floor stock | One attempt per stage: 2 bandages, 1 ration, restore strength, potion, scroll, device, equipment, equipment scroll, ammunition, ring, control scroll; room gold 1/2 | `scenario.toml` `floor_activation` |
| Supplemental stock | 0–1 attempt, quantity 1; 17 equal-weight completed catalog choices | [Live content policy](../reference/scenario-packages.md#live-rogue-content-policy), `rogue.expanded_stock` |
| Treasure | Chance 1/20; 2–4 items / 1–3 actors, quantity 1; ordinary actor bands at depth + 1 | same, `rogue.treasure_room` |
| Layout variety | 0–1 omitted room slots; 1-in-15 maze trial per eligible dark room | [Generation policy](../reference/generation.md#optional-room-omissions) |
| Population | Four ordinary initial actor attempts per floor; per-depth species bands; treasure actors are additional | `scenario.toml`, `rogue.eight_species_foes` |
| Birth stock | Ration-or-bandage pool on several species; Leprechaun gold | same, `carried_item_pools` |
| Wandering | 6,700–7,300 tick delay, then 1-in-6 every 400 ticks, cap 8 | same, `floor_activation.wandering` |
| Traps | 1–2 hidden traps per floor, DC 12, bear 300 ticks, sleep 200 ticks | same, `hidden_traps` |
| Species | HD, die, strikes, Physical defense, talents, timings | `catalog/creatures.toml`, `catalog/actors.toml` |

There is no food-drought guarantee. Nothing measures a whole run: phase 7's
targets, reference PC and species matrix are unbuilt, and the only autonomous
descent controller, the [earned-route pilot](../development/rogue-earned-route.md),
is qualified only to earned HD 2. Its frozen comparator is unchanged; prior
results do not qualify the newly enabled layouts or added stock.

## Rogue mechanics inventory

Milestone 1 completes this classification for every mechanic the package
exposes, from the [Rogue rules](../research/rogue-5.4.4/rules.md) and
[catalog](../research/rogue-5.4.4/content.md):

| Class | Meaning | Known members |
| --- | --- | --- |
| Rogue | Enabled and tuned | Melee, launch and throw, nutrition and fainting, natural recovery, potions, scrolls, rings, wands and staves, traps, search, wandering, monster specials, Amulet |
| Engine adaptation | Kept as the accepted TOR form | Ticks, 3d6 checks and edge, sight, persistent floors, paired stairs, NPC stair policy |
| Not in Rogue | Disabled for Rogue, kept in the engine | Bandages and Bind Wounds, ration respec, free purchase choice, Mage class and paid techniques, corpses (Rogue monsters leave none), nutrition cost of regeneration |

The tuned scenario is a separate package, `scenarios/rogue`. The
`rogue-exploration` starter slice keeps its Warrior/Mage presets, bandages and
free choices for the tests and play that rely on them. The new package shares
its catalog by copy; [`test_rogue_profile_content.py`](../../scripts/test_rogue_profile_content.py)
lists every intentional difference, so later tuning diverges deliberately.

## Scenario mechanics profile

Milestone 1 is implemented. Scenarios switch shared mechanics through the
existing `[capabilities]` table; omitted switches keep the engine default, and
compiled and saved policy records every switch. The server enforces each one:

| Mechanic | Mechanism | Default | Rogue |
| --- | --- | --- | --- |
| Owner advancement (purchases, source and Intellect choices, respec) | `owner_advancement` capability | enabled | disabled |
| Corpses | `corpses` capability | enabled | disabled |
| Bind Wounds | existing `default_abilities` rules override | granted | not granted |
| Food-drought guarantee | capability, milestone 4 | disabled | enabled |

Respec is an owner replacement, so `owner_advancement` covers it rather than a
second switch. Where an existing validated rules override already expresses a
choice, the package uses it instead of a new switch; numeric knobs, such as the
nutrition cost of regeneration, stay numeric and are tuned in milestone 6.
The advancement overview discloses `locked`, so clients explain why choices are
unavailable instead of offering them.

## The reference PC and its fixed upgrade path

Rogue has one adventurer and no level-up choices, so `scenarios/rogue` has one
preset whose build advances automatically. That build is the reference every
other element is tuned against.

- **Start.** A human with one racial body HD and one Warrior HD, carrying
  Rogue's [starting kit](../research/rogue-5.4.4/rules.md#r01--run-goal-and-starting-state):
  mace, ring mail, shortbow, 25–39 arrows and one
  ration, all known. The mace and ring mail keep the starter values; Rogue's +1
  bow, 12 HP and Strength 16 mappings are milestone 6 tuning.
- **Each level.** One Warrior HD (d10, like Rogue's +1d10) plus the next row of
  `growth_schedule`. Seventeen rows buy one skill rank each, interleaving melee,
  ranged, Athletics and Discipline ranks to the cap of five; three later rows
  add Health only, for 20 rows matching Rogue's experience table.
- **The lock.** `restoration = "authored"`, `future_growth = { kind =
  "authored" }` and `owner_advancement = false`. The schedule is checked at
  compilation as if every row were owned. A drained row regrows with its
  scheduled purchase; an exhausted schedule holds earned XP.
- **Tests.** Simulation unit tests cover scheduled growth, saved records with
  grown and ungrown rows, drain and regrowth, inadmissible schedules, corpses and
  the lock; protocol tests cover `locked`; actual-process tests cover a locked
  kill that grows its scheduled row and leaves no corpse, the Rogue package's
  start, and compiler rejections.

Because the build is fixed, the reference PC for a depth is simply the scheduled
build at the level Rogue's player is expected to have reached there.

## Rogue reference model

Implemented as [`rogue_reference_model.py`](../../scripts/rogue_reference_model.py).
It evaluates Rogue's own rules from the research documents, exactly where they
are closed-form, without running Rogue:

- **Population.** 7.5 present rooms at 52.5% gives about 3.9 initial monsters per
  floor; species probabilities come from the population index, including its
  low and deep redistribution and the wandering exclusions.
- **Progression.** Expected kill XP, including depth and Health adjustments, and
  the resulting level on arrival at each depth from the threshold table.
- **Supplies.** Nine 36% attempts with category weights; food is a renewal chain
  over the drought counter, giving about 0.60 food items per new floor, with
  the fourth consecutive foodless floor forced (about one floor in ten).
- **Pressure.** One wanderer per 94 turns on average, trap counts by depth, and
  the `doctor` healing rate by level.

Time per floor and the share of monsters killed are play assumptions, stated as
parameters. With 900 turns per floor the model expects level 4 by depth 3,
7 by depth 8, 10 by depth 16 and 14 by depth 24.
[`test_rogue_reference_model.py`](../../scripts/test_rogue_reference_model.py)
checks each part against hand-computed values.

## Layer 1: encounter targets

[`rogue_reference_targets.py`](../../scripts/rogue_reference_targets.py) derives,
for each species at its typical depth against the reference adventurer: hit
chance both ways from `swing()`, damage per action, exact expected attacks to
kill both ways (kills are granular, so not Health divided by mean damage) and
the per-action rate of the signature effect after saving throws.

[`rogue_encounter_study.py`](../../scripts/rogue_encounter_study.py) measures the
same ratios with `tor-arena`: the locked adventurer, grown along its own schedule
to the reference level, against one ordinary actor of the species, from four
starting placements over paired seeds. It also measures **attack tempo** (foe
attacks per adventurer attack) and the adventurer's **win rate**, against an exact
model of Rogue's one-attack-each-per-turn duel. The study copy makes the
adventurer engage first, so passive species are measured too. Arena damage
excludes overkill, so the adventurer's damage per action is reported but not
judged; win rates are judged within 0.15 and the other ratios against ±35%.

### Species builds (24 December 2026)

Species follow the ordinary creature-building rules and nothing else. The
maintainer's rule is that **no species carries a Health, defense, accuracy or
damage modifier, a melee bonus, or a bonus on its dice**:

- **Health** is racial Hit Dice plus Strength. The first Hit Die is full.
- **Physical defense** is 10 + Strength + Speed. Extra innate defense is the
  `rogue.tough_hide` talent (+2), bought with a Hit Die point.
- **Accuracy and damage** both add Strength (Heavy Weaponry) or Speed (Light
  Weaponry) plus rank, as the [combat rules](../reference/combat.md) do for every
  attack. The same bonus joins the adventurer's mace, so it wounds more as it
  levels.
- **Dice** are Rogue's own. The bonus joins every strike of a sequence, so a
  sequence of small dice would hit far above Rogue: the centaur, troll, unicorn,
  medusa, dragon, griffin and jabberwock keep their larger dice and drop the
  rest. The leprechaun rolls 1d2, not 1d1, so that its blow can wound through mail.
- **Tempo** is the adventurer's: 72 ticks per attack at the species' own Speed, so
  Speed buys defense, accuracy and pace, not extra attacks. Signature attacks take
  the same time. Passive species have a short wind-up, so a provoked one answers.

A [content test](../../scripts/test_rogue_profile_content.py) enforces the rule.
[`rogue_species_tuning.py`](../../scripts/rogue_species_tuning.py) predicts any
build's ratios and lists the closest affordable ones; the arena decides.

Fifteen species have Rogue's exact number of Hit Dice; the rest have one to four
more. All win rates are within 0.15 of Rogue, and 173 of 178 judged
measures are in band. Each cell is measured / Rogue; ✗ marks a miss.

| Species | HD / Rogue | Str/Spd | Dice | Starting ranks | Hit Dice buy | You hit | It hits | Blows to kill | Its damage | Tempo | You win |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| K kestrel | 1 / 1 | 2/5 | 1d4 | Athletics, Stealth | Discipline | 0.64 / 0.55 | 0.43 / 0.35 | 2.20 / 2.10 | 1.18 / 0.88 ✗ | 0.66 / 0.76 | 1.00 / 1.00 |
| E emu | 1 / 1 | 2/2 | 1d2 | Athletics, Stealth | Tough Hide | 0.72 / 0.60 | 0.41 / 0.35 | 1.93 / 1.93 | 0.62 / 0.53 | 0.79 / 0.74 | 1.00 / 1.00 |
| B bat | 1 / 1 | 2/5 | 1d2 | Athletics, Stealth | Discipline | 0.47 / 0.45 | 0.46 / 0.35 | 2.57 / 2.57 | 0.72 / 0.53 ✗ | 0.35 / 0.31 | 1.00 / 1.00 |
| S snake | 1 / 1 | 2/2 | 1d3 | Athletics, Stealth | Tough Hide | 0.72 / 0.55 | 0.41 / 0.35 | 1.93 / 2.10 | 0.83 / 0.70 | 0.79 / 0.76 | 1.00 / 1.00 |
| H hobgoblin | 1 / 1 | 2/2 | 1d8 | Athletics, Stealth | Tough Hide | 0.72 / 0.60 | 0.41 / 0.35 | 1.93 / 1.93 | 1.90 / 1.57 | 0.79 / 0.74 | 1.00 / 1.00 |
| I ice monster | 1 / 1 | 2/2 | – | Athletics, Stealth | Freezing Touch | 0.81 / 0.80 | 0.49 / 0.35 ✗ | 1.52 / 1.45 | 0.00 | 0.49 / 0.31 ✗ | 1.00 / 1.00 |
| R rattlesnake | 2 / 2 | 1/5 | 1d6 | Heavy Weaponry, Athletics | Venomous Bite, Tough Hide | 0.45 / 0.55 | 0.48 / 0.40 | 3.75 / 3.16 | 1.76 / 1.40 | 0.80 / 0.84 | 1.00 / 1.00 |
| O orc | 1 / 1 | 2/2 | 1d8 | Athletics, Stealth | Tough Hide | 0.71 / 0.70 | 0.40 / 0.35 | 1.53 / 1.65 | 1.76 / 1.57 | 0.78 / 0.70 | 1.00 / 1.00 |
| Z zombie | 2 / 2 | 1/2 | 1d8 | Athletics, Discipline | Tough Hide, Survival | 0.88 / 0.80 | 0.36 / 0.40 | 2.67 / 2.17 | 1.58 / 1.80 | 0.81 / 0.77 | 1.00 / 1.00 |
| L leprechaun | 4 / 3 | 2/3 | 1d2 | Athletics, Stealth | Filch Gold, Vanish, Stealth, Discipline | 0.82 / 0.85 | 0.35 / 0.45 | 2.52 / 2.80 | 0.55 / 0.45 | 0.59 / 0.64 | 1.00 / 1.00 |
| C centaur | 5 / 4 | 3/2 | 1d5 + 1d5 | Athletics, Discipline | Tough Hide, Second Strike, Survival, Athletics, Discipline | 0.72 / 0.65 | 0.54 / 0.50 | 4.07 / 4.65 | 3.97 / 3.75 | 0.64 / 0.79 | 1.00 / 1.00 |
| Q quagga | 3 / 3 | 3/2 | 1d5 + 1d5 | Athletics, Discipline | Tough Hide, Second Strike, Survival | 0.76 / 0.65 | 0.38 / 0.45 | 2.73 / 3.67 | 2.21 / 2.70 | 0.82 / 0.86 | 1.00 / 1.00 |
| A aquator | 7 / 5 | 3/2 | – | Athletics, Discipline | Corrode, Second Strike, Tough Hide, Survival ×2, Athletics, Discipline | 0.70 / 0.60 | 0.48 / 0.55 | 5.40 / 6.11 | 0.00 | 0.91 / 0.92 | 1.00 / 1.00 |
| N nymph | 3 / 3 | 3/2 | – | Discipline, Stealth | Filch Charm, Vanish, Stealth | 0.81 / 0.95 | 0.52 / 0.45 | 2.37 / 2.51 | 0.00 | 0.54 / 0.60 | 1.00 / 1.00 |
| Y yeti | 5 / 4 | 3/2 | 1d6 + 1d6 | Athletics, Stealth | Athletics, Second Strike, Discipline ×2, Survival | 0.88 / 0.85 | 0.46 / 0.50 | 3.27 / 3.56 | 4.15 / 3.50 | 0.56 / 0.72 | 1.00 / 1.00 |
| F venus flytrap | 10 / 8 | 4/0 | – | Heavy Weaponry, Athletics | Clutch, Tough Hide, Athletics ×2, Discipline ×3, Tightening Hold, Survival ×2 | 0.72 / 0.70 | 0.72 | 6.68 / 8.00 | 1.14 | 1.08 / 0.94 | 0.99 |
| T troll | 8 / 6 | 4/2 | 1d8 + 2d6 | Athletics, Discipline | Regeneration, Second Strike, Survival ×2, Athletics ×2, Discipline ×2 | 0.86 / 0.80 | 0.64 / 0.60 | 4.39 / 5.39 | 9.82 / 9.60 | 0.90 / 0.93 | 0.93 / 0.83 |
| W wraith | 5 / 5 | 4/2 | 1d6 | Light Weaponry, Stealth | Energy Drain, Athletics ×2, Discipline, Survival | 0.82 / 0.80 | 0.51 / 0.55 | 4.58 / 4.59 | 2.40 / 1.93 | 0.67 / 0.78 | 1.00 / 1.00 |
| P phantom | 8 / 8 | 4/3 | 4d4 | Athletics, Stealth | Stealth ×3, Discipline ×2, Survival ×2, Athletics | 0.74 / 0.75 | 0.57 / 0.70 | 7.59 / 7.46 | 6.81 / 7.00 | 0.65 / 0.70 | 0.97 / 0.94 |
| X xeroc | 10 / 7 | 2/2 | 4d4 | Heavy Weaponry, Stealth | Object Guise, Heavy Weaponry, Stealth ×2, Athletics ×2, Discipline ×2, Survival ×2 | 0.98 / 1.00 | 0.60 / 0.65 | 4.41 / 4.95 | 7.58 / 6.50 | 0.66 / 0.80 | 1.00 / 1.00 |
| U black unicorn | 8 / 7 | 4/3 | 1d9 + 2d9 | Athletics, Discipline | Tough Hide, Second Strike, Survival ×2, Athletics ×2, Discipline ×2 | 0.58 / 0.55 | 0.64 / 0.65 | 7.58 / 9.01 | 11.14 / 13.00 | 1.02 / 1.05 | 0.33 / 0.22 |
| M medusa | 12 / 8 | 4/2 | 3d4 + 2d5 | Heavy Weaponry, Discipline | Confusing Gaze, Second Strike, Heavy Weaponry, Athletics ×4, Survival ×3, Discipline ×2 | 0.86 / 0.80 | 0.80 / 0.70 | 5.61 / 7.00 | 15.23 / 14.70 | 1.04 / 1.04 | 0.35 / 0.31 |
| V vampire | 8 / 8 | 3/2 | 1d10 | Heavy Weaponry, Discipline | Drain Vitality, Regeneration, Tough Hide, Athletics ×2, Survival ×2, Discipline | 0.72 / 0.80 | 0.65 / 0.70 | 7.15 / 7.00 | 4.90 / 3.85 | 0.93 / 0.93 | 0.97 / 1.00 |
| G griffin | 17 / 13 | 4/2 | 3d5 | Heavy Weaponry, Athletics | Regeneration, Heavy Weaponry ×4, Discipline ×4, Survival ×4, Athletics ×4 | 0.87 / 0.85 | 1.00 / 0.95 | 9.04 / 10.37 | 14.87 / 16.15 | 1.09 / 1.09 | 0.05 / 0.01 |
| J jabberwock | 18 / 15 | 4/2 | 2d12 | Heavy Weaponry, Athletics | Heavy Weaponry ×3, Discipline ×5, Survival ×5, Athletics ×4 | 0.85 / 1.00 | 0.90 / 1.00 | 7.97 / 10.10 | 16.48 / 18.00 | 0.90 / 1.00 | 0.12 / 0.00 |
| D dragon | 10 / 10 | 4/2 | 1d8 + 3d10 | Heavy Weaponry, Breath | Tough Hide, Second Strike, Athletics ×2, Breath, Breath Weapon, Discipline ×2, Survival ×2 | 0.70 / 0.70 | 0.64 / 0.80 | 9.08 / 9.83 | 19.29 / 20.40 | 1.01 / 1.11 | 0.05 / 0.02 |

Seeds 0–14, four placements each, with four times the seeds for species that
seldom attack. The adventurer fights without retreating, resting or using items,
so a 0% win rate means "do not stand and trade blows".

Known misses:

- **Ice monster.** A hit always freezes, but a frozen target cannot be refrozen and
  has 400 ticks of protection, the deliberate guard against a freeze lock. It
  freezes at 0.18 per attack against 0.35. It also attacks a little more often, and
  hits more often, than Rogue's.
- **Kestrel and bat.** They wound for 0.3 and 0.2 Health more per attack than
  Rogue's, just past the tolerance, because 3d6 offers no chance between 26% and
  38% to match Rogue's 35%.
- **Jabberwock.** In band, but its 18 Hit Dice, above Rogue's 15, still fall in 8
  blows where Rogue's takes 10, and the adventurer won 12% of duels, not 0%.

**Behavior.** Every monster remembers its target for 5,000 ticks, never flees and
never judges the odds, as in Rogue. The orc is greedy and guards its Gold. The
flytrap, xeroc and ice monster hold their post and neither investigate nor raise
alarms. The phantom raises none. The dragon and medusa open with breath and gaze,
then close; in the arena, keeping their distance or looking ahead changed nothing.

Study-only arrangements let every species be measured without changing the
scenario: against the invisible phantom the adventurer wears see invisible, as
a Rogue player would; the revealed xeroc engages first; and the orc, flytrap and
xeroc get four times the seeds. The orc needs no edit: it is greedy, as below.
The arena itself now counts an admitted autonomous intention that fails at
execution as a lost turn, ending the encounter as a stalemate after eight in a
row, instead of rejecting the encounter.

Orc acquisition (fixed): the study once forced orcs to engage, which hid a
behavior difference. The package authored orcs as passive with Gold interest,
so they never attacked unless provoked; in Rogue a greedy monster that notices
the player heads for the room's gold, or for the player when there is none.
With the maintainer's approval TOR gained a `greedy` disposition: a greedy
species collects known Gold it can safely reach under its Gold interest and
otherwise acquires a visible hostile as a mean species does. Rogue's orcs use
it; the starter package keeps its passive orcs. The value is authored and saved,
within this branch's unreleased format bump. Measured without any study edit,
the orc attacked 166 times over seeds 0–15.

Signature effects (30 October 2026). Arena reports count the effects each
participant applied, and the study judges each species' signature per foe action.
Each encounter stands on a quiet floor of the species' depth (an arena `floor`),
so floor rules such as theft apply, and a ratio is judged only when its side made
at least 20 attack checks; species that seldom attack get four times the seeds.
Rogue 5.4.4 monsters never flee, so the package disables the
`low_health_flight` capability rather than editing species.

Results from the same study as the species builds:

| Species | Signature | Rogue | Measured | Foe checks | Within ±35% |
| --- | --- | --- | --- | --- | --- |
| I ice monster | freeze | 0.35 | 0.18 | 180 | No |
| R rattlesnake | Strength poison | 0.20 | 0.25 | 719 | Yes |
| L leprechaun | steal gold | 0.27 | 0.21 | 358 | Yes |
| A aquator | rust armor | 0.80 | 0.36 | 588 | Not judged |
| N nymph | steal magic item | 0.45 | 0.38 | 309 | Yes |
| F venus flytrap | hold | 0.70 | 0.72 | 1724 | Yes |
| W wraith | level drain | 0.08 | 0.08 | 731 | Yes |
| M medusa | gaze confusion | 0.50 | 0.60 | 579 | Yes |
| V vampire | maximum-Health drain | 0.21 | 0.18 | 1590 | Yes |

Rates are per foe attack, except the medusa's, which is per meeting: Rogue rolls
her gaze once, when she is first seen, so its cooldown (5,000 ticks) covers one
fight. The aquator is not judged because ring mail has only two points to rust.
The wraith's drain rider uses Lore against Physical defense and the vampire's
Spellcasting against Cognitive. The thieves' riders use natural attack against
Spiritual, because a theft rider must keep a check. Poison is resisted with
Athletics against 13.

Open limits: the dragon's breath is a ranged action in Rogue, not a hit rider, so
the per-hit target does not judge it. Rogue lengthens confusion that lands while the
player is already confused and grants no immunity afterwards, so `rogue.confused`
extends and has no expiry protection; with `keep` and 400 protected ticks, the
medusa confused at about half Rogue's rate.

Resolved engine defect: a held adventurer's AI basic melee against an adjacent
flytrap once failed with `InvalidPlan` when the flytrap's Clutch resolved first.
It no longer reproduces in 2,000 study encounters. A process test now requires
a held adventurer to attack after the Clutch with no failed turn; see the
[server bug register](../development/server-bugs.md#a-held-adventurers-melee-failed-after-a-flytrap-clutch).
Since archive v98 an AI turn that cannot be recorded discards its admission and
pauses autonomy rather than retrying the same queued choice. A choice that the
simulation refuses becomes a Wait; see
[a wanderer born without Health](../development/server-bugs.md#a-wanderer-born-without-health-froze-the-clock).

## Layer 2: run-shape targets

**Run summary.** [`rogue_campaign.py`](../../scripts/rogue_campaign.py) writes a
versioned summary per run: outcome, death depth, level on arrival at each depth,
ticks and commands per floor, share of time hungry, meals, rest episodes, final
level, Health and earned XP. Wanderer arrivals, kills by species, traps
triggered and food found are listed as unavailable from ordinary disclosures.

**Campaign harness.** Each seed starts a real server on `scenarios/rogue` and
drives the locked adventurer with the earned-route policy through the headless
client, settling paused work with disclosed permission. There are no purchase
decisions. The campaign aggregates death depths, mean level on arrival and the
hungry share. It is a fixed policy, not a model of human play: apart from
drinking a known healing potion at low Health it uses no potions, scrolls or
wands, and it eats only rations, so its deaths overstate Rogue's danger.

Searching when the known route is exhausted (stairs behind secret doors) and
waiting out refused steps let runs from depth 1 reach depths 3 to 5. Deep starts
(`--start-depth`) begin at a floor's up stairs with the model's level for that
depth, the median best armor from Rogue's expected armor finds, half the
expected healing potions and a spare ration; the bot drinks a known healing
potion below 40% Health. From depth 1 the adventurer reaches level 4 by depth 3
and 5 by depth 4 or 5, matching the model. Deep starts survive with that gear,
but the fixed bot earns little XP within its command budgets, so deep pacing is
not yet measured.

Two player habits keep the bot from dying of its own policy: when Weak or
fainting with no food it stops resting and heads for known down stairs, and it
keeps fighting an adjacent foe at low Health instead of walking away (escaping
only up stairs). Each run records the foes, phases and hunger over its last 30
samples and the hunger at death. `--work-root` puts saves and process logs on a
fast volume, and the headless client's output spool rolls over at 64 MiB, since
disk stalls on a slow volume blocked the harness past its reply deadline.

The campaign also reads the saved first-entry receipts and counts the items
that actually landed. [`rogue_generation_probe.py`](../../scripts/rogue_generation_probe.py)
generates 120 first floors: 0.56 food per floor against Rogue's 0.52 ordinary
rate (z = 0.6) and 3.7 items per floor, so generation matches the source.

**Targets.** Ratified by the maintainer on 29 October 2026: level on arrival
within ±1 of the model at depths 1–10 and ±2 at 11–26; food found against spent
within ×1.5 of the model per five-floor band; starvation at most 10% of deaths;
at least 75% of runs reach depth 4; every species with at least 20 measured
attacks within ±35% of its encounter targets.

## Food and the drought guarantee

Implemented. Food comes only from Rogue's sources: the starting ration, floor
items and monster carry chances. Two `chance_items` stages place nine attempts
each, with chances of 36% times their categories' share, so every item type's
expected count per floor equals Rogue's nine 36% attempts; a 64-choice band
limit is why there are two. Missiles keep Rogue's groups of 8 to 15.
[`rogue_item_table.py`](../../scripts/rogue_item_table.py) generates these
stages from the research tables.

The `food_drought` stage places one ration (or, one time in ten, fruit) when
three consecutive earlier first-entry floors and this floor's earlier stages
placed no food (`threshold = 2`: more than two earlier floors). Rogue increments
`no_food` before placing a new level's items and forces food when it exceeds 3,
so its fourth foodless level is the forced one; the package first used 3, one
floor late, until campaign starvation exposed it. The count is derived from the retained entry records, so no new
counter is saved; revisits, preparation and rollback cannot change it, and the
receipt audit recomputes it. See the
[authoring reference](../reference/scenario-packages.md#first-entry-population).

## Healing

With care disabled, healing is Rogue's: natural recovery, healing potions and
level-up Health. The recovery override (base 2300 ticks, −200 per HD, floor 150)
gives about 21 turns per HP at level 1 and 9 at level 7, close to the `doctor`
rate of 19 and 7. Regeneration's nutrition cost is zero, as in Rogue.

## Population, wandering, items and traps

- **Population.** The original calibration used four initial attempts per floor.
  The shipped scenario now rolls once per present room, with an 80% chance
  after successful gold placement and 25% otherwise. A treasure room appears on 1 in 20 floors, with monsters
  drawn one level deeper. The room limits the treasure roll, and the guard count
  is at least the treasure count plus two, up to room capacity. Guards acquire
  visible enemies even for normally passive species.
- **Wandering.** The existing cadence (6,700–7,300 ticks, then 1 in 6 every 400)
  matches Rogue's one wanderer per 94 turns on average. Rogue omits the shared policy's optional living cap.
- **Items.** Rogue's counts and category/subtype weights, as above.
- **Traps.** The original calibration used one or two per floor. The shipped
  scenario now uses Rogue's depth-based chance and count, capped at ten.

## Progression pacing

Deep floors are too slow and dangerous for the fixed bot to measure pacing, so
[`rogue_pacing_model.py`](../../scripts/rogue_pacing_model.py) predicts it from
the tuned values: each foe's threat tier from its authored Hit Dice, ranks,
talents and sources, TOR's kill reward and threshold rules, and kills per floor
from the expected 3.9375 initial room encounters, Rogue's wanderer rate and treasure rooms. Like
the reference model, it assumes every monster is killed.

With the shared thresholds (100 + 100 per Hit Die) or the first early fit
(60 + 40), the adventurer falls behind deep: level 10 at depth 26 where Rogue's
model expects 14. Kill rewards shrink as foes fall below the adventurer's Hit
Dice, which already plays the part of Rogue's doubling thresholds, so the Rogue
rules ask 160 XP for the first new Hit Die, 6 more for each later one, and give at
least 5 XP per kill, refitted to the Hit Dice above. That keeps every depth from
1 to 26 within one level of the model (mean error 0.15 levels). The campaigns below predate this fit; play has not
confirmed it.

## Milestones

The table records the format changes at each original milestone, not current
compatibility. The subsequent [item appearance and identity migration](../art/rogue-item-model-coverage.md)
did not retune these mechanics. See [current formats](../status.md) for compatibility.

| Milestone | Status | Historical format change |
| --- | --- | --- |
| 1 | Implemented: capability switches, growth schedules and the `scenarios/rogue` package | Protocol 67, save 65, scenario 36 |
| 2 | Implemented: reference model, targets, encounter study, run summary and campaign harness | No |
| 3 | Implemented: value tuning of all 26 species; rebuilt in December from Hit Dice, stats and purchases alone; greedy orc acquisition | `greedy` disposition and low-Health flight capability, within the 65/36 bump |
| 4 | Implemented: Rogue item table, grouped missiles and the drought guarantee | Within the 65/36 bump |
| 5 | Implemented: treasure rooms; wandering and initial counts already match | No |
| 6 | Implemented: recovery, regeneration cost and XP thresholds fitted at every depth by the pacing model; tolerances ratified | No |

Package edits regenerate certificates and run
`python scripts/test_scenario_references.py`. Each milestone updates the
[player guide](../play/rogue.md), the [Rogue plan](rogue.md),
[status](../status.md) and the references it changes.

## Acceptance

- Every species is inside its encounter tolerances against the reference build.
- Campaign metrics are inside the ratified run-shape tolerances on a fixed seed
  set.
- The drought guarantee works across rollback, restart and replay.
- The Rogue profile leaves no non-Rogue mechanic enabled, and each disabled
  mechanic still works in a scenario that enables it.
- Engine adaptations are recorded as deliberate differences, not tuned away.

### Acceptance results (30 October 2026)

These results describe the species and pacing values of that date. The December
species builds have their own encounter study above; the campaign has not been
rerun with them, and foes now attack at Rogue's tempo, so expect more deaths.

[`rogue_acceptance.py`](../../scripts/rogue_acceptance.py) checks the ratified
tolerances against a sixteen-seed campaign from depth 1 (seeds 0–15, 3,000
commands per floor, 15,000 per run) and the final encounter study, with the
orc measured under its own greedy acquisition.

| Tolerance | Result | Evidence |
| --- | --- | --- |
| Level on arrival, pacing model | Pass | Depths 1–26 within one level |
| Level on arrival, campaign | Pass | Mean 1, 3.0, 4.6, 5.5, 6.0, 6.2, 6.6, 6.8 and 7.0 at depths 1–9 against 1, 3, 4, 5, 5, 6, 6, 7 and 7 |
| Encounter ratios | Pass | 26 species, 117 judged ratios, all within ±35% |
| Food found against spent | Pass | 0.93 of the model's ratio at depths 1–5 and 1.03 at 6–10, at the bot's pace |
| Runs reaching depth 4 | Pass | 13 of 16 |
| Starvation share | Waived: bot-limited | 5 of 9 deaths |

The maintainer accepted food as matching Rogue and waived the starvation share
as a limit of the bot, not the tuned values (30 October 2026). `rogue_acceptance.py
--waive starvation` records that: the waived check keeps its own failing result,
`pass` covers every other check (it passes, including all 128 judged encounter
ratios) and `pass_without_waivers` stays false:

- Generation matches the source: 0.56 food per first floor over 120 floors
  against Rogue's 0.52 ordinary rate, and the drought guarantee now forces food
  on the fourth foodless floor, as Rogue's `no_food` counter does.
- At Rogue's rates a floor yields about 780 turns of food. The bot spends about
  980 turns per floor at depths 1–5, much of it resting to full Health, so long
  runs starve by arithmetic; four of the five starved runs ate all or nearly
  all the food they picked up. One rested for 900 turns and then descended past
  uncollected food.

Fixes made while measuring:

- Levels on arrival compared ticks as text, crediting later level-ups to
  shallow floors; earlier campaign level results were unreliable.
- The starvation check judged any empty spell during a run; it now uses the
  server's named cause of death, falling back to the hunger at death for older
  runs.
- A failed closing save no longer discards a finished run. Three concurrent
  debug servers with 35–70 MB saves fell behind on saving ("Saving is behind
  schedule") until an explicit save reply timed out; this is recorded as a
  possible persistence performance issue, not investigated here. One cause,
  writes that waited for the maximum age under continuous play, was later
  fixed ([server bug register](../development/server-bugs.md#continuous-play-fell-behind-on-every-background-save)).
