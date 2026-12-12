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
			{ biome = "civic.stone", weight = 22 },
			{ biome = "civic.sewer", weight = 18 },
			{ biome = "civic.cellar", weight = 14 },
			{ biome = "cavern.limestone", weight = 14 },
			{ biome = "workings.mine", weight = 10 },
			{ biome = "civic.root_choked", weight = 12 },
			{ biome = "cavern.watercourse", weight = 10 },
		}
	elseif depth <= 6 then
		-- Act II: Reclaimed Mines, Sewers & Karst Caverns
		return {
			{ biome = "civic.stone", weight = 13 },
			{ biome = "civic.sewer", weight = 12 },
			{ biome = "cavern.limestone", weight = 13 },
			{ biome = "cavern.limestone.fungal", weight = 10 },
			{ biome = "workings.mine", weight = 12 },
			{ biome = "cavern.sandstone", weight = 6 },
			{ biome = "burial.catacomb", weight = 3 },
			{ biome = "ruin.megalith", weight = 3 },
			{ biome = "cavern.watercourse", weight = 10 },
			{ biome = "civic.root_choked", weight = 10 },
			{ biome = "workings.collapse", weight = 8 },
		}
	elseif depth <= 11 then
		-- Act III: Fungal Grottos, Ossuary Catacombs & Deep Warrens
		return {
			{ biome = "burial.catacomb", weight = 18 },
			{ biome = "cavern.limestone.fungal", weight = 17 },
			{ biome = "cavern.warren", weight = 15 },
			{ biome = "workings.mine", weight = 12 },
			{ biome = "burial.crypt", weight = 14 },
			{ biome = "cavern.limestone", weight = 9 },
			{ biome = "workings.collapse", weight = 8 },
			{ biome = "cavern.watercourse", weight = 7 },
		}
	elseif depth <= 16 then
		-- Act IV: Sunken Vaults, Granite Crypts & Glacial Seep
		return {
			{ biome = "ruin.sunken_vault", weight = 18 },
			{ biome = "burial.crypt", weight = 17 },
			{ biome = "ruin.ancient", weight = 13 },
			{ biome = "ruin.megalith", weight = 5 },
			{ biome = "cavern.glacier", weight = 14 },
			{ biome = "cavern.limestone.fungal", weight = 10 },
			{ biome = "cavern.basalt", weight = 12 },
			{ biome = "cavern.watercourse", weight = 6 },
			{ biome = "workings.collapse", weight = 5 },
		}
	elseif depth <= 24 then
		-- Act V: Volcanic Faults & Obsidian Sanctums
		return {
			{ biome = "cavern.basalt", weight = 22 },
			{ biome = "ruin.obsidian_sanctum", weight = 20 },
			{ biome = "ruin.ancient", weight = 14 },
			{ biome = "ruin.megalith", weight = 5 },
			{ biome = "ruin.sunken_vault", weight = 8 },
			{ biome = "burial.crypt", weight = 8 },
			{ biome = "cavern.geothermal", weight = 14 },
			{ biome = "cavern.limestone", weight = 9 },
		}
	elseif depth <= 29 then
		-- Act VIa: Approaching the Thresholds of Ruin
		return {
			{ biome = "ruin.threshold", weight = 35 },
			{ biome = "ruin.obsidian_sanctum", weight = 22 },
			{ biome = "cavern.basalt", weight = 15 },
			{ biome = "ruin.ancient", weight = 8 },
			{ biome = "cavern.geothermal", weight = 13 },
			{ biome = "workings.collapse", weight = 7 },
		}
	else
		-- Act VIb (Depth 30+): Thresholds of Ruin & Deep Frost-Locked Ironworks
		return {
			{ biome = "ruin.threshold", weight = 34 },
			{ biome = "ruin.obsidian_sanctum", weight = 20 },
			{ biome = "cavern.basalt", weight = 16 },
			{ biome = "workings.forge", weight = 12 },
			{ biome = "cavern.geothermal", weight = 11 },
			{ biome = "cavern.basalt", weight = 7 },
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

-- A contact can be approached from either biome. Keep the two directions
-- together so adding a neighbor to a rare host also makes the host discoverable.
local monument_contacts = { "cavern.glacier", "cavern.warren", "civic.root_choked" }

-- Geologically & architecturally compatible secondary wing biome for multi-biome levels.
local function compatible_secondary(ctx: any, depth: number, primary: string): string?
	if ctx:floor_roll(depth, 2, 1, 100) > 85 then
		if (primary == "cavern.limestone" or primary == "cavern.basalt")
			and ctx:floor_roll(depth, 10, 1, 100) <= 35 then
			return "cavern.geode"
		end
		return nil
	end
	if depth >= 3 then
		local contact_roll = ctx:floor_roll(depth, 17, 1, 100)
		if primary == "ruin.megalith" and contact_roll <= 33 then
			return monument_contacts[ctx:floor_roll(depth, 18, 1, #monument_contacts)]
		elseif contact_roll <= 12 and table.find(monument_contacts, primary) ~= nil then
			return "ruin.megalith"
		end
	end
	local candidates: { string } = {}
	if primary == "cavern.watercourse" then
		candidates = { "civic.sewer", "cavern.limestone", "ruin.sunken_vault", "cavern.glacier" }
	elseif primary == "civic.root_choked" then
		candidates = { "civic.stone", "civic.cellar", "cavern.warren" }
	elseif primary == "workings.collapse" then
		candidates = { "workings.mine", "cavern.sandstone", "burial.catacomb" }
	elseif primary == "cavern.geothermal" then
		candidates = if depth >= 30
			then { "cavern.basalt", "workings.forge", "cavern.glacier" }
			else { "cavern.basalt", "ruin.obsidian_sanctum", "cavern.glacier" }
	elseif primary == "civic.stone" then
		candidates = { "civic.sewer", "cavern.warren", "civic.cellar", "cavern.limestone.fungal", "civic.root_choked" }
	elseif primary == "civic.sewer" then
		candidates = { "civic.stone", "cavern.warren", "cavern.limestone.fungal", "civic.cellar", "cavern.watercourse" }
	elseif primary == "civic.cellar" then
		candidates = { "civic.stone", "civic.sewer", "cavern.warren", "workings.mine" }
	elseif primary == "cavern.limestone" then
		candidates = { "cavern.limestone.fungal", "cavern.sandstone", "cavern.glacier", "cavern.basalt" }
	elseif primary == "cavern.limestone.fungal" then
		candidates = { "cavern.limestone", "civic.sewer", "burial.catacomb", "cavern.warren" }
	elseif primary == "cavern.sandstone" then
		candidates = { "ruin.ancient", "cavern.limestone", "cavern.warren", "workings.collapse" }
	elseif primary == "workings.mine" then
		candidates = { "cavern.warren", "cavern.limestone", "civic.stone", "cavern.limestone.fungal", "cavern.geode" }
	elseif primary == "burial.catacomb" then
		candidates = { "cavern.limestone.fungal", "cavern.warren", "burial.crypt", "civic.stone" }
	elseif primary == "cavern.warren" then
		candidates = { "civic.sewer", "workings.mine", "civic.stone", "cavern.limestone.fungal" }
	elseif primary == "burial.crypt" then
		candidates = { "ruin.sunken_vault", "ruin.ancient", "cavern.glacier", "burial.catacomb" }
	elseif primary == "cavern.glacier" then
		candidates = { "ruin.obsidian_sanctum", "cavern.basalt", "cavern.limestone", "burial.crypt", "cavern.geothermal" }
	elseif primary == "ruin.sunken_vault" then
		candidates = { "ruin.ancient", "cavern.limestone.fungal", "civic.sewer", "burial.crypt", "cavern.watercourse" }
	elseif primary == "ruin.megalith" then
		candidates = { "cavern.sandstone", "ruin.ancient", "burial.catacomb" }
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
		candidates = { "cavern.glacier", "cavern.basalt", "ruin.obsidian_sanctum", "cavern.geothermal" }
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
	extra_effect: string?,
	wing_phase: number?,
	pure_host_edge: boolean?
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
	local cross_span = if axis == 1 then sy else sx
	local sections = if wing_phase ~= nil then math.min(10, cross_span) else 1
	for section = 0, sections - 1 do
		local cross_lo = math.floor(section * cross_span / sections)
		local cross_hi = math.floor((section + 1) * cross_span / sections) - 1
		local phase = (wing_phase or 0) + 4.6 * section / math.max(1, sections - 1)
		local amplitude = math.min(4, math.floor(span / (2 * count)))
		local suffix = if wing_phase ~= nil then "_" .. tostring(section) else ""
		local function edge(index: number): number
			local straight = math.floor(index * span / count)
			if wing_phase == nil or index == 0 or index == count then
				return straight
			end
			-- The leading edge and trailing edge share the main bend. A smaller
			-- out-of-phase lobe widens one bank and pinches the next.
			local bend = 0.68 * math.sin(phase) + 0.32 * math.sin(2 * phase + index * 1.9)
			return straight + math.round(amplitude * bend)
		end
		for i = 1, count do
			local w = weights[i]
			if w >= 1 and w <= 99 then
				local band_idx = if toward_max then i else (count - i + 1)
				local lo = edge(band_idx - 1)
				local hi = edge(band_idx) - 1
				if pure_host_edge and i == 1 then
					-- The sparse fringe runs out in tongues along the outer
					-- margin. A shallow tongue can pinch out completely.
					local width = hi - lo + 1
					local margin = math.round(width * (0.55 + 0.43 * math.sin(2 * phase + 0.7)))
					if toward_max then
						lo += margin
					else
						hi -= margin
					end
				end
				if lo <= hi and lo >= 0 and hi < span then
					local min_v = if axis == 1 then { lo, cross_lo, 0 } else { cross_lo, lo, 0 }
					local max_v = if axis == 1 then { hi, cross_hi, sz - 1 } else { cross_hi, hi, sz - 1 }
					local entry: { [string]: any } = {
						id = id_prefix .. "_" .. tostring(i) .. suffix,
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
end

-- A short crystal lens enclosed by its host. Silica-rich seams lead into
-- two adjacent crystal-bearing cells; the wider fringe stays mostly host rock.
local function add_geode_pocket(ctx: any, depth: number, host: string, areas: { any })
	local sx, sy, sz = ctx.size[1], ctx.size[2], ctx.size[3]
	-- Prefer a lengthwise fracture; where both orientations fit, some seams
	-- cross the chamber. Keep a full cell of host rock around either outline.
	local fits_x = sx >= 7 and sy >= 5
	local fits_y = sy >= 7 and sx >= 5
	if not (fits_x or fits_y) then
		return
	end
	local strike = ctx:floor_roll(depth, 16, 0, 3)
	local north_south = fits_y and (not fits_x or strike >= (if sy > sx then 1 elseif sx == sy then 2 else 3))
	local length = if north_south then sy else sx
	local breadth = if north_south then sx else sy
	local along = math.clamp(math.floor(length / 2) + ctx:floor_roll(depth, 12, -2, 2), 3, length - 4)
	local across = math.clamp(math.floor(breadth / 2) + ctx:floor_roll(depth, 13, -1, 1), 2, breadth - 3)
	local lean = if ctx:floor_roll(depth, 14, 0, 1) == 0 then -1 else 1
	local taper = ctx:floor_roll(depth, 15, 0, 2)
	for dy = -1, 1 do
		local half = 2 - math.abs(dy)
		for dx = -half, half do
			-- Pinch the shell along the fracture on one or both flanks.
			if dy ~= 0 and dx == dy * lean and (taper == 2 or (taper == 1 and dy < 0)) then
				continue
			end
			local distance = math.abs(dx) + math.abs(dy)
			local core = dy == 0 and (dx == 0 or dx == lean)
			local x = if north_south then across + dy else along + dx
			local y = if north_south then along + dx else across + dy
			local weight = if core then 64 elseif distance == 1 then 40 else 16
			table.insert(areas, {
				id = "geode_" .. tostring(dx + 2) .. "_" .. tostring(dy + 1),
				min = { x, y, 0 }, max = { x, y, sz - 1 },
				biome = host, mix = { biome = "cavern.geode", weight = weight, style = "auto" },
			})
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

	-- A pocket occupies one room on the floor. Its host continues through
	-- the rest of the wing and surrounds the crystal margin on every side.
	local pocket_floor = secondary == "cavern.geode"
	if pocket_floor then
		secondary = nil
	end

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

	if pocket_floor and chosen == primary and room ~= nil and room.kind ~= "maze"
		and slot == ctx:floor_roll(depth, 11, 0, 8) then
		add_geode_pocket(ctx, depth, chosen, areas)
		if #areas > 0 then
			-- Keep stair and creature overlays from crossing the crystal rind.
			return { default_biome = chosen, default_style = style, areas = areas }
		end
	end

	-- A stream crosses the three slots on its row. Sample a shared floor-space
	-- centerline so the shingle and wet bed meet across adjacent region faces.
	if secondary == "cavern.watercourse" and room ~= nil and room.kind ~= "maze" then
		chosen = primary
		in_wing = false
		adjacent_to_wing = false
		if row == wing_line then
			local phase = ctx:floor_roll(depth, 8, 0, 628) / 100
			-- Follow the bend one column at a time. Extend a dressing area while
			-- its row and weight agree, so straight reaches stay compact.
			for dy = -2, 2 do
				local last: any = nil
				for x = 0, size[1] - 1 do
					local angle = (col + x / math.max(1, size[1] - 1)) * 2.35 + phase
					local bend = math.sin(angle)
					local bank = math.floor((size[2] - 1) / 2 + 1.6 * bend)
					local y = bank + dy
					local weight = if dy == 0 then 85 else 38
					if math.abs(dy) == 2 then
						-- The gravel bar fans out on the inside of a bend and tapers
						-- to nothing as the channel crosses to the opposite bank.
						weight = math.round(18 * math.clamp(-math.sign(dy) * bend / 0.78, 0, 1))
					end
					if weight == 0 or y < 0 or y >= size[2] then
						last = nil
					elseif last ~= nil and last.min[2] == y and last.mix.weight == weight then
						last.max[1] = x
					else
						last = {
							id = "stream_" .. tostring(x) .. "_" .. tostring(dy + 2),
							min = { x, y, 0 }, max = { x, y, size[3] - 1 },
							biome = chosen, mix = { biome = secondary, weight = weight, style = "layered" },
						}
						table.insert(areas, last)
					end
				end
			end
		end
	end

	-- 1. Geological wing-boundary gradients across the 3x3 floor.
	local along_wing = if wing_axis == 0 then col else row
	local wing_phase = ctx:floor_roll(depth, 9, 0, 628) / 100 + 4.6 * along_wing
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
			nil,
			wing_phase,
			true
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
			if wing_line == 1 then { 28, 0, 28 } else { 0, 14, 28 },
			nil,
			nil,
			wing_phase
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
