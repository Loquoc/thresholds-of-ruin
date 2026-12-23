-- The Sunken Wilds: narration, the outcome, and the moments where one
-- faction's trouble spreads to another. Creature ids come only from the facts
-- a hook reports and from the authored set pieces, never from a region scan.
local wilds = {}

local START = "1/start"
local HEARTSTONE = "item:100"
local VAMPIRE = "actor:60"
local DRAGON = "actor:70"
local GRIFFINS = { "actor:71", "actor:72" }
local WAKE_DC = 12
-- Raiders that hear trouble join this one warband, whichever band they came in.
local RALLY = 7
local FEY_SLOTS = { "fey_1", "fey_2", "fey_3" }
local NOTICE_TICKS = 1500

local ARRIVALS = {
    ["region:2"] = "Pale roots hang from the vault over a meadow of moss. Emu and quagga graze in loose herds; centaurs keep watch over them, and raiders down from the scree stalk them.",
    ["region:3"] = "Shale lies heaped into walls and pens. The warband's fires smoke here, and gold glints where the orcs have dropped their takings.",
    ["region:4"] = "Crystal lines every pocket of the rock. Small voices laugh and fall silent. The fey of the glade hoard what they find, and take what they can.",
    ["region:5"] = "Black water stands between shingle banks. Things coil in the shallows, and the plants along the bank turn toward your warmth.",
    ["region:6"] = "Ice curtains hang from the roof, and the cold bites. Something large has worn a path between the frozen pillars.",
    ["region:7"] = "Ashlar older than the camp stands in broken courses. Scavengers pick over the ruins, and the stone wardens and their wisps keep driving them out.",
    ["region:8"] = "Roots split the barrow's granite. The dead here do not lie still, and they shamble together along old paths.",
    ["region:9"] = "Water stands ankle-deep on the chapel floor. It is colder here than the barrow, and the air moves when nothing moves it.",
    ["region:10"] = "Heat rolls off the cooled basalt. Gold lies heaped at the far end of the roost, and among it a stone glows like a coal: the heartstone.",
}

local function carries(ctx, actor, item)
    for _, carried in ipairs(ctx:carried(actor)) do
        if carried == item then
            return true
        end
    end
    return false
end

local function same_cell(a, b)
    return a ~= nil and b ~= nil and a.region == b.region and a.x == b.x and a.y == b.y and a.z == b.z
end

local function in_region(ctx, actor, region)
    local here = ctx:location(actor)
    return here ~= nil and here.region == region
end

-- Tell every character in `region`; true when someone was there to hear.
local function tell_region(ctx, region, text)
    local heard = false
    for _, character in ipairs(ctx:characters()) do
        if in_region(ctx, character, region) then
            ctx:message(text, { style = "narration", to = character })
            heard = true
        end
    end
    return heard
end

-- Narrate at most once per NOTICE_TICKS for each kind of commotion, counting
-- only the times a character heard it.
local function notice(ctx, variable, region, text)
    if ctx:tick() >= ctx:var(variable) + NOTICE_TICKS and tell_region(ctx, region, text) then
        ctx:set_var(variable, ctx:tick())
    end
end

local function try_win(ctx, actor)
    if ctx:alive(actor) and same_cell(ctx:location(actor), ctx:anchor(START))
        and carries(ctx, actor, HEARTSTONE) then
        ctx:win(actor)
        return true
    end
    return false
end

function wilds.start(ctx, facts)
    ctx:set_goal("Take the heartstone from the Ember Roost and carry it back to the camp.",
        { cell = ctx:anchor(START) })
end

function wilds.arrived(ctx, facts)
    for _, fact in ipairs(facts) do
        local text = ARRIVALS[fact.region]
        if text ~= nil then
            ctx:message(text, { style = "narration", to = fact.actor })
        end
    end
end

-- Arriving back at camp with the heartstone wins.
function wilds.check(ctx, facts)
    for _, fact in ipairs(facts) do
        if try_win(ctx, fact.actor) then
            return
        end
    end
end

function wilds.died(ctx, facts)
    ctx:lose(facts[1].actor)
end

-- Taking the heartstone may wake the roost. A quiet thief (a Stealth check)
-- leaves the old dragon dozing; otherwise it turns on the thief it sees. The
-- griffins come to look either way.
function wilds.heartstone_taken(ctx, facts)
    local thief = facts[1].actor
    local at = facts[1].at
    if ctx:alive(DRAGON) and in_region(ctx, DRAGON, at.region) then
        if ctx:check(thief, "stealth", WAKE_DC) then
            ctx:message("The heap of gold shifts. The dragon sighs in its sleep.", { style = "narration", to = thief })
        else
            ctx:message("The heap of gold shifts. The dragon's eyes open.", { style = "narration", to = thief })
            ctx:engage(DRAGON, thief)
        end
    end
    for _, griffin in ipairs(GRIFFINS) do
        if ctx:alive(griffin) and in_region(ctx, griffin, at.region) then
            ctx:alert(griffin, at)
        end
    end
    try_win(ctx, thief)
end

-- Any raider that joins a fight, or hears one in its camp, joins the rallied
-- warband, so bands that came separately regroup around one leader once the
-- fighting stops.
function wilds.rally(ctx, facts)
    local rallied = false
    for _, fact in ipairs(facts) do
        if ctx:faction(fact.actor) == "warband" and ctx:pack(fact.actor) ~= RALLY then
            ctx:set_pack(fact.actor, RALLY)
            rallied = true
        end
    end
    local here = ctx:location(facts[1].actor)
    if rallied and here ~= nil then
        notice(ctx, "rally_heard", here.region, "A war-horn brays. The raiders are gathering into one band.")
    end
end

-- A hunted grazer bolts from its hunter.
function wilds.hunted(ctx, facts)
    local noticed = false
    for _, fact in ipairs(facts) do
        if ctx:faction(fact.target) == "herd" and ctx:alive(fact.target) then
            local hunter = ctx:location(fact.actor)
            if hunter ~= nil then
                ctx:frighten(fact.target, 300, { from = hunter })
                noticed = true
            end
        end
    end
    if noticed then
        notice(ctx, "hunt_heard", "region:2", "Hooves drum across the meadow. Something is hunting the herd.")
    end
end

-- The glade's fey that hear the delvers remember them.
function wilds.fey_listen(ctx, facts)
    local known = {}
    for _, slot in ipairs(FEY_SLOTS) do
        local actor = ctx:var(slot)
        if actor ~= "" then
            known[actor] = true
        end
    end
    local free = {}
    for _, slot in ipairs(FEY_SLOTS) do
        local actor = ctx:var(slot)
        if actor == "" or not ctx:alive(actor) then
            table.insert(free, slot)
        end
    end
    for _, fact in ipairs(facts) do
        if #free == 0 then
            return
        end
        if ctx:faction(fact.actor) == "fey" and not known[fact.actor] then
            ctx:set_var(table.remove(free, 1), fact.actor)
            known[fact.actor] = true
        end
    end
end

-- Gold taken in the glade: every remembered fey comes to look.
function wilds.fey_gold(ctx, facts)
    for _, fact in ipairs(facts) do
        if fact.identity == "item.coin.gold" then
            local cried = false
            for _, slot in ipairs(FEY_SLOTS) do
                local fey = ctx:var(slot)
                if fey ~= "" and ctx:alive(fey) and in_region(ctx, fey, fact.at.region) then
                    ctx:alert(fey, fact.at)
                    cried = true
                end
            end
            if cried then
                ctx:message("A shrill voice cries: \"Thief!\"", { style = "narration", to = fact.actor })
            end
        end
    end
end

-- A death in the chapel draws the vampire from its altar.
function wilds.chapel_death(ctx, facts)
    for _, fact in ipairs(facts) do
        if fact.actor ~= VAMPIRE and fact.at ~= nil and ctx:alive(VAMPIRE)
            and in_region(ctx, VAMPIRE, fact.at.region) then
            ctx:alert(VAMPIRE, fact.at)
            tell_region(ctx, fact.at.region, "At the altar, something lifts its head and turns toward the smell of blood.")
            return
        end
    end
end

-- A ghost's touch: the victim may glimpse it until the ghost acts again.
function wilds.ghost_touch(ctx, facts)
    for _, fact in ipairs(facts) do
        if ctx:is_character(fact.target) then
            if ctx:check(fact.target, "perception", 15) then
                ctx:open_channel(fact.target, fact.actor)
                ctx:message("For a heartbeat you see it: a pale shape in the air beside you.",
                    { style = "narration", to = fact.target })
            else
                ctx:message("Something unseen and cold passes through you.",
                    { style = "narration", to = fact.target })
            end
        end
    end
end

-- One Lore check per arrival on a plane the traveller does not know.
function wilds.plane_arrival(ctx, facts)
    for _, fact in ipairs(facts) do
        if fact.plane ~= "material" and not ctx:knows_plane(fact.actor, fact.plane)
            and ctx:check(fact.actor, "lore", 14) then
            ctx:reveal_plane(fact.actor, fact.plane)
        end
    end
end

return wilds
