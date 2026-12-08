-- Rational multi-biome dressing & environmental storytelling gradients for
-- Rogue procedural dungeon depths (1..1,000,000).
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
			then { "warren.rough", "mine.timber", "cave.limestone", "catacomb.stone" }
			else { "warren.rough", "cave.limestone", "catacomb.stone" }
	elseif primary == "cave.limestone" then
		candidates = if depth >= 3
			then { "cave.sandstone", "mine.timber", "cave.glacier", "tube.volcanic" }
			else { "dungeon.stone", "cave.glacier" }
	elseif primary == "cave.sandstone" then
		candidates = { "dungeon.ancient_blocks", "cave.limestone", "warren.rough" }
	elseif primary == "mine.timber" then
		candidates = { "warren.rough", "cave.limestone", "dungeon.stone" }
	elseif primary == "catacomb.stone" then
		candidates = { "warren.rough", "crypt.granite", "dungeon.stone" }
	elseif primary == "warren.rough" then
		candidates = { "mine.timber", "dungeon.stone", "cave.limestone", "crypt.granite" }
	elseif primary == "crypt.granite" then
		candidates = { "dungeon.ancient_blocks", "catacomb.stone", "cave.glacier" }
	elseif primary == "cave.glacier" then
		candidates = { "tube.volcanic", "cave.limestone", "crypt.granite" }
	elseif primary == "dungeon.ancient_blocks" then
		candidates = if depth >= 26
			then { "dungeon.threshold_ruin", "tube.volcanic", "cave.sandstone" }
			else { "cave.sandstone", "tube.volcanic", "crypt.granite" }
	elseif primary == "tube.volcanic" then
		candidates = if depth >= 30
			then { "dungeon.threshold_ruin", "forge.ironworks", "cave.glacier" }
			elseif depth >= 26 then { "dungeon.threshold_ruin", "dungeon.ancient_blocks" }
			else { "dungeon.ancient_blocks", "cave.limestone", "cave.glacier" }
	elseif primary == "dungeon.threshold_ruin" then
		candidates = if depth >= 30
			then { "tube.volcanic", "forge.ironworks", "dungeon.ancient_blocks" }
			else { "tube.volcanic", "dungeon.ancient_blocks" }
	elseif primary == "forge.ironworks" then
		candidates = { "cave.glacier", "tube.volcanic", "dungeon.threshold_ruin" }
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

-- Build 3 ordered spatial gradient strips across a region along `axis` (1 = X, 2 = Y).
-- When `toward_max` is true, weight rises from min -> max; otherwise max -> min.
local function add_gradient_strips(
	areas: { any },
	id_prefix: string,
	size: { number },
	axis: number,
	toward_max: boolean,
	base_biome: string,
	mix_biome: string,
	mix_style: string,
	weights: { number },
	extra_finish: string?,
	extra_effect: string?
)
	local sx = size[1]
	local sy = size[2]
	local sz = size[3]
	if sx == nil or sy == nil or sz == nil or sx <= 0 or sy <= 0 or sz <= 0 then
		return
	end
	local span = if axis == 1 then sx else sy
	if span < 3 then
		return
	end
	local count = #weights
	for i = 1, count do
		local w = weights[i]
		if w >= 1 and w <= 99 then
			local band_idx = if toward_max then i else (count - i + 1)
			local lo = math.floor((band_idx - 1) * span / count)
			local hi = math.floor(band_idx * span / count) - 1
			if band_idx == count then
				hi = span - 1
			end
			if lo <= hi and lo >= 0 and hi < span then
				local min_v = if axis == 1 then { lo, 0, 0 } else { 0, lo, 0 }
				local max_v = if axis == 1 then { hi, sy - 1, sz - 1 } else { sx - 1, hi, sz - 1 }
				local entry: { [string]: any } = {
					id = id_prefix .. "_" .. tostring(i),
					min = min_v,
					max = max_v,
					biome = base_biome,
					mix = {
						biome = mix_biome,
						weight = w,
						style = mix_style,
					},
				}
				if extra_finish ~= nil then
					entry.finish = extra_finish
				end
				if extra_effect ~= nil then
					entry.effect = extra_effect
				end
				table.insert(areas, entry)
			end
		end
	end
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

	local wing_axis = ctx:floor_roll(depth, 4, 0, 1)
	local wing_line = ctx:floor_roll(depth, 5, 0, 2)
	local row = math.floor(slot / 3)
	local col = slot % 3
	local coord = if wing_axis == 0 then row else col
	local in_wing = secondary ~= nil and coord == wing_line
	local adjacent_to_wing = secondary ~= nil and math.abs(coord - wing_line) == 1

	local chosen = if in_wing and secondary ~= nil then secondary else primary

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
	local areas: { any } = {}
	local size = ctx.size

	-- 1. Geological wing-boundary gradients: rooms bordering a secondary wing
	-- gradually transition across the chamber toward the neighboring biome.
	if adjacent_to_wing and secondary ~= nil and secondary ~= chosen then
		-- wing_axis == 0 means row-wise wing (Y gradient); wing_axis == 1 means col-wise (X gradient).
		local grad_axis = if wing_axis == 0 then 2 else 1
		local toward_max = coord < wing_line
		add_gradient_strips(
			areas,
			"wing_grad",
			size,
			grad_axis,
			toward_max,
			chosen,
			secondary,
			"auto",
			{ 16, 38, 62 },
			nil,
			nil
		)
	elseif in_wing and secondary ~= nil and primary ~= chosen then
		-- Inside the wing, keep a subtle 22% geological echo of the main floor along the entry edge.
		local grad_axis = if wing_axis == 0 then 2 else 1
		local toward_main = wing_line < 1
		add_gradient_strips(
			areas,
			"wing_echo",
			size,
			grad_axis,
			toward_main,
			chosen,
			primary,
			"auto",
			{ 0, 14, 28 },
			nil,
			nil
		)
	end

	-- 2. Depth-driven architectural decay & storytelling (when not already overridden by a wing gradient):
	-- Upper/mid keeps slowly crumble into packed earth; deep ancient vaults drift with sand;
	-- deep ironworks frost over or fracture volcanically.
	if #areas == 0 and room ~= nil then
		local decay_roll = ctx:random(1, 100)
		if (chosen == "dungeon.stone" or chosen == "catacomb.stone") and depth >= 2 and depth <= 14 and decay_roll <= 48 then
			local base_w = if not room.lit then 58 else 32
			add_gradient_strips(
				areas,
				"earth_decay",
				size,
				1,
				(slot % 2) == 0,
				chosen,
				"warren.rough",
				"ruined",
				{ math.max(15, base_w - 18), base_w, math.min(76, base_w + 16) },
				nil,
				nil
			)
		elseif chosen == "mine.timber" and depth >= 3 and decay_roll <= 50 then
			add_gradient_strips(
				areas,
				"timber_rot",
				size,
				2,
				(slot % 2) == 1,
				chosen,
				"warren.rough",
				"ruined",
				{ 22, 46, 68 },
				nil,
				nil
			)
		elseif chosen == "dungeon.ancient_blocks" and depth >= 14 and decay_roll <= 45 then
			local over = if depth >= 22 then "tube.volcanic" else "cave.sandstone"
			local mstyle = if depth >= 22 then "veined" else "ruined"
			add_gradient_strips(
				areas,
				"ancient_drift",
				size,
				1,
				(slot % 2) == 0,
				chosen,
				over,
				mstyle,
				{ 20, 44, 66 },
				nil,
				nil
			)
		elseif chosen == "forge.ironworks" and decay_roll <= 60 then
			local frozen = ctx:random(1, 100) <= 55
			add_gradient_strips(
				areas,
				"forge_story",
				size,
				2,
				true,
				chosen,
				if frozen then "cave.glacier" else "tube.volcanic",
				if frozen then "encrusted" else "veined",
				{ 20, 42, 65 },
				if frozen then "finish.frosted" else nil,
				if frozen then "effect.chill" else "effect.embers"
			)
		end
	end

	-- 3. Stairs-down geological foreshadowing: the far side of a descending stair room
	-- subtly bleeds in the next depth's primary biome, hinting at the stratum below.
	if room ~= nil and room.has_stairs_down and depth < 1000000 then
		local next_primary = floor_primary(ctx, depth + 1)
		if next_primary ~= chosen then
			add_gradient_strips(
				areas,
				"depth_foreshadow",
				size,
				2,
				true,
				chosen,
				next_primary,
				"auto",
				{ 0, 22, 42 },
				nil,
				nil
			)
		end
	end

	-- 4. Subtle creature micro-ecology gradients (probabilistic, never guaranteed 1:1 spoilers).
	if room ~= nil then
		local creatures = room.creatures or {}
		if (has_creature(creatures, "ice_monster") or has_creature(creatures, "yeti"))
			and ctx:random(1, 100) <= 60
		then
			if chosen ~= "cave.glacier" then
				add_gradient_strips(
					areas,
					"frost_creep",
					size,
					1,
					(slot % 2) == 0,
					chosen,
					"cave.glacier",
					"encrusted",
					{ 18, 44, 70 },
					"finish.frosted",
					"effect.chill"
				)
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
			if chosen ~= "warren.rough" and #areas == 0 then
				style.mix = {
					biome = "warren.rough",
					weight = 34,
					style = "ruined",
				}
			end
		elseif has_creature(creatures, "dragon") and ctx:random(1, 100) <= 60 then
			style.effect = "effect.embers"
			if chosen ~= "tube.volcanic" then
				add_gradient_strips(
					areas,
					"dragon_scorch",
					size,
					1,
					true,
					chosen,
					"tube.volcanic",
					"veined",
					{ 20, 45, 65 },
					nil,
					"effect.embers"
				)
			end
		elseif not room.lit and depth >= 14 and ctx:random(1, 100) <= 25 then
			style.effect = "effect.haze"
		end
	end

	return {
		default_biome = chosen,
		default_style = style,
		areas = areas,
	}
end

return {
	dress_region = dress_region,
}
