-- Rational 5-family multi-biome dressing & 6-act environmental storytelling
-- gradients for Rogue procedural dungeon depths (1..1,000,000).
-- Uses canonical lineages (`civic.*`, `cavern.*`, `workings.*`, `burial.*`, `ruin.*`).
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

-- Six-act descending geological & architectural story across Rogue depths.
local function primary_pool(depth: number): { { biome: string, weight: number } }
	if depth <= 2 then
		-- Act I: City Undercroft (Keep stonework, city sewers, damp cellars, upper karst)
		return {
			{ biome = "civic.stone", weight = 28 },
			{ biome = "civic.sewer", weight = 24 },
			{ biome = "civic.cellar", weight = 18 },
			{ biome = "cavern.limestone", weight = 18 },
			{ biome = "workings.mine", weight = 12 },
		}
	elseif depth <= 6 then
		-- Act II: Reclaimed Mines, Sewers & Karst Caverns
		return {
			{ biome = "civic.stone", weight = 20 },
			{ biome = "civic.sewer", weight = 16 },
			{ biome = "cavern.limestone", weight = 18 },
			{ biome = "cavern.limestone.fungal", weight = 14 },
			{ biome = "workings.mine", weight = 16 },
			{ biome = "cavern.sandstone", weight = 8 },
			{ biome = "burial.catacomb", weight = 8 },
		}
	elseif depth <= 11 then
		-- Act III: Fungal Grottos, Ossuary Catacombs & Deep Warrens
		return {
			{ biome = "burial.catacomb", weight = 24 },
			{ biome = "cavern.limestone.fungal", weight = 22 },
			{ biome = "cavern.warren", weight = 20 },
			{ biome = "workings.mine", weight = 16 },
			{ biome = "burial.crypt", weight = 18 },
		}
	elseif depth <= 16 then
		-- Act IV: Sunken Vaults, Granite Crypts & Glacial Seep
		return {
			{ biome = "ruin.sunken_vault", weight = 24 },
			{ biome = "burial.crypt", weight = 22 },
			{ biome = "ruin.ancient", weight = 24 },
			{ biome = "cavern.glacier", weight = 18 },
			{ biome = "cavern.limestone.fungal", weight = 12 },
		}
	elseif depth <= 24 then
		-- Act V: Volcanic Faults & Obsidian Sanctums
		return {
			{ biome = "cavern.basalt", weight = 30 },
			{ biome = "ruin.obsidian_sanctum", weight = 26 },
			{ biome = "ruin.ancient", weight = 24 },
			{ biome = "ruin.sunken_vault", weight = 10 },
			{ biome = "burial.crypt", weight = 10 },
		}
	elseif depth <= 29 then
		-- Act VIa: Approaching the Thresholds of Ruin
		return {
			{ biome = "ruin.threshold", weight = 42 },
			{ biome = "ruin.obsidian_sanctum", weight = 28 },
			{ biome = "cavern.basalt", weight = 20 },
			{ biome = "ruin.ancient", weight = 10 },
		}
	else
		-- Act VIb (Depth 30+): Thresholds of Ruin & Deep Frost-Locked Ironworks
		return {
			{ biome = "ruin.threshold", weight = 42 },
			{ biome = "ruin.obsidian_sanctum", weight = 24 },
			{ biome = "cavern.basalt", weight = 20 },
			{ biome = "workings.forge", weight = 14 },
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

-- Geologically & architecturally compatible secondary wing biome for multi-biome levels.
local function compatible_secondary(ctx: any, depth: number, primary: string): string?
	if ctx:floor_roll(depth, 2, 1, 100) > 85 then
		return nil
	end
	local candidates: { string } = {}
	if primary == "civic.stone" then
		candidates = { "civic.sewer", "cavern.warren", "civic.cellar", "cavern.limestone.fungal" }
	elseif primary == "civic.sewer" then
		candidates = { "civic.stone", "cavern.warren", "cavern.limestone.fungal", "civic.cellar" }
	elseif primary == "civic.cellar" then
		candidates = { "civic.stone", "civic.sewer", "cavern.warren", "workings.mine" }
	elseif primary == "cavern.limestone" then
		candidates = { "cavern.limestone.fungal", "cavern.sandstone", "cavern.glacier", "cavern.basalt" }
	elseif primary == "cavern.limestone.fungal" then
		candidates = { "cavern.limestone", "civic.sewer", "burial.catacomb", "cavern.warren" }
	elseif primary == "cavern.sandstone" then
		candidates = { "ruin.ancient", "cavern.limestone", "cavern.warren" }
	elseif primary == "workings.mine" then
		candidates = { "cavern.warren", "cavern.limestone", "civic.stone", "cavern.limestone.fungal" }
	elseif primary == "burial.catacomb" then
		candidates = { "cavern.limestone.fungal", "cavern.warren", "burial.crypt", "civic.stone" }
	elseif primary == "cavern.warren" then
		candidates = { "civic.sewer", "workings.mine", "civic.stone", "cavern.limestone.fungal" }
	elseif primary == "burial.crypt" then
		candidates = { "ruin.sunken_vault", "ruin.ancient", "cavern.glacier", "burial.catacomb" }
	elseif primary == "cavern.glacier" then
		candidates = { "ruin.obsidian_sanctum", "cavern.basalt", "cavern.limestone", "burial.crypt" }
	elseif primary == "ruin.sunken_vault" then
		candidates = { "ruin.ancient", "cavern.limestone.fungal", "civic.sewer", "burial.crypt" }
	elseif primary == "ruin.ancient" then
		candidates = if depth >= 25
			then { "ruin.threshold", "ruin.obsidian_sanctum", "cavern.basalt" }
			else { "cavern.sandstone", "ruin.sunken_vault", "cavern.basalt" }
	elseif primary == "cavern.basalt" then
		candidates = if depth >= 30
			then { "ruin.obsidian_sanctum", "ruin.threshold", "workings.forge" }
			else { "ruin.obsidian_sanctum", "cavern.glacier", "ruin.ancient", "cavern.limestone" }
	elseif primary == "ruin.obsidian_sanctum" then
		candidates = { "cavern.glacier", "cavern.basalt", "ruin.threshold", "ruin.ancient" }
	elseif primary == "ruin.threshold" then
		candidates = if depth >= 30
			then { "ruin.obsidian_sanctum", "workings.forge", "cavern.basalt" }
			else { "ruin.obsidian_sanctum", "cavern.basalt", "ruin.ancient" }
	elseif primary == "workings.forge" then
		candidates = { "cavern.glacier", "cavern.basalt", "ruin.obsidian_sanctum" }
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
		return { default_biome = "civic.stone" }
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

	-- Maze rooms read as choked sewers, fungal warrens, or deep obsidian/volcanic labyrinths.
	if room ~= nil and room.kind == "maze" then
		if depth >= 26 then
			chosen = "ruin.threshold"
		elseif depth >= 18 then
			chosen = "ruin.obsidian_sanctum"
		elseif depth >= 10 then
			chosen = "cavern.limestone.fungal"
		elseif depth >= 4 then
			chosen = "cavern.warren"
		else
			chosen = "civic.sewer"
		end
	end

	local style: { [string]: any } = {}
	local areas: { any } = {}
	local size = ctx.size

	-- 1. Geological wing-boundary gradients across the 3x3 floor.
	if adjacent_to_wing and secondary ~= nil and secondary ~= chosen then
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
			{ 16, 40, 64 },
			nil,
			nil
		)
	elseif in_wing and secondary ~= nil and primary ~= chosen then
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

	-- 2. Act-driven architectural decay, overgrowth, and environmental storytelling.
	if #areas == 0 and room ~= nil then
		local story_roll = ctx:random(1, 100)
		if chosen == "civic.sewer" and story_roll <= 55 then
			-- City sewers collapsing into mud or blooming with glowing mycelium.
			local fungal = depth >= 3 and ctx:random(1, 100) <= 45
			add_gradient_strips(
				areas,
				"sewer_story",
				size,
				1,
				(slot % 2) == 0,
				chosen,
				if fungal then "cavern.limestone.fungal" else "cavern.warren",
				if fungal then "encrusted" else "ruined",
				{ 18, 42, 66 },
				nil,
				nil
			)
		elseif (chosen == "civic.stone" or chosen == "burial.catacomb") and depth >= 2 and depth <= 14 and story_roll <= 52 then
			local base_w = if not room.lit then 58 else 34
			local fungal = depth >= 5 and ctx:random(1, 100) <= 40
			add_gradient_strips(
				areas,
				"keep_decay",
				size,
				1,
				(slot % 2) == 0,
				chosen,
				if fungal then "cavern.limestone.fungal" else "cavern.warren",
				if fungal then "encrusted" else "ruined",
				{ math.max(15, base_w - 18), base_w, math.min(76, base_w + 16) },
				nil,
				nil
			)
		elseif (chosen == "civic.cellar" or chosen == "workings.mine") and story_roll <= 52 then
			add_gradient_strips(
				areas,
				"timber_rot",
				size,
				2,
				(slot % 2) == 1,
				chosen,
				"cavern.warren",
				"ruined",
				{ 22, 46, 68 },
				nil,
				nil
			)
		elseif (chosen == "ruin.ancient" or chosen == "ruin.sunken_vault") and depth >= 12 and story_roll <= 48 then
			local over = if depth >= 20 then "cavern.basalt" else "cavern.sandstone"
			local mstyle = if depth >= 20 then "veined" else "ruined"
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
		elseif chosen == "ruin.obsidian_sanctum" and story_roll <= 50 then
			local frozen = ctx:random(1, 100) <= 50
			add_gradient_strips(
				areas,
				"obsidian_story",
				size,
				2,
				(slot % 2) == 0,
				chosen,
				if frozen then "cavern.glacier" else "cavern.basalt",
				if frozen then "encrusted" else "veined",
				{ 18, 42, 64 },
				if frozen then "finish.frosted" else nil,
				if frozen then "effect.chill" else nil
			)
		elseif chosen == "workings.forge" and story_roll <= 60 then
			local frozen = ctx:random(1, 100) <= 55
			add_gradient_strips(
				areas,
				"forge_story",
				size,
				2,
				true,
				chosen,
				if frozen then "cavern.glacier" else "cavern.basalt",
				if frozen then "encrusted" else "veined",
				{ 20, 42, 65 },
				if frozen then "finish.frosted" else nil,
				if frozen then "effect.chill" else "effect.embers"
			)
		end
	end

	-- 3. Stairs-down geological foreshadowing: the descending side bleeds in the next depth's stratum.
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
				{ 0, 22, 44 },
				nil,
				nil
			)
		end
	end

	-- 4. Subtle creature micro-ecology gradients (probabilistic, never 1:1 spoilers).
	if room ~= nil then
		local creatures = room.creatures or {}
		if (has_creature(creatures, "ice_monster") or has_creature(creatures, "yeti"))
			and ctx:random(1, 100) <= 60
		then
			if chosen ~= "cavern.glacier" then
				add_gradient_strips(
					areas,
					"frost_creep",
					size,
					1,
					(slot % 2) == 0,
					chosen,
					"cavern.glacier",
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
			if chosen ~= "cavern.limestone.fungal" and #areas == 0 then
				style.mix = {
					biome = if depth >= 4 then "cavern.limestone.fungal" else "civic.sewer",
					weight = 36,
					style = "encrusted",
				}
			end
		elseif has_creature(creatures, "dragon") and ctx:random(1, 100) <= 60 then
			style.effect = "effect.embers"
			if chosen ~= "cavern.basalt" then
				add_gradient_strips(
					areas,
					"dragon_scorch",
					size,
					1,
					true,
					chosen,
					"cavern.basalt",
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
