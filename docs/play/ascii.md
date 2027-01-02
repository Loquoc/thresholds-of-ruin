# Playing in ASCII

`tor-client-ascii` is a native windowed frontend for the game, laid out like
NetHack's terminal interface. It renders only the server's disclosed
observations and shares the same connection/state validation as the text
client. Windows and Linux/X11 are tested.

New to Rogue? Start with [The Way Back](../../scenarios/rogue-tutorial/README.md),
a separate ASCII tutorial. Use a fresh tutorial save, not your campaign save.

Wizard accounts can press F7 to enter an administrative command. Enter sends it
and Esc cancels. `creature inspect 2` opens the private report for loaded actor 2;
Up/Down and Page Up/Page Down scroll it. Tab opens **Strike sources**;
Up/Down and Enter choose natural, selected melee or a granted ability. Within
strike details, `[` requests the previous page and `]` the next; scrolling stays
within the current page. Esc returns to source selection, then the main report,
then closes it. A “Uses selected melee” marker can be followed through Tab and
**Selected melee**. Opening ordinary stats with Ctrl-X returns to the attached actor's
personal stats. Changed state, a snapshot reset or disconnect clears private
strike navigation; reopen the report after a stale-source error. See [wizard tools](../development/wizard.md).

## Screen

An authored objective, when present, appears on its own `Goal:` line below
the normal status rows. It does not replace Health or the message area.

- **Message area** (top, three rows). Everything that happened since your last
  command, composed by the client from disclosed changes. Messages stay until
  you act again, then move to the message log (Ctrl-P). Prompts and refusals
  appear on the row below them.
- **Map** (the window's width). One map for every height; see [the map](#the-map).
- **Status lines** (bottom). Disclosed Strength, Speed, Intellect, Willpower,
  Awareness, Presence and hit dice, followed by your place/name and the
  scenario's current goal.
  The next two rows show health, Stamina (`Stm`), Focus (`Foc`), Mana, identified
  gold carried, time in ticks and conditions such as Recovering, Attack paused,
  Travelling or Running. Resource balances are current/maximum; `[-n]` marks
  the part reserved for paid work. Gold counts only identified currency, never
  names or appearances. Status keeps its readable type size and omits whole
  lower-priority fields rather than cutting numbers; `+` marks omitted fields. Press Ctrl-X for personal
  stats, `i` for carried currency, and use the action prompts for pending work.
- **Key hint and control** (bottom row). Whether you're in control, observing
  or spectating, and whether a request is waiting for the server.

Picking up one reachable floor stack immediately requests the whole disclosed
stack. Multiple stacks still open the letter/quantity selector; dropping always
asks. The server checks held units, capacity and ordinary action costs; a partly
reserved stack can be refused without moving anything.

Inventory, creature details, help and logs never take permanent space; they
open on demand over the map. Inventory groups items by category without changing
their inventory letters. In inventory and ordinary item pickers, use `<` or `>`
to change pages, or Up/Down to move the highlight. In inventory, Enter opens the
full item description, including any disclosed equipment details, without
taking a turn. Details wrap at word boundaries. Use Up/Down to scroll, Page Up
or Page Down to move a screen at a time, and Enter or Esc to return to the list.
An ordinary pickup or drop list keeps your highlighted item and typed quantity
when a live refresh still shows that choice in reach. If you move or lose that
choice, reopen the list rather than confirming a different item by accident.

Automatic running waits for both your character's turn and permission to submit
the next action. It sends only one step at a time. A stale or rejected request
stops the run; review the new state before starting it again. Visible creatures,
messages and uncertain terrain still stop running intentionally.

### Messages

The client composes messages from the shared narration of each disclosed
observation (see [client narration](../architecture/clients.md#narration-and-stream-recovery))
and leaves out what the screen already shows: your own steps and waits,
"You can act again" and "You must wait", hit point lines, routine preparation
for your basic attack, and creatures leaving sight. Your ordinary attack reads
"You hit the ruin scout." or "You miss the ruin scout." Names come only from
disclosed observations; an unnamed target remains "something" or "the figure". Death,
interruptions, special abilities and actionable failures keep their own messages.
Starting and finishing item work reads as the finished action, adding
"It was a potion of poison." when the item turned out
to be something else; a repeated line is counted ("(x3)"). After you move it
says what's underfoot ("You see here a sword.", "There is a staircase down
here."). A creature is announced when it first comes into sight and again
only after at least 1,000 ticks out of sight, measured from its latest disclosed
departure rather than the previous arrival. A journey that stops short says why.

Scenario messages from the server appear in the same area, in order with
everything else. A tutorial reads `Tutorial: Press ',' to pick it up.` and a
hint `Hint: '_' travels to a known place.`; narration and any other style are
shown as plain text. The server names a control, never a key, so the message
always shows this client's own key: a direction key (`hjklyubn`) to move, `.`
to wait or rest, `s` search, `,` pick up, `i` inventory, `w`, `W` or `P` equip,
`q` drink, `r` read, `z` zap, `t` throw, `_` travel, `;` look, `o` open a door,
`S` save and close, and `?` help. Pressing `S` or the window close button
opens **Save and close? [y/N]**. Press Y to request a save. The window closes
only after the server confirms that the save is durable. N, Enter, or Escape
keeps the window open. If saving fails, the prompt explains why and lets you
retry. If the server has disconnected, cancel and reopen the prompt to confirm
closing **without saving**. Spectators can close their view without requesting a save.

When a turn's messages need more than three rows, the last row ends with
`--More--`. Your next key shows the next rows and does nothing else, so no
message scrolls away unseen; Esc skips to the end. Spectators can't page, so
they see the newest rows and are never held.

### Detection charts

Enter **#charts** to view server-disclosed Monster, Food, Magic or Mapping charts.
The catalog distinguishes live, historical, empty, inactive and unavailable data.
Capture time belongs to the retained sample; a later empty or unavailable attempt
is shown separately and does not relabel an old positive sample as current.
Charts appear only after the whole bounded transfer has been validated. A changed
view withholds stale rows while a fresh sample loads.

Use Up/Down and Enter to select a chart. Up/Down scrolls its text, Page Up/Page Down
pages occurrences, Tab returns to the catalog, and Esc closes. Coordinates retain
all three axes and belong to separate component panels; inconsistent joins show
positions as unavailable. Identical occurrences remain repeated. Unnamed monster
marks are simply “creature,” never inferred from a personal identity.

The screen is read-only, including for spectators: clicks, attack, pickup and
stair keys do not act on chart marks. Closing restores ordinary controls. Charts
never add sight, ordinary map coverage, item/actor targets or navigation routes.

Choose **Saved floor maps** in the chart list to open a previously acquired
Mapping survey, including after reopening a game. Up/Down and Enter select a
map; Tab returns to the chart list. The Mapping entry still opens the newest
survey. Selecting or switching maps costs no game time.

Mapping charts draw aligned historical marks using the ordinary map glyphs.
Areas stay in separate panels until the attached character has evidence of
how they connect. A later view can align the same saved marks after the
connection becomes known; opening the chart does not reveal the connection
or establish that it is passable.
Use Left/Right to step through views, < and > to jump up and down between
mapped heights in the current panel, and Shift+Left/Right to switch between
disconnected panels. Changing height keeps the same part of the drawing if
it is mapped there, or shows the closest mapped part. If an updated view
confirms the same saved drawing, it opens on the page you were viewing.
Heights are local to each panel, not named floors.
A 32-cell room and its surrounding walls can fit on one screen. Blank
cells are unknown, not open floor. A doorway or stair glyph shows
presence, not whether a door is open or which way stairs go. The `@` marks
your current position only when visible landmarks place you on that chart.
A blind teleport can leave the marker absent until you can orient yourself.
Scroll down for the individual marks, including
inconsistent observations that cannot be positioned. Reading a Magic Mapping
scroll also records new
terrain in the ordinary map where the survey can be aligned to the reader.
Newly mapped tiles use the same remembered styling as visited terrain. They
do not reveal items or creatures, grant stair travel or trap operations, or
place disconnected areas relative to the player. Opening an old chart is a
read-only action. A repeated read with no new ordinary terrain says so. Wall
normals use all three axes. Unsupported current scope is labeled independently
of any retained historical sample.

### The map

Each column of cells is drawn as what stands at your own height there:

| Glyph | Meaning |
| --- | --- |
| `@` | You (your whole body, however tall) |
| common asset glyph | A creature, using the shared asset vocabulary (for example `u` for an equine); `&` when its asset is absent, unknown or unavailable |
| `#` (blue-grey) | Wall |
| `#` (tan) | Low wall, ledge or step: solid at your feet, open above |
| `^` (blue) | A drop or pit: open at your feet and below |
| `^` (orange) | A discovered trap; its family may still be unknown |
| `.` | Floor |
| `<` `>` | Stairs up / down |
| `+` `/` | Closed / open door, at foot or head height |
| `)` `[` `!` `%` `(` `=` `"` `?` `/` `$` `*` | Items, by disclosed asset with class fallback, at your level or down in a drop |
| grey | Remembered, not in sight now |

Weapons (`)`), armor (`[`) and scrolls (`?`) use coral,
light blue and white glyphs, respectively. Both wands and staves use `/`;
read the item name in Look or Inventory to tell them apart from each other or
an open door. Inventory uses the same item glyphs and colors as the live map,
including potion colors. A potion's glyph and color follow the appearance assigned
for the game and stay the same when you identify it.

Undiscovered closed secret entrances look like walls. After discovery, use the
ordinary open/close controls; finding an entrance does not open it. A trap marker
does not mean the trap is disarmed. With **;**, select a current adjacent trap and
press **Enter** to examine an unknown mechanism. This is an explicit no-time
server action, not passive inspection; distant or remembered markers grant no
action. Known mechanisms are described without another action.

Map, look and inventory share the same current [asset palette](../reference/protocol.md#palettes-in-the-clients).
Authored names still identify things and commands. A palette-only update redraws
without waiting for a turn; a missed revision uses safe fallbacks until recovery.
Terrain assets tint floors, walls and doors without changing geometric symbols,
open/closed doors, stair directions or remembered-cell greying.

Heights more than two cells below or three above your feet aren't drawn: a
stair's far landing, a distant ceiling. Cells are a fixed size, so the map
never rescales; it stays centred on you. Remembered cells within the window
come from [map memory](#remembered-map). Creatures out of sight disappear.
No portal markers or region labels are shown; see
[observer scenes](../architecture/geometry.md).

## Run and play

Complete the [development setup](../development/setup.md), then start the server
with the [text guide’s launch commands](text.md#start-and-attach). Set
`TOR_SERVER_TOKEN` to the same token in the client terminal:

```sh
cargo run -p tor-client-ascii -- --connect 127.0.0.1:4000 --actor 1
```

Use `--observe` to attach without requesting control. Another client's ownership
does not prevent observation; press F3 once that client releases control. The
server address must be a numeric loopback socket address (IPv4 or IPv6).
Automatic server launch and packaged builds are not available; see [status](../status.md).

Auto-pickup starts off by default. Press `@` (Shift+2) during play to toggle
it without spending a turn. The first toggle uses all item classes unless
you specified filters at launch. Turning it off preserves your last selection.

Press `O` (Shift+o) or enter `#autopickup` to choose filters. Use Up/Down
to move, Space to toggle a row and Tab to select or clear all item classes.
The last row independently recovers items you fired or threw. For just those
items, clear the classes and check that row. Enter applies and enables the
selection. An empty selection turns pickup off. Esc discards edits.

Only the controller can change settings. The client remembers confirmed
choices when you release and regain control during the same session. For
startup preferences, use `--auto-pickup wand,potion` and/or
`--recover-own-projectiles`. Launching a new client resets the session.

A successful move can queue one ordinary pickup for the matching items on the
landing square. It costs the usual pickup time, not an extra Travel step. If
the batch cannot be picked up, all items stay put and your move still counts.
Dropping an item does not trigger pickup on the square where you stand.

`?` opens the Play help page. Use Left and Right to browse Combat and items,
Map symbols, and History and reports. Press Esc or `?` to close help.

When throwing or firing, choose the source, then aim with the map visible.
A direction key retains directional aim; clicking a currently visible map cell
selects that exact offset. Rays and device zaps also accept a visible-cell click
while their aim prompt is open. Remembered cells are not valid shot targets.
The prompt names the item, direction or cell, and confirmation keys.

The default letter layout follows the [NetHack 5.0 command keys](https://nethack.org/v500/Guidebook.html)
(the core item and movement keys also match [NetHack 3.6.7](https://nethack.org/v367/Guidebook.html)).
**Case matters:** `z` uses a device, whereas `Z` opens abilities. This is a key
layout for Thresholds' existing actions, not an implementation of every NetHack
command. There is no numeric-keypad mode.

| Key | Behavior |
| --- | --- |
| `h` `j` `k` `l` `y` `u` `b` `n`, arrow keys | Move one cell; after your own strike prefix, cancel-and-step when permitted; otherwise moving into a hostile creature attacks it (`--bump-attacks hostile\|any\|off`) |
| Shift + direction; `g` or `G`, then direction | Run using Thresholds' stop rules: a message, a creature in sight, or the way ahead not being open floor stops it. Any key stops a run. Both prefixes use the same rules; they do not introduce NetHack's differing corridor policies |
| `m`, then direction | One step without converting the movement into a bump attack; the server can still refuse a blocked step. Your current auto-pickup setting still applies |
| `<` / `>` | Go up / down where a stair or vertical link is |
| `.` or Space | Wait one action |
| `s` | Use your disclosed Search ability on yourself. This is a paid action, unlike look; nothing is invented if Search is not granted |
| `Z` | Choose a granted ability. Up/Down selects, Enter uses a self-only ability or opens its target/source picker, and Esc cancels; choosing is free |
| `f` | Fire with your equipped launcher. The sole launcher is selected automatically. Use the compatible quivered stack, automatically quiver a sole compatible stack, or ask which of several stacks to use. Aim or cancel with Esc. At the direction prompt, Tab switches to a map cursor: teal is short range, gold is long range, and red cannot fire. Move to a visible square and press period or Enter once to fire; Tab switches back |
| `#quiver` | Select preferred ammunition for your equipped launcher without aiming or spending a turn. Fire and Launch reuse the stack while it is compatible |
| `t` | Choose a disclosed hand-throw source and direction, then confirm. Fire can fall back to hand throws if no launcher choice is available |
| `@` | Turn automatic pickup on or off |
| `O` or `#autopickup` | Edit item classes and recovery of your own projectiles |
| `,` | Pick up. A lone object is taken at once; otherwise choose by letter (digits first set a count) |
| `d` | Drop: choose by inventory letter, digits first set a count |
| `w` | Wield a carried weapon, choosing it by inventory letter. If the socket is occupied, the client removes the old weapon, then equips the new one using normal timing. These are two server actions. Esc stops the shortcut, not a submitted action; if the second step is refused, the socket can be empty. Use `#equip` to fill a free secondary socket instead |
| `#secondary` | Choose a carried secondary weapon for this client session. The inventory marks the selection; setting it costs no turn |
| `x` | Swap the wielded and secondary weapons using the same Wield shortcut. With only a wielded weapon, put it away as your secondary; press again to wield it. The secondary choice changes only after the corresponding equipment action succeeds |
| `W` / `P` | Equip armor / an accessory; always asks, by inventory letter |
| `T` / `R` | Remove armor / an accessory; always asks, by inventory letter |
| `q` / `e` | Drink / eat: choose by inventory letter |
| `r` / `z` | Read a carried item / select a device then a direction; F6 / F12 remain aliases |
| `a` | Apply a carried portable light: choose an eligible light to ignite or extinguish it using its currently disclosed affordance |
| `o` / `c`, then a direction | Open / close an adjacent door |
| `i` | Inventory: letters, what's worn or in hand, and known equipment numbers |
| Ctrl-X | Personal creature stats: attributes, skills, defenses, resources, talents and granted abilities. Up/Down scroll, Page Up/Down page; Esc or Ctrl-X closes |
| `;` or `/` | Look: move a cursor, then `.` or Enter examines the cell (`;` and Space also work) |
| `_` | Travel: move the cursor, `<` / `>` jump it to the nearest known stairs, `.` or Enter travels (Space also works) |
| Left mouse click | Travel to the clicked known floor cell |
| `.` or Enter while aiming at a square | Fire at the highlighted square, using a visible creature’s height if present; Space does not fire |
| Any key during a journey | Show the rest of the journey at once; journeys can't be cancelled |
| `#` | Extended commands: type a listed command and Enter; Esc cancels |
| `?` | Help: commands and map symbols |
| Ctrl-P | Message log: earlier turns, newest at the bottom; Up/Down, Page Up/Down scroll |
| F1 | Save a screenshot of the current game screen |
| F2 | Game history from the server, opening at the newest entries; Page Up for older pages |
| F5 | Remembered places; Enter renames |
| F4 | Write a note anchored to the state where composition began; Tab switches private / actor-visible |
| F3 | Acquire actor control; `#release` gives it up |
| F8 / F9 | Resume or cancel eligible work when the server grants that control |
| F10 | Owner-only advancement/respec screen; [command and preview controls](advancement.md) |
| F11 | Escape a linked hold. A sole hold is selected immediately; otherwise Up/Down chooses and Enter confirms |
| Enter on the end screen | Close the victory or death summary |
| Escape | Cancel a prefix or selection, close what's open, or skip projectile playback; never quit from the map |
| `S` | Save pending accepted work and close the window through the normal shutdown path |

When caught in a bear trap, a movement key spends a turn struggling in place.
Keep trying until the trap releases, then move away.

For an extended command, press `#`, type its name without the leading `#`, and
press Enter. `#attack` retains the visible-target attack picker. `#charts` opens
read-only detection charts. `#discoveries` lists item appearances your character
has identified, even after the last matching item is used. Use Up and Down to
scroll. Esc closes the list. `#equip` and `#remove` retain the general equipment
menus, including tools; the letter shortcuts above filter by item class.
`#ignite` and `#extinguish` keep the explicit portable-light choices.
`#slower` and `#faster` adjust journey presentation speed (`--pace <ms>` sets the
start, default 75); `[` and `]` are reserved for pagination inside strike details.
Other listed commands include abilities, search, throw, fire, stats, inventory,
look, travel, places, note, report, screenshot, control, release, advancement, escape-hold, resume,
cancel, help and save. These select the same existing actions and menus, with
the same server authority checks. Tab completes a unique command-name prefix.
Enter confirms the command. Opening, completing or cancelling the editor costs no turn.

Unsupported NetHack mechanics are not bound to unrelated actions: force-fighting
an empty square, two-weapon mode, kicking,
and count-prefixed repeated commands are not added by this layout. In particular,
`X` does not toggle any of those mechanics. `a` applies only portable
lights; it does not break a wand or invent other tool uses. `Z` lists all disclosed
non-basic abilities, not a client-inferred spell list. Search, Throw and Launch
shortcuts require unambiguous current grants of the appropriate target kind.

When the selected ability permits a weapon choice, Tab in the attack, ability
or direction picker opens WEAPON. The first row preserves the default primary
weapon (or natural attack); other rows are your currently observed equipped
attack items and exact sockets. Up/Down selects, Enter returns to the original
picker, and Esc keeps your previous choice. Choosing a weapon creates no extra
attack. A changed observation clears the draft; a moved or missing item is
refused rather than replaced. Choose again before confirming. The same exact
choice is retained if the action also asks for supplies.
After choosing the target and any supplies, an explicit equipped choice opens
EXACT WEAPON ACTION PREVIEW. Review the server's cost bundle, time to the next
strike, and separate recovery, then press Enter to send that one exact action or
Esc to cancel. Enter cannot send it while the reply is pending. Resuming labels
start already paid and resolution reserved; a paid sequence prefix labels
settled costs with no new resource charge. Time to the next strike is not the
completion time for the whole sequence. Previewing reserves nothing and does
not promise affordability. A stale response refreshes the observation and
requires choosing again. The default row retains the ordinary immediate path.

Projectile abilities use a separate server-authored source picker. Choose the
ability with `Z`, then use Up/Down and Enter to select a listed source. For a
launch, select the equipped launcher first. Like quick Fire, Launch reuses
compatible quivered ammunition or announces and quivers the only compatible
stack. Multiple compatible stacks without a matching quiver choice open the
picker; no compatible stack reports that the launcher has no ammunition.
Cancelling aim spends nothing and keeps the quiver choice. Left and Right
request previous/next pages; an empty filtered page can still have more choices.
Movement keys then choose the direction. Esc cancels at every stage.
Tab opens the square cursor on the last accepted shot's square if no other
gameplay action was accepted and the square is still visible and in range from
the same position. The cursor remembers the square, not the creature, and
moving or cancelling it without firing does not change the remembered aim.
The server chooses one equipped or carried throwing source/socket per listed
item; the client never chooses an alternative socket or computes compatibility.
These menus use known item types and current inventory names, without requiring
instance-enchantment knowledge. Source selection does not promise affordability.
Every projectile enters the exact action preview above, including its full
source, direction and carried supplies, and requires Enter before sending one
gameplay command. Any changed observation, authority, equipment or ability clears
the pending choice; it is never automatically retried. The projectile flies
before the map shows its landing. Press Escape to skip the flight and show the
latest map without taking a turn.

For an ability that requires finite supplies, confirming its target opens the
SUPPLIES screen. The first choice uses carried inventory automatically. Up/Down
focuses an exact known carried or touch-reachable ground stack; Space toggles
stacks, and Enter confirms the checked selection (or the focused stack when none
are checked). At most 32 stacks can be selected. Escape cancels without spending
anything. The ability menu and stats show required supplies and active-time
cooldown remaining; the server still decides whether the action can start.

Inventory letters stay with an item for as long as you carry it; a letter
freed by dropping an item is reused. In a choice menu, letter keys choose
items rather than acting as commands; arrow keys and Enter also work.

When held, status shows the number of incoming holds. F11's choices name a
holder only while that creature is ordinarily visible; otherwise they say
"Unseen holder". Esc or F11 dismisses the choice without acting. A refreshed
observation clears an open selection, so a row can never silently change to a
different hold. Escape takes time and attempts to release exactly the chosen
hold; another holder can still prevent movement.

During your own multi-strike preparation, status shows the completed prefix,
next-strike delay and cancellation recovery debt. If the server permits it, a
normal direction key cancels that preparation and attempts one step atomically,
before bump-attack conversion. A blocked step leaves the sequence intact. F9
cancels in place and keeps the outstanding debt; F8 resumes eligible paused work.
Ordinary F8/F9 selection remains queued-first, while directional escape selects the
actual preparation even when unrelated work is queued. Enemy results can identify
a later strike or miss, but never reveal how many strikes remain.

Refusals are said plainly: a move the server refuses reads "You can't go that
way.", travel without a known route "You don't know a way there."

Use `#report` to write a play-test report through the same note editor. It saves
`PLAY TEST REPORT` followed by a blank line and your text as an ordinary
user-source note. Use the arrow keys to move the caret within a note or report,
including across wrapped lines. Shift+Enter inserts a line break and holding
Backspace deletes repeatedly. Visual wrapping does not add line breaks to the
saved text. The draft starts private; Tab changes the audience, Enter saves, and
Esc cancels. Its anchor is the state where composition began.
The heading reserves 18 bytes, leaving 4078 UTF-8 bytes for a nonblank body.
Reports do not capture a screenshot; screenshot capture is a separate command.
F4 and `#note` continue to save your text without adding a heading.

Press F1 from any game screen, or use `#screenshot`, to capture the next
presented game window as a PNG attachment
in a private frontend note in game history. It captures only this application's
1200 × 800 framebuffer, never the desktop or other windows, and anchors it to
that exact displayed snapshot. Only one upload is admitted at a time. Spectators
cannot upload captures. Reports and ordinary notes do not trigger it.
A successful upload means the server accepted it; normal background save flushing
and save-and-close still apply. If the outcome is uncertain, inspect history
before trying again. The existing diagnostic `--capture` file option remains
separate and does not upload anything.

Notes are user-source notes, limited to 4096 UTF-8 bytes. Advanced source/category
and historical-anchor commands remain available in the text client. The bitmap
renderer displays Basic Latin; other characters appear as `?` while the original
Unicode text is preserved in the protocol and save. Long labels end with `~`.

See [backend travel](../reference/movement.md#travel) for destination selection, progress, interruptions,
and compatibility. [Normal text play](text.md) uses approach intentions; its explicit `--script`
mode uses one-cell movement and immediate interactions.

Only one request is in flight at a time. Movement does not auto-repeat from
holding a key, and gameplay input while a request is pending is discarded rather
than queued into accidental extra turns. Invalid actions and unresolved choices
consume no time. Window resizing and redraws never advance simulation.

While aiming a throw or launch with a known range, a direction uses the height of
the first visible creature directly along it, and a selected or clicked square
uses its visible occupant’s height. Empty directions and squares aim level. An
elevated aim is a position, not a lock on the creature; moving bodies and terrain
can still change what the projectile hits. With no disclosed range, use the
ordinary direction controls.

### Needs server or protocol support

These would improve the client but need more than client changes, so they
aren't implemented:

- **Depth.** Observations don't say which floor you're on, so the status line
  can't show NetHack's `Dlvl`.
- **Turns.** Time is shown in ticks; a character's ticks per turn isn't disclosed.
- **Scenario appearance overrides.** The common asset vocabulary supplies
  glyphs and colours. Scenario-specific glyph/colour overrides, including
  Rogue's letter assignments, need the later palette-extension design.
- **Goal items.** The client has no disclosed marker identifying which
  carried or visible item a goal concerns; only its text says so.
- **Travel nearby.** Travel to a visible cell without a known route is
  refused; NetHack's travel moves as close as it can.
- **Stair landings.** Abstract stair landings arrive as ordinary cells far
  below or above; the client hides them by height. A flag on landing
  occurrences would make that exact.

The protocol already supplies an opaque cell key for a goal that has one (text
uses it for `go to exit`). A dedicated ASCII command or map marker for it would
be a client presentation improvement, not missing support in the protocol.

## Switch between clients and resume

1. Start the text client, take an action, and add a note if you like.
2. Start ASCII with `--observe`. It receives the same actor's state and live notes.
3. Enter `release` in text, then press F3 in ASCII.
4. Move around in ASCII.
5. Enter `#release` in ASCII and `control` in text to switch back.

Accepted actions and notes are saved in background batches. Normal player-window
exit waits for saving; a crash can lose recent play. See [persistence](../architecture/persistence.md). Restart
the server with the same save path and relaunch either frontend to resume.
The GUI keeps its last view with a disconnected status if the connection fails;
close and relaunch to reconnect. An uncertain request is not automatically retried.
Inspect history after reconnecting before repeating it. Disconnecting releases
control.




## Remembered map

Current cells use normal colors; previous sightings are grey. Terrain, doors,
stairs and ground items retain their last disclosed state. Creatures disappear
when they leave perception. Revisiting a cell refreshes it, including removing
items no longer there. Hidden changes never refresh memory.

Travel selection and left-click accept a column with a perceived **or remembered**
walkable cell at your foot level. Current observations override stale memory.
A room can reappear before the corridor linking it to you returns to the
screen. The server follows remembered connections up to 16 cells beyond each
horizontal edge. Longer detours can still leave gaps.
Unknown columns, columns known only at head height, walls and known closed doors
are rejected. The server handles stale obstacles using the character’s known
routes. The travel cursor’s `<`/`>` keys find known stairs; they do not browse
height. Height inspection belongs to the look cursor.

The server saves each character's last-seen appearances and witnessed spatial
relationships. Returning to an explored neighborhood or reconnecting hydrates
that character's memory. Rewind restores the selected boundary's knowledge.
Different characters do not share sightings, and spectators cannot teach them
new cells. The character's durable place names and navigation routes remain
separate from appearance memory.

The active chart covers 31 cells each side in x and 16 in y, with heights from
two below to three above the feet merged into one map: all 12,474 possible cell
positions fit. Bounded pages populate this window atomically while live input
and current observations remain available. Unknown cells stay blank; remembered
actors and actionable old item or door handles are never retained.

Shared opaque keys align successive views. After an unaligned crossing, the
server reconstructs placement from witnessed relationships, including rotations,
without consulting hidden current terrain. Ambiguous placements are suppressed
while independently certified cells remain. An exceptional projection or transfer
limit is reported as incomplete; it does not silently claim a complete map or
erase the last aligned chart. The bounded client cache is not the permanent
knowledge store, so older floors can be hydrated again after cache eviction.

F5 lists durable places. Up/Down selects; Enter edits and saves a name; Escape
cancels or closes. Spectators may read the list. Names are 1–80 UTF-8 bytes without
control characters or leading/trailing whitespace; renaming requires control.

## Combat, equipment and observation

Horizontal bump attacks use the disclosed creature drawn in the adjacent column,
including a locally adjacent flying body above foot height. Exact foot-height
occupants take priority; hostile-only mode never skips a displayed peaceful
creature to attack another above it. Distant high flyers leave ordinary movement
available. This selects a target only: the server still checks actual melee reach.


Use `#attack` to choose a visible creature, Up/Down to select and Enter to attack.
`--bump-attacks hostile|any|off` controls manual movement interpretation; the
default is `hostile`. Travel stops rather than attacking. Exact own HP and action
state appear in the status lines; look gives qualitative enemy injury and
hostility. Space continues recovery when unready, or waits normally when ready.
Repeat a valid interrupted attack to resume retained preparation. F8/F9 use
the server’s current readiness permissions for the selected intention. The HUD
and Help name the paused action and any item or target currently disclosed. F8
can resume eligible suspended or paused work. F9 can cancel eligible queued
work or combat preparation, but not item preparation. These controls do not
introduce a general travel-cancellation command.

In pickup and drop lists, Space marks or unmarks the highlighted stack, and
Tab marks all eligible rows across pages (up to 64). This skips ordinary equipped
gear and held lights with a known curse. The server still checks restrictions
you do not know about. Digits before Space
set the amount for that stack; otherwise the mark uses the whole stack.
Enter confirms the marked stacks as one action. Before confirmation, Escape
cancels without moving anything. Without marks, the item letter or Enter
still chooses one stack.

Equipment, removal, drinking and eating use inventory letters, with arrow/Enter selection
also available. Choosing is free; server execution controls timing and effects.
See [items](../reference/items.md) and [creature rules](../reference/creature-rules.md).
Victory/death summaries persist through restart. The [gameplay guide](gameplay.md)
describes what the default adventure actually contains.

`--observe` leaves a player credential unrestricted. For enforced read-only
access, configure the server’s spectator credential and use that value as the
client’s `TOR_SERVER_TOKEN`. Spectators receive actor-perspective state and
permitted history but cannot act, rename or write notes. See
[protocol permissions](../reference/protocol.md).

Wizard lineages show **WIZARD GAME** permanently. Setup and rewind produce fresh
snapshots; abandoned-branch drafts and selections clear. Public observations
remain actor-specific even in a wizard game. Privileged F7 inspection reports are
separate, clear on disconnect/reset, and never become ordinary map knowledge.

The Rogue scenario uses the Rogue 5.4 glyphs E for emu, H for hobgoblin, O for
orc, and R for rattlesnake. Potion colors follow their disclosed bottle
appearances. Scrolls use a white `?`.

## Diagnostics and acceptance

The native frontend uses Winit, a software pixel buffer, and bitmap glyphs. Windows and Linux/X11 are
supported; native Wayland is not enabled, so use XWayland or Xvfb. Follow
[setup](../development/setup.md) and [verification](../development/testing.md)
for native desktop prerequisites and the maintained test commands.

`--automation` reads JSON input events on stdin, such as
`{"type":"key","key":"right"}`. It reports frames only after successful native
presentation. `--report-ready` emits one compact record after the connected
window presents. The desktop launchers use this mode by default.
Set `TOR_PLAYTEST_REPORT_FRAMES=1` before launching to collect full frames for
diagnostics. Full reports serialize and write each changed frame, which can
stall input on slow writes. `--capture file.ppm` alongside `--automation` or
`--report-frames` writes the last presented framebuffer.
Each capture is published by replacing the destination only after the complete
PPM is written, so concurrent readers see one complete frame. On Windows, live
readers must share delete access to permit replacement; the test harness's
`read_capture` helper does this. A capture write or replacement failure is
reported as an error, rather than as a successfully captured frame.
Frames include the client's own `narration` of each observation, displayed `messages`, `map_tiles`,
full `status_lines`, fitted `rendered_status_lines`, and the modal `screen` (including the pickup selector). These options expose only the connected
actor’s disclosed state/history, potentially including the user’s private notes.
They do not bypass authentication, revisions, control or rules.

Native reports also identify each acknowledged key press and emit a separate
release acknowledgement after the window has processed its release. Consumers
must distinguish `frame` from `native_release` records; release records are not
newly presented images. The [test harness](../development/testing.md#failure-diagnostics-and-timing-evidence)
uses them to synchronize repeated genuine key presses without sleeps.

Diagnostic capture and reporting are synchronous and can delay input. Leave them
off during ordinary play. Timing fields and presentation budgets are explained
in [client architecture](../architecture/clients.md#native-presentation-and-diagnostics);
they do not measure physical keyboard-to-photon latency.

Acceptance suites include
[`test_ascii_process.py`](../../scripts/test_ascii_process.py),
[`test_ascii_messages_process.py`](../../scripts/test_ascii_messages_process.py),
[`test_ascii_memory_process.py`](../../scripts/test_ascii_memory_process.py), and
[`test_travel_process.py`](../../scripts/test_travel_process.py). They test real
frames, native input, control transfer, notes, memory, travel, recovery and saved
continuation. Input-model injection supplements genuine Win32/X11 events; it does
not replace them. Missing displays and failed native launches are test failures,
not successful headless fallback coverage.

The status lines show the current character's disclosed active conditions by
name, such as Hallucinating or See Invisible. A protection phase is not an
active condition. If the compact display runs out of room, `+` marks omitted
fields; use `#stats` for the full disclosed condition list.

Required nutrition appears as a hunger label on the status line and as reserve,
capacity and active-time progress in personal stats. Exempt creatures have no
hunger label. See [nutrition](../reference/creature-rules.md#shared-nutrition-eating-and-starvation).

### Paid identification choices

After an identify scroll is read and consumed, the server supplies one category
and its eligible carried items. Choose by inventory letter or arrows and Enter.
Escape declines this paid choice without refund; Escape in an ordinary item or
direction picker before submission is free. The choice is restored from server
state on reconnect. Selection clears on changed observations or control loss.
Only the owning player sees the choice and explicitly learned instance charges;
spectators see neither. Floor and inventory labels show the last learned count
for that item, not a new reading when the item is picked up. A single device
announced underfoot also shows its last-known count, if learned. If several
objects are underfoot, the move message still just reports a pile.
`#release` gives up actor control, `R` removes an accessory, and `Z` opens the
ability menu.

### Saved screenshot acceptance

The native process witness for saved captures should invoke `#screenshot` through
`--automation` after a reported frame, wait for its completion, then read the
attachment through the authenticated server API. Decode the returned PNG and
compare dimensions and RGB pixels to the same presented diagnostic framebuffer.
Assert that the entry is private, frontend-sourced, and anchored to the captured
snapshot, and remains readable after save-and-close and restart. Include a live
update during upload, repeated capture input while busy, spectator refusal, and
an interrupted upload that leaves no published partial attachment. Report and
ordinary-note submissions must not create screenshot attachments. These are
additional saved-capture witnesses, not replacements for diagnostic frame tests.
