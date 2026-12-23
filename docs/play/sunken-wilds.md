# The Sunken Wilds

[`scenarios/sunken-wilds`](../../scenarios/sunken-wilds/scenario.toml) is a
cavern country under the roots of the world. Every creature in the current
catalogs lives somewhere in it, in eleven factions with their own quarrels.
There are no staircases. The wilds lie side by side, and you walk from one into
the next through openings in their walls.

**Goal:** take the heartstone from the dragon's hoard in the Ember Roost and
carry it back to the camp where you started.

```sh
cargo run -p tor-server --bin tor-server -- --scenario scenarios/sunken-wilds --character 1 --seed 7 --save saves/wilds.db
cargo run -p tor-client-ascii -- --actor 1
```

`--character 2` plays the Mage instead. Both are the
[Rogue presets](rogue.md), with Rogue's starting kit and one unspent
advancement point. Run the server and client in separate terminals with the same
private `TOR_SERVER_TOKEN`. The seed picks each wild's layout and inhabitants.

## The map

| Region | Kind | Who lives there | Ways on |
|---|---|---|---|
| Delvers' Camp | authored | nobody; rations, bandages and potions | east to the meadow |
| Rootwild Meadow | generated | emu and quagga herds, a centaur band, raiders, kestrels | west, north, south, east |
| Scree Warcamp | generated | the orc warband, hobgoblins, a troll | west, east |
| Geode Glade | generated | nymphs that move together, solitary leprechauns, flytraps | south, east |
| Drowned Fen | generated | snakes, aquators, flytraps, a bat swarm | north, east |
| Rime Hollow | generated | yeti packs, ice monsters, a jabberwock | west, north |
| Threshold Ruins | generated | ruin scouts, stone guardians, ember wisps, a medusa | west, south, east |
| Root Barrow | generated | zombie packs, wraiths, a phantom | west, east |
| Drowned Chapel | authored | a vampire; a ghostly plane over it with two ghosts | west, north |
| Ember Roost | authored | the dragon on its hoard, two griffins, a xeroc, a bat | west, south |

Two ways lead to the roost, both starting in the meadow. The northern way
reaches the ruins, through either the glade or the warcamp and Rime Hollow.
The southern way goes through the fen, the barrow and the chapel. Generated
regions keep their layout and creatures for a given seed.

## Factions

| Faction | Members | Hunts |
|---|---|---|
| Herd | emu, quagga | nothing; flees hunters |
| Grove | centaur, black unicorn | the warband and the undead; allied with the herd and fey |
| Fey | nymph, leprechaun | delvers; wary of the warband |
| Warband | orc, hobgoblin, troll | delvers, herd, grove, fey, frost, scavengers |
| Fen | snake, rattlesnake, aquator, venus flytrap | delvers, herd, fey, warband, scavengers |
| Sky | bat, kestrel, griffin | delvers, herd |
| Frost | yeti, ice monster, jabberwock | delvers, warband |
| Undead | zombie, wraith, vampire, phantom, ghost | every living faction |
| Wyrm | dragon, medusa, xeroc | the warband and scavengers, not delvers |
| Wardens | stone guardian, ember wisp | delvers, scavengers |
| Scavengers | ruin scout | the wardens and the warband |

Hostility is one-way: the herd is hunted but hunts nobody. Rival factions fight
each other without you, so the warband raids the herd while the centaurs ride
down raiders. Watching from a distance is often safer than joining in.

## What the scripts add

The package's [Luau script](../../scenarios/sunken-wilds/scripts/wilds.luau)
handles the goal and these events:

- **Rally.** When a raider joins a fight in the meadow or the warcamp, the
  script puts it in one war band, so the raiders gather and fight together. A
  war-horn tells you when it happens.
- **The hunt.** When something attacks a grazing animal, the herd's nerve
  breaks and it flees. You hear hooves drumming.
- **Fey thieves.** Take gold in the glade while a fey creature is nearby, and
  every fey creature there hears the cry of "Thief!".
- **The chapel.** A death in the Drowned Chapel wakes its vampire. Its ghosts
  live on a plane over the chapel and can reach across it.
- **The hoard.** The old dragon is slow and ignores delvers. Taking the
  heartstone makes a Stealth check: if it fails, the dragon wakes and comes for
  you; if it passes, the dragon sighs and sleeps on. The griffins look either
  way.

Each region also describes itself when you first enter it.

## Limits

The scenario's balance is not tuned. The deep creatures come from the Rogue
catalogs at their full strength, and several wilds can kill a delver who
lingers. Monsters in busy wilds take time to move, so play can slow when
large groups fight each other.
