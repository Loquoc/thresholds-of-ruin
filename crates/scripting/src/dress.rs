//! Deterministic build-time Luau region dressing (`dress_region`) and shared
//! Luau table parsers for biome/atmosphere styles and face overrides.

use crate::fresh_env;
use mlua::{Function, Lua, Table, Value as LuaValue};
use std::cell::Cell;
use std::sync::atomic::Ordering;

/// Dedicated work budget for one deterministic region-build dressing call.
pub const DRESS_REGION_BUDGET: u64 = 2_000_000;
const MAX_DRESS_AREAS: usize = 64;
const MAX_DRESS_FACE_OVERRIDES: usize = 512;

/// Read-only room metadata supplied to `dress_region(ctx)` for procedural regions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DressRoomInfo {
    pub id: u32,
    pub min: [i32; 3],
    pub max: [i32; 3],
    pub kind: String,
    pub lit: bool,
    pub has_stairs_up: bool,
    pub has_stairs_down: bool,
    pub creatures: Vec<String>,
}

/// Read-only input snapshot passed to a scenario's `dress_region(ctx)` handler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DressRegionInput {
    pub region_id: u64,
    pub depth: u32,
    pub family: Option<String>,
    pub size: [i32; 3],
    pub seed: u64,
    pub parent_biome: Option<String>,
    pub rooms: Vec<DressRoomInfo>,
}

/// Declarative biome mix patch returned by Luau (`mix = { biome = "...", weight = 70, style = "ruined" }`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DressMixPatch {
    pub biome: Option<String>,
    pub surface: Option<String>,
    pub form: Option<String>,
    pub weight: u8,
    pub style: Option<String>,
}

/// Declarative style patch returned by Luau for a region default or sub-area.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DressStylePatch {
    pub biome: Option<String>,
    pub form: Option<String>,
    pub surface: Option<String>,
    pub finish: Option<String>,
    pub tone: Option<String>,
    pub sound: Option<String>,
    pub scent: Option<String>,
    pub air: Option<String>,
    pub exposure: Option<String>,
    pub effect: Option<String>,
    pub mix: Option<DressMixPatch>,
}

/// One ordered sub-region area returned by `dress_region(ctx)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DressAreaOutput {
    pub id: String,
    pub min: [i32; 3],
    pub max: [i32; 3],
    pub style: DressStylePatch,
}

/// One sparse face override returned by `dress_region(ctx)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DressFaceOverrideOutput {
    pub at: [i32; 3],
    pub face: u8,
    pub override_: tor_world::FaceOverride,
}

/// Complete declarative batch result returned by `dress_region(ctx)`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DressRegionOutput {
    pub default_style: Option<DressStylePatch>,
    pub areas: Vec<DressAreaOutput>,
    pub face_overrides: Vec<DressFaceOverrideOutput>,
}

pub(crate) fn parse_face_dir(face: &str) -> Option<u8> {
    match face {
        "-x" => Some(0),
        "+x" => Some(1),
        "-y" => Some(2),
        "+y" => Some(3),
        "-z" => Some(4),
        "+z" => Some(5),
        _ => None,
    }
}

pub(crate) fn parse_vec3_i32(tbl: &Table) -> mlua::Result<[i32; 3]> {
    let x: i32 = tbl.get(1)?;
    let y: i32 = tbl.get(2)?;
    let z: i32 = tbl.get(3)?;
    Ok([x, y, z])
}

pub(crate) fn parse_face_override_table(tbl: &Table) -> mlua::Result<tor_world::FaceOverride> {
    let marks = match tbl.get::<LuaValue>("marks")? {
        LuaValue::Nil => Vec::new(),
        LuaValue::Table(m) => {
            let mut out = Vec::new();
            for item in m.sequence_values::<String>() {
                out.push(item?);
            }
            out
        }
        _ => return Err(mlua::Error::runtime("marks must be an array of strings")),
    };
    Ok(tor_world::FaceOverride {
        form: tbl.get("form")?,
        surface: tbl.get("surface")?,
        finish: tbl.get("finish")?,
        tone: tbl.get("tone")?,
        marks,
        suppress_procedural: tbl
            .get::<Option<bool>>("suppress_procedural")?
            .unwrap_or(false),
    })
}

pub(crate) fn parse_region_style_table(tbl: &Table) -> mlua::Result<tor_world::RegionStyle> {
    let decorations = match tbl.get::<LuaValue>("decorations")? {
        LuaValue::Nil => Vec::new(),
        LuaValue::Table(decs) => {
            let mut out = Vec::new();
            for entry in decs.sequence_values::<Table>() {
                let entry = entry?;
                out.push(tor_world::StyleDecoration {
                    id: entry.get("id")?,
                    pattern: entry.get("pattern")?,
                    on: entry.get("on")?,
                    coverage: entry.get("coverage")?,
                    tone: entry.get("tone")?,
                });
            }
            out
        }
        _ => {
            return Err(mlua::Error::runtime(
                "decorations must be an array of tables",
            ))
        }
    };
    let mix = match tbl.get::<LuaValue>("mix")? {
        LuaValue::Nil => None,
        LuaValue::Table(m) => {
            let secondary_surface: String = m.get("secondary_surface")?;
            let weight: u8 = m.get("weight")?;
            Some(tor_world::StyleMix {
                secondary_surface,
                secondary_form: m.get("secondary_form")?,
                weight,
                style: m.get("style")?,
            })
        }
        _ => return Err(mlua::Error::runtime("mix must be a table")),
    };
    Ok(tor_world::RegionStyle {
        form: tbl.get("form")?,
        surface: tbl.get("surface")?,
        finish: tbl.get("finish")?,
        tone: tbl.get("tone")?,
        sound: tbl.get("sound")?,
        scent: tbl.get("scent")?,
        air: tbl.get("air")?,
        exposure: tbl.get("exposure")?,
        effect: tbl.get("effect")?,
        decorations,
        mix,
    })
}

fn parse_mix_patch(tbl: &Table) -> mlua::Result<DressMixPatch> {
    let weight_i64: i64 = tbl.get("weight")?;
    let weight = u8::try_from(weight_i64)
        .map_err(|_| mlua::Error::runtime("mix.weight must be between 1 and 99"))?;
    Ok(DressMixPatch {
        biome: tbl.get("biome")?,
        surface: tbl.get("surface")?,
        form: tbl.get("form")?,
        weight,
        style: tbl.get("style")?,
    })
}

fn parse_style_patch(tbl: &Table) -> mlua::Result<DressStylePatch> {
    let mix = match tbl.get::<LuaValue>("mix")? {
        LuaValue::Nil => None,
        LuaValue::Table(m) => Some(parse_mix_patch(&m)?),
        _ => return Err(mlua::Error::runtime("mix must be a table")),
    };
    Ok(DressStylePatch {
        biome: tbl.get("biome")?,
        form: tbl.get("form")?,
        surface: tbl.get("surface")?,
        finish: tbl.get("finish")?,
        tone: tbl.get("tone")?,
        sound: tbl.get("sound")?,
        scent: tbl.get("scent")?,
        air: tbl.get("air")?,
        exposure: tbl.get("exposure")?,
        effect: tbl.get("effect")?,
        mix,
    })
}

/// Deterministic SplitMix64 step for region-build randomness.
fn mix_u64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn next_u64(state: &Cell<u64>) -> u64 {
    let z = state.get().wrapping_add(0x9e37_79b9_7f4a_7c15);
    state.set(z);
    mix_u64(z)
}

pub(crate) fn invoke(
    lua: &Lua,
    chunk: &Function,
    function: &str,
    input: &DressRegionInput,
    meter: &crate::Meter,
) -> mlua::Result<DressRegionOutput> {
    lua.gc_collect()?;
    meter
        .remaining
        .store(DRESS_REGION_BUDGET, Ordering::Relaxed);
    meter.exhausted.store(false, Ordering::Relaxed);

    let env = fresh_env(lua)?;
    chunk.set_environment(env)?;
    let module: Table = chunk.call(())?;
    let handler: Function = module.get(function)?;

    let rng_state = Cell::new(input.seed ^ input.region_id.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let ctx = lua.create_table()?;
    ctx.set("region_id", input.region_id as f64)?;
    ctx.set("depth", input.depth)?;
    if let Some(family) = &input.family {
        ctx.set("family", family.as_str())?;
    }
    let size_tbl = lua.create_table()?;
    size_tbl.set(1, input.size[0])?;
    size_tbl.set(2, input.size[1])?;
    size_tbl.set(3, input.size[2])?;
    ctx.set("size", size_tbl)?;
    if let Some(parent) = &input.parent_biome {
        ctx.set("parent_biome", parent.as_str())?;
    }

    let rooms_tbl = lua.create_table()?;
    for (idx, room) in input.rooms.iter().enumerate() {
        let r = lua.create_table()?;
        r.set("id", room.id)?;
        r.set("kind", room.kind.as_str())?;
        r.set("lit", room.lit)?;
        r.set("has_stairs_up", room.has_stairs_up)?;
        r.set("has_stairs_down", room.has_stairs_down)?;
        let min_t = lua.create_table()?;
        min_t.set(1, room.min[0])?;
        min_t.set(2, room.min[1])?;
        min_t.set(3, room.min[2])?;
        let max_t = lua.create_table()?;
        max_t.set(1, room.max[0])?;
        max_t.set(2, room.max[1])?;
        max_t.set(3, room.max[2])?;
        r.set("min", min_t)?;
        r.set("max", max_t)?;
        let creatures_t = lua.create_table()?;
        for (ci, c) in room.creatures.iter().enumerate() {
            creatures_t.set(ci + 1, c.as_str())?;
        }
        r.set("creatures", creatures_t)?;
        rooms_tbl.set(idx + 1, r)?;
    }
    ctx.set("rooms", rooms_tbl)?;

    let base_seed = input.seed;
    let out = lua.scope(|scope| {
        let rand_fn = scope.create_function(move |_, (_self, lo, hi): (LuaValue, i64, i64)| {
            if lo > hi {
                return Err(mlua::Error::runtime("random(min, max): min > max"));
            }
            let span = (hi as i128 - lo as i128 + 1) as u128;
            let roll = (u128::from(next_u64(&rng_state)) % span) as i128;
            Ok((lo as i128 + roll) as i64)
        })?;
        ctx.set("random", rand_fn)?;
        let floor_roll_fn = scope.create_function(
            move |_, (_self, depth, tag, lo, hi): (LuaValue, i64, i64, i64, i64)| {
                if lo > hi {
                    return Err(mlua::Error::runtime(
                        "floor_roll(depth, tag, min, max): min > max",
                    ));
                }
                let h = mix_u64(
                    base_seed
                        ^ (depth as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
                        ^ (tag as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9),
                );
                let span = (hi as i128 - lo as i128 + 1) as u128;
                let roll = (u128::from(h) % span) as i128;
                Ok((lo as i128 + roll) as i64)
            },
        )?;
        ctx.set("floor_roll", floor_roll_fn)?;
        let ret: LuaValue = handler.call(ctx)?;
        let LuaValue::Table(res) = ret else {
            return Ok(DressRegionOutput::default());
        };
        let mut output = DressRegionOutput::default();
        if let Some(biome) = res.get::<Option<String>>("default_biome")? {
            let mut patch = match res.get::<LuaValue>("default_style")? {
                LuaValue::Table(t) => parse_style_patch(&t)?,
                _ => DressStylePatch::default(),
            };
            patch.biome = Some(biome);
            output.default_style = Some(patch);
        } else if let LuaValue::Table(t) = res.get::<LuaValue>("default_style")? {
            output.default_style = Some(parse_style_patch(&t)?);
        }
        if let LuaValue::Table(areas) = res.get::<LuaValue>("areas")? {
            for (i, entry) in areas.sequence_values::<Table>().enumerate() {
                if i >= MAX_DRESS_AREAS {
                    return Err(mlua::Error::runtime("dress_region exceeded max areas"));
                }
                let entry = entry?;
                let id: String = entry
                    .get::<Option<String>>("id")?
                    .unwrap_or_else(|| format!("area_{i}"));
                let min = parse_vec3_i32(&entry.get::<Table>("min")?)?;
                let max = parse_vec3_i32(&entry.get::<Table>("max")?)?;
                let style = parse_style_patch(&entry)?;
                output.areas.push(DressAreaOutput {
                    id,
                    min,
                    max,
                    style,
                });
            }
        }
        if let LuaValue::Table(ovs) = res.get::<LuaValue>("face_overrides")? {
            for (i, entry) in ovs.sequence_values::<Table>().enumerate() {
                if i >= MAX_DRESS_FACE_OVERRIDES {
                    return Err(mlua::Error::runtime(
                        "dress_region exceeded max face_overrides",
                    ));
                }
                let entry = entry?;
                let at = parse_vec3_i32(&entry.get::<Table>("at")?)?;
                let face_s: String = entry.get("face")?;
                let face = parse_face_dir(&face_s).ok_or_else(|| {
                    mlua::Error::runtime("face_override.face must be -x, +x, -y, +y, -z, or +z")
                })?;
                let override_ = parse_face_override_table(&entry)?;
                output.face_overrides.push(DressFaceOverrideOutput {
                    at,
                    face,
                    override_,
                });
            }
        }
        Ok(output)
    })?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Program, Runtime, RuntimeConfig, ScriptSource};

    #[test]
    fn rogue_biomes_script_is_deterministic_and_progresses_across_depths() {
        let source = include_str!("../../../scenarios/rogue/scripts/biomes.luau");
        let program = Program::compile(&[ScriptSource {
            name: "biomes".into(),
            source: source.into(),
        }])
        .expect("biomes.luau compiles");
        let handler = program
            .handler_id("biomes.dress_region")
            .expect("dress_region handler");
        let runtime = Runtime::new(program, RuntimeConfig::default()).expect("runtime");

        let make_input = |depth: u32, slot: u32, seed: u64| DressRegionInput {
            region_id: u64::from(depth) * 16 + u64::from(slot),
            depth,
            family: Some("dungeon".into()),
            size: [26, 7, 2],
            seed,
            parent_biome: None,
            rooms: vec![DressRoomInfo {
                id: slot,
                min: [0, 0, 0],
                max: [25, 6, 1],
                kind: "normal".into(),
                lit: true,
                has_stairs_up: slot == 0,
                has_stairs_down: slot == 8,
                creatures: vec![],
            }],
        };

        // The same deposit fits either side of a narrow chamber. Check
        // the whole outline, both crystal cells and the rim of untouched rock.
        for (width, height, expected_span) in
            [(5, 7, Some((3, 5))), (7, 5, Some((5, 3))), (6, 6, None)]
        {
            let mut crystal_cells = Vec::new();
            let mut fringe = Vec::new();
            for slot in 0..9 {
                let mut input = make_input(1, slot, 542);
                input.size = [width, height, 2];
                input.rooms[0].max = [width - 1, height - 1, 1];
                let out = runtime.invoke_dress_region(handler, &input).unwrap();
                for area in out.areas.iter().filter(|a| a.id.starts_with("geode_")) {
                    let [x, y, _] = area.min;
                    assert!(x > 0 && x < width - 1 && y > 0 && y < height - 1);
                    fringe.push((x, y));
                    if area.style.mix.as_ref().unwrap().weight == 64 {
                        crystal_cells.push((x, y));
                    }
                }
            }
            if let Some((dx, dy)) = expected_span {
                assert!(
                    (9..=11).contains(&fringe.len()),
                    "missing or truncated pocket in {width}x{height}"
                );
                assert_eq!(crystal_cells.len(), 2);
                let span = |values: Vec<i32>| {
                    values.iter().max().unwrap() - values.iter().min().unwrap() + 1
                };
                assert_eq!(span(fringe.iter().map(|p| p.0).collect()), dx);
                assert_eq!(span(fringe.iter().map(|p| p.1).collect()), dy);
            } else {
                assert!(fringe.is_empty());
            }
        }

        // These naturally generated wings put the lighter deposit on either side of the join.
        for (seed, neighbor) in [
            (97, "cavern.glacier"),
            (598, "cavern.warren"),
            (546, "civic.root_choked"),
        ] {
            let mut sides = std::collections::BTreeSet::new();
            for slot in 0..9 {
                let out = runtime
                    .invoke_dress_region(handler, &make_input(4, slot, seed))
                    .unwrap();
                for area in out.areas.iter().filter(|a| a.id.starts_with("wing_")) {
                    let host = area.style.biome.as_deref().unwrap();
                    let deposit = area.style.mix.as_ref().unwrap().biome.as_deref().unwrap();
                    assert!(
                        (host == neighbor && deposit == "ruin.megalith")
                            || (host == "ruin.megalith" && deposit == neighbor)
                    );
                    sides.insert(host.to_owned());
                }
            }
            assert_eq!(sides.len(), 2);
        }

        // Seed 65, depth 4: a sandstone wing meets a megalith hall along X.
        for (slot, base, inclusion, weights) in [
            (0, "cavern.sandstone", "ruin.megalith", &[14, 28][..]),
            (1, "ruin.megalith", "cavern.sandstone", &[16, 40, 64][..]),
        ] {
            let out = runtime
                .invoke_dress_region(handler, &make_input(4, slot, 65))
                .unwrap();
            assert_eq!(out.default_style.unwrap().biome.as_deref(), Some(base));
            for y in 0..7 {
                let bands: Vec<_> = out
                    .areas
                    .iter()
                    .filter(|area| area.id.starts_with("wing_"))
                    .filter(|area| (area.min[1]..=area.max[1]).contains(&y))
                    .map(|area| {
                        let mix = area.style.mix.as_ref().unwrap();
                        assert_eq!(mix.biome.as_deref(), Some(inclusion));
                        mix.weight
                    })
                    .collect();
                assert_eq!(bands, weights);
            }
        }

        // At this oblique contact the middle band widens and narrows. Adjacent
        // bands must still partition every column, including at the bends.
        let out = runtime
            .invoke_dress_region(handler, &make_input(4, 1, 65))
            .unwrap();
        let mut widths = std::collections::BTreeSet::new();
        let mut margins = std::collections::BTreeSet::new();
        for y in 0..7 {
            let mut covered = [0; 26];
            for a in out
                .areas
                .iter()
                .filter(|a| a.id.starts_with("wing_grad") && (a.min[1]..=a.max[1]).contains(&y))
            {
                if a.style.mix.as_ref().unwrap().weight == 40 {
                    widths.insert(a.max[0] - a.min[0] + 1);
                }
                for x in a.min[0]..=a.max[0] {
                    covered[x as usize] += 1;
                }
            }
            // The distal edge of this room lies at maximum X. Material from
            // the wing must run out before reaching the opposite wall.
            let mixed = covered.iter().take_while(|&&n| n == 1).count();
            assert!(mixed > 0 && covered[mixed..].iter().all(|&n| n == 0));
            margins.insert(26 - mixed);
        }
        assert!(
            margins.len() > 1 && *margins.last().unwrap() >= 3,
            "no taper into pure host rock"
        );
        assert!(widths.len() > 1, "wing boundaries moved in lockstep");

        // Seed 64 has a sewer with an outfall crossing the first row.
        let mut bed = Vec::new();
        let mut bars = Vec::new();
        for slot in 0..3 {
            let dressed = runtime
                .invoke_dress_region(handler, &make_input(1, slot, 64))
                .unwrap();
            let mut column = [None; 26];
            let mut fringe = [None; 26];
            for area in dressed.areas.iter().filter(|a| a.id.starts_with("stream_")) {
                let mix = area.style.mix.as_ref().unwrap();
                assert_eq!(mix.biome.as_deref(), Some("cavern.watercourse"));
                assert!((0..7).contains(&area.min[1]));
                if mix.weight <= 18 {
                    for x in area.min[0]..=area.max[0] {
                        assert!(fringe[x as usize]
                            .replace((area.min[1], i32::from(mix.weight)))
                            .is_none());
                    }
                }
                if mix.weight == 85 {
                    for x in area.min[0]..=area.max[0] {
                        assert!(column[x as usize].replace(area.min[1]).is_none());
                    }
                }
            }
            for (center, bank) in column.into_iter().zip(fringe) {
                let center = center.unwrap();
                bed.push(center);
                bars.push(bank.map_or(0, |(y, w)| (y - center).signum() * w));
            }
        }
        assert!(bed.iter().max().unwrap() - bed.iter().min().unwrap() >= 2);
        assert!(bed.windows(2).all(|c| (c[1] - c[0]).abs() <= 1));
        for boundary in [26, 52] {
            assert_eq!(
                bed[boundary - 1],
                bed[boundary],
                "stream jog at a room join"
            );
        }

        // Shingle builds on alternating inside banks. Between bends it
        // thins out, including at region joins, before growing on the far side.
        assert!(bars.contains(&18) && bars.contains(&-18));
        assert!(
            bars.windows(2).all(|w| (w[0] - w[1]).abs() <= 4),
            "point bar switches sides at full thickness: {bars:?}"
        );
        for seam in [26, 52] {
            assert_eq!(bars[seam - 1], bars[seam]);
        }

        // Determinism check: identical inputs produce identical outputs.
        let a = runtime
            .invoke_dress_region(handler, &make_input(5, 2, 42))
            .unwrap();
        let b = runtime
            .invoke_dress_region(handler, &make_input(5, 2, 42))
            .unwrap();
        assert_eq!(a, b);
        assert!(a
            .default_style
            .as_ref()
            .and_then(|s| s.biome.as_ref())
            .is_some());

        // Across multiple seeds, canonical biome lineages progress across
        // depths: civic.sewer on shallow levels, fungal/obsidian in mid-deep
        // bands, ruin.threshold at L26+, workings.forge only at L30+, and
        // biome-mixing gradients appear on regions.
        let mut saw_sewer_shallow = false;
        let mut saw_fungal_mid = false;
        let mut saw_obsidian_deep = false;
        let mut saw_threshold_26 = false;
        let mut saw_ironworks_before_30 = false;
        let mut saw_ironworks_30_plus = false;
        let mut saw_mixed_area = false;
        let mut pocket_sizes = std::collections::BTreeSet::new();
        let mut geode_floors = std::collections::BTreeSet::new();
        let mut selected = std::collections::BTreeSet::new();
        for seed in 1..=30u64 {
            for depth in [1, 5, 12, 20, 26, 30, 35] {
                for slot in 0..9u32 {
                    let out = runtime
                        .invoke_dress_region(handler, &make_input(depth, slot, seed))
                        .unwrap();
                    let biome = out
                        .default_style
                        .as_ref()
                        .and_then(|s| s.biome.as_deref())
                        .unwrap();
                    selected.insert(biome.to_owned());
                    assert_ne!(biome, "cavern.geode", "a geode occupied a whole room");
                    let mut pocket = std::collections::BTreeSet::new();
                    for area in &out.areas {
                        if area.style.mix.as_ref().and_then(|m| m.biome.as_deref())
                            != Some("cavern.geode")
                        {
                            continue;
                        }
                        assert!(matches!(
                            biome,
                            "workings.mine" | "cavern.basalt" | "cavern.limestone"
                        ));
                        assert_eq!(area.style.biome.as_deref(), Some(biome));
                        for x in area.min[0]..=area.max[0] {
                            for y in area.min[1]..=area.max[1] {
                                assert!((1..25).contains(&x) && (1..6).contains(&y));
                                pocket.insert((x, y));
                            }
                        }
                    }
                    if !pocket.is_empty() {
                        pocket_sizes.insert(pocket.len());
                        assert!(out.areas.iter().all(|a| a
                            .style
                            .mix
                            .as_ref()
                            .and_then(|m| m.biome.as_deref())
                            == Some("cavern.geode")));
                        assert!(pocket.len() <= 11, "oversized geode pocket");
                        assert!(
                            geode_floors.insert((seed, depth)),
                            "second geode room on a floor"
                        );
                    }
                    if depth <= 5 && biome == "civic.sewer" {
                        saw_sewer_shallow = true;
                    }
                    if (5..=14).contains(&depth) && biome == "cavern.limestone.fungal" {
                        saw_fungal_mid = true;
                    }
                    if depth >= 18 && biome == "ruin.obsidian_sanctum" {
                        saw_obsidian_deep = true;
                    }
                    if depth >= 26 && biome == "ruin.threshold" {
                        saw_threshold_26 = true;
                    }
                    if depth < 30 && biome == "workings.forge" {
                        saw_ironworks_before_30 = true;
                    }
                    if depth >= 30 && biome == "workings.forge" {
                        saw_ironworks_30_plus = true;
                    }
                    if out.areas.iter().any(|a| a.style.mix.is_some()) {
                        saw_mixed_area = true;
                    }
                }
            }
        }
        assert!(pocket_sizes.len() > 1, "every pocket has the same outline");
        eprintln!(
            "Geode pockets on {} of 210 sampled floors",
            geode_floors.len()
        );
        assert!(
            (1..=15).contains(&geode_floors.len()),
            "geodes on {} of 210 sampled floors",
            geode_floors.len()
        );
        for required in [
            "cavern.watercourse",
            "civic.root_choked",
            "workings.collapse",
            "cavern.geothermal",
        ] {
            assert!(
                selected.contains(required),
                "Rogue never selected {required}"
            );
        }
        assert!(saw_sewer_shallow, "expected civic.sewer on shallow depths");
        assert!(
            saw_fungal_mid,
            "expected cavern.limestone.fungal in mid depths"
        );
        assert!(
            saw_obsidian_deep,
            "expected ruin.obsidian_sanctum in deep depths"
        );
        assert!(saw_threshold_26, "expected ruin.threshold at depth 26+");
        assert!(
            !saw_ironworks_before_30,
            "workings.forge should not appear before depth 30"
        );
        assert!(
            saw_ironworks_30_plus,
            "expected workings.forge easter egg at depth 30+"
        );
        assert!(
            saw_mixed_area,
            "expected rogue biome script to emit mixed gradient areas"
        );
    }
}
