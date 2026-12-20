-- Normal actions and stock rules drive these lessons. This script owns guidance.
local lessons = {}
local AMULET = "item.amulet.amulet-of-yendor"

local function tell(ctx, actor, text)
    ctx:message(text, { style = "tutorial", to = actor })
end

local function next_step(ctx, actor, step, goal, text)
    if ctx:var("step") >= step then return end
    ctx:set_var("step", step)
    ctx:set_goal(goal, { to = actor })
    tell(ctx, actor, text)
end

local function carries_amulet(ctx, actor)
    for _, item in ipairs(ctx:carried(actor)) do
        if ctx:item_identity(item) == AMULET then return true end
    end
    return false
end

local function when_open(facts)
    for _, fact in ipairs(facts) do
        if fact.open then return fact.actor end
    end
    return nil
end

function lessons.begin(ctx, _facts)
    next_step(ctx, ctx:selected(), 1, "Press Right Arrow to walk east to the door.",
        "You are @. Press the Right Arrow to walk east. The game waits for your action.")
end

function lessons.first_door(ctx, facts)
    next_step(ctx, facts[1].actor, 2, "Open the east door: press o, then Right Arrow.",
        "A closed door blocks movement and sight. Use {control:open_door}, then choose east.")
end

function lessons.opened_door(ctx, facts)
    local actor = when_open(facts)
    if actor then
        next_step(ctx, actor, 3, "Stand on the ration, then press comma (,) to pick it up.",
            "Walk onto the ration, then use {control:pick_up}. Use {control:inventory} to check your pack.")
    end
end

function lessons.packed(ctx, facts)
    if ctx:var("packed") then return end
    ctx:set_var("packed", true)
    ctx:set_door(ctx:anchor("1/pack_gate"), true)
    next_step(ctx, facts[1].actor, 4, "If hungry, press e and choose the ration. Then go east.",
        "Check the status line. If it says hungry, press e and choose your ration. Eating takes time; this room is safe.")
end

local function require_fact(ctx, facts, flag, anchor, hint)
    if ctx:var(flag) then return end
    local actor = when_open(facts)
    if actor then
        ctx:set_door(ctx:anchor(anchor), false)
        tell(ctx, actor, hint)
    end
end

function lessons.pack_gate(ctx, facts)
    require_fact(ctx, facts, "packed", "1/pack_gate",
        "The practice gate shuts. Pick up the ration before leaving this room.")
end

function lessons.search(ctx, facts)
    if ctx:var("step") >= 5 then return end
    local actor = facts[1].actor
    next_step(ctx, actor, 5, "At the dark east wall: s to Search, then o to open.",
        "You cannot see a way through the dark wall. Stand beside it and use {control:search} to feel for a door. Searching takes time.")
    ctx:start_timer("lessons.search_hint", 600, { owner = actor })
end

function lessons.search_hint(ctx, _facts)
    if ctx:var("step") ~= 5 then return end
    local actor = ctx:selected()
    local at, wall = ctx:location(actor), ctx:anchor("1/search")
    if at and at.region == wall.region and at.x == wall.x and at.y == wall.y and at.z == wall.z then
        tell(ctx, actor, "If the wall still looks solid, search again. If a door appeared, open it. Missed a prompt? Ctrl-P shows earlier messages.")
    end
end

function lessons.revealed(ctx, facts)
    local actor = when_open(facts)
    if actor then
        next_step(ctx, actor, 6, "Go east and find the down stairs.",
            "A secret door is still a door. After finding it, you open it the usual way.")
    end
end

function lessons.upper_stair(ctx, facts)
    next_step(ctx, facts[1].actor, 7, "Stand on > and press > to go down.",
        "Stand on > and press > to go down. Remember this route; you will come back the same way.")
end

function lessons.lower_stair(ctx, facts)
    local actor = facts[1].actor
    if ctx:var("step") == 9 and ctx:var("retreat_hint") then
        ctx:set_goal("Get past the cellar guard.", { to = actor })
        return
    end
    next_step(ctx, actor, 8, "Explore the Trial Cellar.",
        "The < here leads back up. Go east for the guard, or north for optional bow practice.")
end

function lessons.retreat_landing(ctx, facts)
    if ctx:var("step") ~= 9 then return end
    local actor = facts[1].actor
    local health, maximum = ctx:health(actor)
    if not health or health == maximum then return end
    ctx:set_goal("Wait here to recover, then return to the guard.", { to = actor })
    if not ctx:var("retreat_hint") then
        ctx:set_var("retreat_hint", true)
        tell(ctx, actor, "The guard stays downstairs. Use {control:wait}, then check Health again. Waiting uses food too.")
    end
end

function lessons.range_entry(ctx, facts)
    tell(ctx, facts[1].actor, "Use w to wield your shortbow. Take one step north and one east to the firing line.")
end

function lessons.firing_line(ctx, facts)
    local actor = facts[1].actor
    tell(ctx, actor, "Press f, then Tab to aim at a square. Try Esc first: aiming and cancelling cost no arrow.")
    tell(ctx, actor, "Aim three squares south at the practice mark, then press Enter once. If the bow sticks when you try to switch back, pick up and read the Remove Curse scroll here.")
end

function lessons.fight(ctx, facts)
    next_step(ctx, facts[1].actor, 9, "Open the guard's door: o, then Right Arrow.",
        "The guard is beyond this door. Open it the same way as the first one.")
end

function lessons.guard_opened(ctx, facts)
    local actor = when_open(facts)
    if not actor or ctx:var("intro_fight_open") or ctx:var("step") > 9 then return end
    ctx:set_var("intro_fight_open", true)
    ctx:set_var("step", 9)
    ctx:set_goal("Get past the cellar guard.", { to = actor })
    tell(ctx, actor, "To hit an enemy next to you, step toward it. If you need a break, back west to the up stairs.")
end

function lessons.foe_fell(ctx, _facts)
    ctx:set_var("won_fight", true)
    ctx:set_door(ctx:anchor("2/fight_gate"), true)
    next_step(ctx, ctx:selected(), 10, "Look for supplies beyond the guard.",
        "The guard is down. Before exploring farther, check your Health and what you spent.")
end

function lessons.fight_gate(ctx, facts)
    require_fact(ctx, facts, "won_fight", "2/fight_gate",
        "The practice gate shuts while the guard is still alive.")
end

function lessons.bench(ctx, facts)
    next_step(ctx, facts[1].actor, 11, "Continue east toward the vault stairs.",
        "Optional practice: pick up the potion and scroll. The potion's color tells you how it looks, not what it does. For safe equipment practice, step north to the rack.")
end

function lessons.identify(ctx, facts)
    if ctx:var("step") < 12 then
        local actor = facts[1].actor
        tell(ctx, actor, "Once both are in your pack, use {control:read} on the Identify scroll, then choose the potion.")
        tell(ctx, actor, "Use {control:inventory} to compare: the name changes, but the bottle keeps its color. Esc in the Identify choice leaves the potion unknown and does not return the scroll.")
    end
end

function lessons.gear_rack(ctx, facts)
    local actor = facts[1].actor
    tell(ctx, actor, "Try taking off your ring mail with uppercase T. Check i to see what is worn, then use uppercase W to put the mail back on.")
    tell(ctx, actor, "Use #remove and choose your weapon to empty your hands. Use w to wield it again. Try the ring one square north when ready.")
end

function lessons.ring_tray(ctx, facts)
    local actor = facts[1].actor
    tell(ctx, actor, "Pick up the labeled training ring. Uppercase P puts it on; uppercase R removes it. Check i after each.")
    tell(ctx, actor, "This ring protects Strength, but wearing it uses extra food. In Rogue, not every ring is worth keeping on.")
end

function lessons.offer_lamp_drill(ctx, facts)
    tell(ctx, facts[1].actor, "Optional: these stairs lead to a dark practice room. Or stay on this level and go east to the vault stairs.")
end

function lessons.lamp_drill(ctx, facts)
    tell(ctx, facts[1].actor, "The room ahead is dark. Pick up the training torch at your feet. In Rogue, look for Room Light devices instead.")
end

function lessons.torch(ctx, facts)
    tell(ctx, facts[1].actor, "Use #equip to hold the torch, then a to light it. Look east. Turn it off with a before trying the device just south of the landing.")
end

function lessons.room_device(ctx, facts)
    local actor = facts[1].actor
    tell(ctx, actor, "Press z to zap a wand or staff, then aim east if asked. Compare the room with the torch off.")
    tell(ctx, actor, "Room Light stays put. Zapping again here still spends a charge, and knowing the device's name doesn't tell you how many remain.")
end

function lessons.device_charges(ctx, facts)
    local actor = facts[1].actor
    tell(ctx, actor, "Pick up the spare device too. Read the Identify scroll and choose either device. Check both in inventory.")
    tell(ctx, actor, "The number belongs to the item you chose. A missing number means unknown, not empty.")
end

function lessons.remedies(ctx, facts)
    local actor = facts[1].actor
    tell(ctx, actor, "Optional: try blindness in safety. Pick up both labeled potions before drinking either.")
    tell(ctx, actor, "Use q to drink Blindness. Watch what changes, then drink See Invisible to restore sight. A brighter room does not cure blindness.")
end

function lessons.offer_trap_drill(ctx, facts)
    tell(ctx, facts[1].actor, "Optional: these stairs lead to a passage with two ways across. The vault stairs are farther east on this level.")
end

function lessons.trap_drill(ctx, facts)
    local actor = facts[1].actor
    tell(ctx, actor, "The straight passage looks easy. Search the floor nearby before you cross.")
    tell(ctx, actor, "If a ^ appears, use ;, move the cursor to it, and press Enter to examine. You can go around a trap; finding it does not make it safe.")
end

function lessons.expedition(ctx, facts)
    next_step(ctx, facts[1].actor, 12, "Descend, find the Amulet, and return to the surface.",
        "The vault is below these stairs. Find the Amulet and carry it out. The route is yours to choose.")
end

function lessons.taken(ctx, facts)
    local actor = facts[1].actor
    ctx:set_goal("Carry the Amulet back up to the surface landing.", { to = actor })
    tell(ctx, actor, "Walk back or use _ then < to aim Travel at known up stairs on this floor. Enter follows an open route; it does not climb.")
    tell(ctx, actor, "Once you are standing on <, press < to climb.")
end

function lessons.dropped(ctx, facts)
    local actor = facts[1].actor
    ctx:set_goal("Recover the dropped Amulet before leaving.", { to = actor })
    tell(ctx, actor, "You left the Amulet behind. Pick it back up before returning to the surface.")
end

function lessons.exit_stair(ctx, facts)
    local actor = facts[1].actor
    if carries_amulet(ctx, actor) then
        next_step(ctx, actor, 13, "Carry the Amulet onto the final < and press < to climb.",
            "This is the exit. Stand on < and press < once more to reach the surface.")
    end
end

function lessons.exit(ctx, facts)
    local actor = facts[1].actor
    if not carries_amulet(ctx, actor) then
        tell(ctx, actor, "You reached daylight without the Amulet. Stand on > and go back down to continue.")
        return
    end
    ctx:clear_goal({ to = actor })
    tell(ctx, actor, "You escaped with the Amulet. In Rogue, carry it to the top and take the last up stairs, just as you did here.")
    ctx:win(actor)
end

function lessons.died(ctx, facts)
    local actor = facts[1].actor
    tell(ctx, actor, "This attempt ended. On your next run, try retreating to the stairs before Health runs out.")
    ctx:lose(actor)
end

return lessons
