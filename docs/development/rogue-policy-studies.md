# Studying Rogue-O-Matic decisions

The clearest result so far is a single autonomous victory on development seed
71052. The `remember-falls` study bot recovered the amulet and escaped after
19,816 actions with 91/91 HP and 1,298 nutrition reserve. It recognized a
previously visited square near a fall and followed a remembered upstairs.
The ordinary bot and the study bot use different policies. A win on a seed
used to develop the route establishes feasibility. Fresh paired campaigns
measure how often an opportunity occurs and whether acting on it helps.
See the [return-route evidence](rogue-o-matic-findings.md#following-a-remembered-staircase-around-the-hole).

The ordinary bot has since changed. On 40 fresh seeds it won six games, against
one for the previous version on the same seeds. See the
[paired comparison](rogue-o-matic-findings.md#footwork-floor-plans-and-the-corner-rule-fresh-seeds-8200182040).
A later revision that maps floors 1–14 before descending won seven of 20 further
seeds, against three for that version. See
[whole floors](rogue-o-matic-findings.md#whole-floors-unseen-bodies-and-a-server-freeze-fresh-seeds-8300183020).

Those win rates predate the rebuilt Rogue monsters and do not describe the current game.
Against the rebuilt monsters, the version from pull request 261 and the revision that
[stops counting blows from fallen foes](rogue-o-matic-findings.md#foes-that-kept-striking-after-they-fell)
played the same 240 fresh seeds on the same server, with a budget of 40,000 actions each:

| | Seeds 110001 to 110120 | Seeds 111001 to 111120 | All 240 |
| --- | --- | --- | --- |
| Mean deepest floor | 6.5 to 7.9 | 5.6 to 7.4 | 6.0 to 7.7 |
| Paired difference | +1.48 ± 0.64 | +1.85 ± 0.60 | +1.67 ± 0.44 |
| Games ending by floor 3 | 40 to 37 | 58 to 39 | 98 to 76 |
| Games reaching floor 12 | 21 to 28 | 17 to 27 | 38 to 55 |
| Amulets | 0 to 2 | 0 to 2 | 0 to 4 |
| Wins | 0 to 1 | 0 to 2 | 0 to 3 |

Errors are one standard error. Most single changes between the two versions were too small to
measure alone, so this shows their sum and not which of them helped.

## What runs in a normal game

| Review area | Behavior and code |
| --- | --- |
| Ordinary decisions | [Adventurer](../../scripts/rogue_player.py) prioritizes combat, recovery, items and navigation. The branch improves handling of a blocked bow, interrupted arrow pickups, draining attacks and exhausted exploration routes. |
| Ammunition and equipment | [Loot selection](../../scripts/rogue_loot.py) and [gear decisions](../../scripts/rogue_gear.py) account for whether the bot can use its bow and whether retrieving arrows is safe. Compare ranged opportunities, injuries and recovery time across the whole game. |
| Footwork | The [planner](../../scripts/rogue_tactics.py) chooses when to step, wait and swing near a foe. When it abstains, the older combat and retreat rules decide. |
| Floor plan | The [layout model](../../scripts/rogue_layout.py) points exploration and wall searches at room slots that may still hold the missing stairs. |
| Search | [Search history](../../scripts/rogue_search.py) distinguishes searching directly beside a wall from searching nearby. If the downstairs is missing, the bot can use its remaining search sites with a visible enemy outside melee reach. |
| Measurement | The [runner](../../scripts/rogue_runner.py) records the chosen action and its outcome. The [cohort runner](../../scripts/rogue_o_matic_cohort.py) archives the ordinary policy and bindings and summarizes traces. The [decision streak analyzer](../../scripts/rogue_decision_streak.py) locates long stretches without map growth. |
| Experimental policies | The [position study](../../scripts/rogue_position_study.py) selects the trial explicitly. Wraith sightings live in [wraith exploration](../../scripts/rogue_wraith_study.py). Remembered falls and return stairs live in [fall exploration](../../scripts/rogue_fall_study.py). The latter mode also includes the corridor-end and vampire-pursuit trials. |

## Reproduce a comparison

Run from the repository root with Python 3.11 or newer, the installed local
Python bot client and a matching debug server and headless client. Use the
same server, bindings, scenario and seed for both arms. The historical
campaigns used an existing debug build. New builds from main can
produce different trajectories. [Python bot setup](../reference/bot-client.md)

The following PowerShell example captures a corridor decision, reopens it
with a longer follow-up, and runs the return-route policy from an ordinary
opening. Each output directory must be new.

```powershell
$runRoot = (New-Item -ItemType Directory -Force .local).FullName
cargo build -p tor-server -p tor-client-headless
python -m pip install ./crates/client-bot
$env:TOR_TEST_BINARIES = (Resolve-Path target/debug).Path
$server = Join-Path $env:TOR_TEST_BINARIES 'tor-server.exe'
python scripts/rogue_position_study.py corridor-pairs 71053 --server $server --budget 120 --horizon 20 --output "$runRoot/corridor-capture"
python scripts/rogue_position_study.py revisit 71053 --server $server --positions "$runRoot/corridor-capture" --budget 120 --horizon 200 --output "$runRoot/corridor-revisit"
python scripts/rogue_position_study.py remember-falls 71052 --server $server --output "$runRoot/fall-campaign"
```

1. **Find a decision that could change the outcome.** Use the cohort trace to locate a stall, injury, retreat loop or missed item opportunity. Record seed, tick, policy version, opening conditions and what the player could see. Server-side maps and journals can explain a result afterward. Gameplay decisions use the player's observations.
2. **Change one decision in a saved position.** The pair modes cover rest versus potion identification (`pairs`), scouting versus descending (`food-pairs`), a move versus searching in place (`search-pairs`), and corridor exploration (`corridor-pairs`). Each branch gets an independent server save and a copy of the observed player's memory. The runner verifies the restored observation. `--at-tick` selects an eligible decision. `--horizon` counts branch actions, including the first.
3. **Check the capture.** In each seed directory, `capture.json` identifies the policy files, opening and position databases, capture tick and action-prefix digest. `pair.json` records branch outcomes. Revisit reconstructs memory by replaying the opening and checks the hashes before comparing actions. A standalone `--opening` starts a fresh bot with empty memory. Source hashes now identify the imported policy modules, including copies selected for a trial.
4. **Test the whole policy.** Use the same fresh seeds for the ordinary and experimental policies, a fresh output directory per arm, and enough actions to reach a terminal outcome. For example, compare `rest` with `wraith-memory` for sighting memory, or `pursued-vampire` with `remember-falls` for fall routing. Read `seed-<seed>/summary.json` for decision counts, terminal reason, actions, ticks, health and depth. Record seeds where the rule never fires. Distinguish victory, death, route exhaustion and hitting the action budget. Depth is the bot's estimate and can drift after falls.

## What the trials support

| Question | Saved position or development run | Full-run evidence |
| --- | --- | --- |
| Identify a potion while resting? | In a supplied injured opening with extra healing, identification cut recovery from 10,500 to 200 ticks. The supplied poison opening gave equal recovery times. | Three ordinary seed pairs never offered the scroll and unknown potion together during a recovery wait. See [potion trials](rogue-o-matic-findings.md#rest-versus-potion-identification). |
| Explore away from a remembered wraith? | On 71019 the trial mapped 12 new cells in 600 actions and ended at 30/60 HP. The control added none and ended at 60/60. | Nine of twelve fresh pairs saw no wraith. The other three showed no gain in maximum depth. See [wraith trials](rogue-o-matic-findings.md#exploring-away-from-a-remembered-wraith). |
| Keep following a remembered upstairs? | The persistent route escaped the saved return fork in 192 actions. The full replay of 71052 won. | Neither of two fresh pairs selected a detour. A fresh-seed victory rate remains unknown. |
| Keep searching when a foe is visible outside contact? | On 71076 the ordinary search change got past a floor-12 stall and reached floor 17 before death. On 71073 it exhausted the remaining search sites. | Fresh seed pairs 71078 and 71079 had identical terminal ticks and depths within each pair. See [search trials](rogue-o-matic-findings.md#searching-while-a-visible-enemy-is-outside-melee-reach). |

## Open experiment on seed 71073

The control stopped at tick 487,754 with 42/42 HP, 1,737 nutrition reserve
and no known downstairs. It had fallen and still labeled the current floor
6. The saved world placed it on floor 7. Its floor-6 map contained two known
upstairs, only one reachable from its current square. The journal showed
four searches directly beside one concealed door and no visit to the region
containing the downstairs.

A local comparison restored the same saved game and serialized policy memory
for both arms. The control immediately reproduced the stop. The alternative
waited for an ordinary `no_disclosed_route` decision with no visible enemies
and a ready Search ability. It selected reachable squares beside a wall or
an unmapped cardinal neighbor with fewer than five searches from that square.
It used the ordinary search and movement decisions at those sites. The extra
pass accounted for 578 actions, including travel. At the 2,500-action cutoff
the trial had descended three times and had 54/54 HP and 493 reserve. The
journal placed it on floor 10 while the bot reported floor 9. The fork
resumed ordinary decisions outside its extra search pass.

To repeat this custom fork, run seed 71073 from its ordinary opening with
`remember-falls` and retain the server save and the observed `FallExplorer`
when `choose` first returns `no_disclosed_route`. Make two copies of the
closed save and policy memory. Reopen each with `campaign`, check the
decision tick and cell key against the capture, and run `play` for at most
2,500 actions. Use the ordinary chooser in both arms. In the trial only,
on an eligible stop, enumerate `memory.reachable(turn.cell.key)`, filter on
`search_history.attempts_at(site.key) < 5` and the boundary condition above,
then pass those keys to `search_at_sites`. Continue using the normal
admission and observation hooks. The extra pass can activate more than
once. This fork used the restored player's chooser directly during follow-up.
The command-line pair modes capture decisions with a proposed action, so
capturing this actionless stop requires the custom hook.

This five-search rule is a local experiment. Its full-campaign outcome and
fresh-seed performance are open. The next comparison should record when the
extra pass activates, whether it finds a route, how much food it costs and
how the run ends. Separately, replaying the fall can establish which
player-visible signal would let the bot keep the two floors' maps distinct.
