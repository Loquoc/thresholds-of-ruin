# Rogue tutorial: The Way Back

An authored first adventure for the ASCII client, using standard Rogue
mechanics. The procedural campaign is unchanged.

## Play the tutorial

From the repository root, validate and check the scenario:

```sh
cargo run --locked -p tor-server --bin tor-scenario -- validate scenarios/rogue-tutorial
cargo run --locked -p tor-server --bin tor-scenario -- check scenarios/rogue-tutorial
```

Set the same private `TOR_SERVER_TOKEN` in both terminals as in the
[repository quick start](../../README.md#play-from-source). Start with a new
tutorial-only save. Do not use a campaign save.

```sh
cargo run --locked -p tor-server --bin tor-server -- --listen 127.0.0.1:4000 --scenario scenarios/rogue-tutorial --seed 42 --save rogue-tutorial-test.db
```

In the second terminal, open the native client:

```sh
cargo run --locked -p tor-client-ascii -- --connect 127.0.0.1:4000 --actor 1
```

Start with the `Goal:` line and tutorial messages. This launch leaves
auto-pickup off. To take an item, stand on its square and press `,`. Use
`?` for Help and Ctrl-P for earlier messages. See the [ASCII controls](../../docs/play/ascii.md).
Press uppercase `S` to save and close the client. To resume after stopping
the server, use the same save and omit `--seed`.

## Teaching sequence

The main route introduces one decision at a time: move and open a door,
collect food, find a hidden route, handle a live guard, then bring the Amulet
back out. Practice a rule safely before relying on it under pressure. Optional
lessons branch off where that knowledge is already useful; none is required
for the final ascent.

| Area | Learn by doing |
| --- | --- |
| Practice Hall | Move, open a door, pick up and eat a ration when hungry, and use Search to feel for a secret door in a dark doorway. |
| Trial Cellar | Open a doorway, fight or retreat, check Health, and recover at the cost of food. |
| Optional firing line | Wield the rolled practice bow, cancel without spending ammunition, then aim and fire. A normal Remove Curse scroll is available if the bow sticks. |
| Supply bench | Identify a potion by exact choice. The name changes but the bottle doesn't; declining does not refund the scroll or block the route. |
| Optional equipment rack and ring tray | Remove and re-equip carried armor and weapons. Wear and remove a known ring; weigh its benefit against extra hunger. |
| Optional Lamp Practice | Compare reversible torchlight with a real Room Light wand or staff (both use `z`). Identify the charge count of one device, not its identical-type companion. Try blindness in safety and use the labeled remedy. |
| Optional Crooked Passage | Discover and examine a rust trap, then take the safe detour to the same cache. |
| Quiet Vault | Use either the ordinary long route or a Search shortcut without step-by-step directions. Retrieve the Amulet, navigate back using remembered stairs, and take the final ascent. |

Standing at the final stairs is not victory. An early trip outside is
reversible. In procedural Rogue, the Amulet can relocate when re-entering
a deep floor after dropping it.

The cellar guard stays downstairs so you can practice recovering safely.
In regular Rogue, monsters can follow you up or down stairs.

The catalog matches stock Rogue except that the practice light devices start
with a fixed charge count, which players still have to learn. The rules
match stock Rogue except for a lower starting food
reserve, so the player can see ordinary hunger on the way to the first ration
rather than wait for it. The hunger thresholds and food effects are unchanged.
The apprentice has
the stock build; the ration is placed as a lesson and a few teaching items are
known. Luau only gives guidance or advances gates from actual gameplay facts.
The first secret doorway stays dark during the lesson, so ordinary visual
perception cannot reveal it. Tactile Search finds it; opening it is a separate
action. The optional vault shortcut still follows ordinary discovery rules.
Never use wizard actions to rescue a playtest.

## Playtest separately from automation

On a disposable save, check native `f`, Tab and Esc without spending a turn
or arrow, Shift+Period/Comma for stairs, and lowercase `s` versus uppercase
`S`. Reopen the same save and compare goal and position. Inspect wrapping,
menus, Help and History. For a beginner trial, give only the launch and in-game
instructions; note the first confusion, whether it is recoverable, and whether
the learner can explain the return objective. A headless run does not prove
physical keys or novice comprehension.

Further lessons can cover combat interruptions and recovery, changing an
escape plan under pressure, and a broader unguided expedition. Keep each
optional exercise focused on a decision the player can use in the campaign.
