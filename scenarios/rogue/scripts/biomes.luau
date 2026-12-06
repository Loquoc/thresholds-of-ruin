-- Rational multi-biome dressing for Rogue procedural dungeon depths (1..1,000,000).
-- Strictly visual/sensory presentation: leaves all traversable cells, doors,
-- traps, lighting rolls, and monster/item rules untouched.

local function weighted_pick(roll: number, table_entries: { { biome: string, weight: number } }): string
	local total = 0
	for _, entry in ipairs(table_entries) do
		total += entry.weight
	end
	local target = ((roll - 1) % total) + 1
	local acc = 0
	for _, entry in ipairs(table_entries) do
		acc += entry.weight
		if target <= acc then
			return entry.biome
		end
	end
	return table_entries[1].biome
end

-- Depth-appropriate primary biome pools inspired by Rogue's geological & monster curve.
local function primary_pool(depth: number): { { biome: string, weight: number } }
	if depth <= 2 then
		return {
			{ biome = "cave.limestone", weight = 35 },
			{ biome = "dungeon.stone", weight = 25 },
			{ biome = "catacomb.stone", weight = 20 },
			{ biome = "mine.timber", weight = 20 },
		}
	elseif depth <= 5 then
		return {
			{ biome = "dungeon.stone", weight = 25 },
			{ biome = "cave.limestone", weight = 25 },
			{ biome = "cave.sandstone", weight = 18 },
			{ biome = "mine.timber", weight = 18 },
			{ biome = "catacomb.stone", weight = 14 },
		}
	elseif depth <= 10 then
		return {
			{ biome = "catacomb.stone", weight = 24 },
			{ biome = "mine.timber", weight = 20 },
			{ biome = "warren.rough", weight = 22 },
			{ biome = "cave.limestone", weight = 18 },
			{ biome = "crypt.granite", weight = 16 },
		}
	elseif depth <= 14 then
		return {
			{ biome = "crypt.granite", weight = 28 },
			{ biome = "warren.rough", weight = 20 },
			{ biome = "dungeon.ancient_blocks", weight = 26 },
			{ biome = "cave.glacier", weight = 14 },
			{ biome = "catacomb.stone", weight = 12 },
		}
	elseif depth <= 21 then
		return {
			{ biome = "dungeon.ancient_blocks", weight = 36 },
			{ biome = "crypt.granite", weight = 28 },
			{ biome = "tube.volcanic", weight = 24 },
			{ biome = "warren.rough", weight = 12 },
		}
	elseif depth <= 25 then
		return {
			{ biome = "tube.volcanic", weight = 44 },
			{ biome = "dungeon.ancient_blocks", weight = 32 },
			{ biome = "crypt.granite", weight = 24 },
		}
	elseif depth <= 29 then
		return {
			{ biome = "dungeon.threshold_ruin", weight = 46 },
			{ biome = "tube.volcanic", weight = 34 },
			{ biome = "dungeon.ancient_blocks", weight = 20 },
		}
	else
		-- Depth 30+: Thresholds of Ruin dominate, with Forge Ironworks as a rare deep easter egg.
		return {
			{ biome = "dungeon.threshold_ruin", weight = 48 },
			{ biome = "tube.volcanic", weight = 30 },
			{ biome = "crypt.granite", weight = 12 },
			{ biome = "forge.ironworks", weight = 10 },
		}
	end
end

local function in_pool(pool: { { biome: string, weight: number } }, name: string): boolean
	for _, entry in ipairs(pool) do
		if entry.biome == name then
			return true
		end
	end
	return false
end

-- Deterministic floor primary biome with cross-depth geological continuity.
local function floor_primary(ctx: any, depth: number): string
	local pool = primary_pool(depth)
	if depth > 1 and ctx:floor_roll(depth, 7, 1, 100) <= 40 then
		local prev_pool = primary_pool(depth - 1)
		local prev = weighted_pick(ctx:floor_roll(depth - 1, 1, 1, 1000), prev_pool)
		if in_pool(pool, prev) then
			return prev
		end
	end
	return weighted_pick(ctx:floor_roll(depth, 1, 1, 1000), pool)
end

-- Geologically compatible secondary wing biome for multi-biome levels.
local function compatible_secondary(ctx: any, depth: number, primary: string): string?
	if ctx:floor_roll(depth, 2, 1, 100) > 80 then
		return nil
	end
	local candidates: { string } = {}
	if primary == "dungeon.stone" then
		candidates = if depth >= 4
			then { "mine.timber", "cave.limestone", "catacomb.stone" }
			else { "cave.limestone", "catacomb.stone" }
	elseif primary == "cave.limestone" then
		candidates = if depth >= 3
			then { "cave.sandstone", "mine.timber", "cave.glacier" }
			else { "dungeon.stone", "cave.glacier" }
	elseif primary == "cave.sandstone" then
		candidates = { "cave.limestone", "warren.rough", "mine.timber" }
	elseif primary == "mine.timber" then
		candidates = { "cave.limestone", "warren.rough", "dungeon.stone" }
	elseif primary == "catacomb.stone" then
		candidates = { "crypt.granite", "dungeon.stone", "warren.rough" }
	elseif primary == "warren.rough" then
		candidates = { "mine.timber", "cave.limestone", "crypt.granite" }
	elseif primary == "crypt.granite" then
		candidates = { "dungeon.ancient_blocks", "catacomb.stone", "cave.glacier" }
	elseif primary == "cave.glacier" then
		candidates = { "cave.limestone", "crypt.granite" }
	elseif primary == "dungeon.ancient_blocks" then
		candidates = if depth >= 26
			then { "dungeon.threshold_ruin", "tube.volcanic", "crypt.granite" }
			else { "crypt.granite", "tube.volcanic" }
	elseif primary == "tube.volcanic" then
		candidates = if depth >= 30
			then { "dungeon.threshold_ruin", "forge.ironworks" }
			elseif depth >= 26 then { "dungeon.threshold_ruin", "dungeon.ancient_blocks" }
			else { "dungeon.ancient_blocks", "crypt.granite" }
	elseif primary == "dungeon.threshold_ruin" then
		candidates = if depth >= 30
			then { "tube.volcanic", "forge.ironworks", "dungeon.ancient_blocks" }
			else { "tube.volcanic", "dungeon.ancient_blocks" }
	elseif primary == "forge.ironworks" then
		candidates = { "tube.volcanic", "dungeon.threshold_ruin" }
	end
	if #candidates == 0 then
		return nil
	end
	local idx = ctx:floor_roll(depth, 3, 1, #candidates)
	return candidates[idx]
end

local function has_creature(creatures: { string }, needle: string): boolean
	for _, c in ipairs(creatures) do
		if string.find(c, needle, 1, true) ~= nil then
			return true
		end
	end
	return false
end

local function dress_region(ctx: any)
	local depth = ctx.depth
	if depth == nil or depth <= 0 then
		return { default_biome = "dungeon.stone" }
	end

	local room = ctx.rooms[1]
	local slot = if room ~= nil then room.id else 0
	local primary = floor_primary(ctx, depth)
	local secondary = compatible_secondary(ctx, depth, primary)

	-- Pick a contiguous 3-room wing (row or column of the 3x3 grid) for the secondary biome.
	local chosen = primary
	if secondary ~= nil then
		local wing_axis = ctx:floor_roll(depth, 4, 0, 1)
		local wing_line = ctx:floor_roll(depth, 5, 0, 2)
		local row = math.floor(slot / 3)
		local col = slot % 3
		local in_wing = if wing_axis == 0 then (row == wing_line) else (col == wing_line)
		if in_wing then
			chosen = secondary
		end
	end

	-- Maze rooms read as rough carved warrens or deep volcanic/ruin labyrinths.
	if room ~= nil and room.kind == "maze" then
		if depth >= 26 then
			chosen = "dungeon.threshold_ruin"
		elseif depth >= 18 then
			chosen = "tube.volcanic"
		elseif depth >= 5 then
			chosen = "warren.rough"
		else
			chosen = "mine.timber"
		end
	end

	local style: { [string]: any } = {}
	-- Subtle environmental storytelling cues (probabilistic, never guaranteed 1:1 spoilers).
	if room ~= nil then
		local creatures = room.creatures or {}
		if (has_creature(creatures, "ice_monster") or has_creature(creatures, "yeti"))
			and ctx:random(1, 100) <= 55
		then
			if depth >= 11 and not room.lit then
				chosen = "cave.glacier"
			else
				style.finish = "finish.frosted"
				style.effect = "effect.chill"
			end
		elseif (has_creature(creatures, "wraith") or has_creature(creatures, "phantom") or has_creature(creatures, "vampire"))
			and ctx:random(1, 100) <= 50
		then
			style.effect = "effect.haze"
		elseif (has_creature(creatures, "aquator") or has_creature(creatures, "venus_flytrap"))
			and ctx:random(1, 100) <= 55
		then
			style.finish = "finish.damp"
		elseif has_creature(creatures, "dragon") and ctx:random(1, 100) <= 55 then
			style.effect = "effect.embers"
		elseif not room.lit and depth >= 14 and ctx:random(1, 100) <= 25 then
			style.effect = "effect.haze"
		end
	end

	return {
		default_biome = chosen,
		default_style = style,
	}
end

return {
	dress_region = dress_region,
}
