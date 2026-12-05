//! Shared semantic atmosphere lookup and deterministic procedural face
//! decoration placement for Text, ASCII, headless, and 3D clients.

use tor_protocol::{
    face_normal, AtmosphereView, CellView, DecorationCoverage, DecorationRuleView, FaceOverrideView,
};

/// Resolve a dotted semantic token by progressively falling back to parent
/// prefixes (`a.b.c` -> `a.b` -> `a`).
pub fn lookup_dotted<T: Copy>(table: &[(&str, T)], token: &str) -> Option<T> {
    let mut current = token;
    loop {
        if let Some((_, value)) = table.iter().find(|(k, _)| *k == current) {
            return Some(*value);
        }
        let (parent, _) = current.rsplit_once('.')?;
        current = parent;
    }
}

const SURFACES: &[(&str, &str)] = &[
    ("stone.limestone", "pale limestone"),
    ("stone.basalt", "charcoal basalt"),
    ("stone.granite", "speckled granite"),
    ("stone.sandstone", "red sandstone"),
    ("stone.ashlar", "dressed stone blocks"),
    ("stone.ruin_slate", "weathered slate ashlar"),
    ("stone", "stone"),
    ("earth.clay", "packed clay"),
    ("earth.sand", "packed sand"),
    ("earth.packed", "packed earth"),
    ("earth", "earth"),
    ("wood.timber", "rough-hewn timber"),
    ("wood", "wood"),
    ("metal.iron", "riveted dark iron"),
    ("metal", "dull metal"),
    ("plaster", "plaster"),
    ("ice.glacial", "glacial ice"),
    ("ice", "ice"),
];

const FORMS: &[(&str, &str)] = &[
    ("shell.sculpted", "sculpted natural rock"),
    ("shell.cut", "hewn stone"),
    ("shell.coursed", "coursed stonework"),
    ("shell.planked", "joined planking"),
    ("shell.packed", "packed ground"),
    ("shell", "worked surface"),
];

const FINISHES: &[(&str, &str)] = &[
    ("finish.matte", "matte"),
    ("finish.damp", "damp"),
    ("finish.worn", "worn"),
    ("finish.painted", "painted"),
    ("finish.frosted", "frosted"),
    ("finish", "weathered"),
];

const MARKS: &[(&str, &str)] = &[
    ("relief.ribs", "shallow folds"),
    ("relief.flowstone", "folds of flowstone"),
    ("relief.columns", "basalt columns"),
    ("relief.ropy", "ropy lava ridges"),
    ("relief.spiral", "carved spirals"),
    ("relief.panel", "carved wall panels"),
    ("relief.coffer", "recessed coffers"),
    ("relief.incised", "incised lines"),
    ("relief.star_lozenge", "carved star lozenges"),
    ("relief.niche", "recessed sentinel niches"),
    ("relief.strata_ledge", "wind-carved sandstone ledges"),
    ("relief.roots", "creeping gnarled roots"),
    ("relief.rivets", "riveted iron plates"),
    ("relief.grate", "recessed iron grating"),
    ("relief.beams", "heavy timber shoring"),
    ("relief", "carved relief"),
    ("mark.band", "thin mineral banding"),
    ("mark.stain", "mineral staining"),
    ("mark.wear", "worn patches"),
    ("mark.tool", "shallow tool nicks"),
    ("mark.scorch", "blackened scorch marks"),
    ("mark", "surface markings"),
    ("cover.scatter", "scattered grit"),
    ("cover.growth", "clinging moss"),
    ("cover.ash", "patches of ash"),
    ("cover.frost", "sparkling rime frost"),
    ("cover.sand_drift", "wind-rippled sand drifts"),
    ("cover", "surface cover"),
    ("formation.crystal", "crystal clusters"),
    ("formation.amethyst", "violet crystal clusters"),
    ("formation.ice_spire", "glacial ice spires"),
    ("formation.icicle", "hanging icicles"),
    ("formation.spire", "stone spires"),
    ("formation.rubble", "loose rubble"),
    ("formation.stalagmite", "stalagmites"),
    ("formation.stalactite", "stalactites"),
    ("formation.lava_drip", "hardened lava drips"),
    ("formation", "rock formations"),
];

const SOUNDS: &[(&str, &str)] = &[
    ("ambient.quiet", "The air is quiet."),
    (
        "ambient.drip.occasional",
        "Water ticks occasionally against stone.",
    ),
    ("ambient.drip", "Water drips steadily against stone."),
    ("ambient.wind", "A dry wind moves past the stone."),
    ("ambient.leaves", "Leaves rustle softly overhead."),
    (
        "ambient.water",
        "A steady wash of moving water carries through the air.",
    ),
    ("ambient.echo", "Faint echoes linger against the walls."),
    ("ambient", "A quiet ambient murmur fills the space."),
];

const SCENTS: &[(&str, &str)] = &[
    ("scent.earth", "The air smells of damp earth."),
    ("scent.wood", "A faint smell of dry wood hangs in the air."),
    ("scent.stale", "The air smells flat and stale."),
    (
        "scent.wax",
        "A lingering scent of candle wax hangs in the air.",
    ),
    ("scent", "A faint scent lingers in the air."),
];

const AIR: &[(&str, &str)] = &[
    ("cool", "cool"),
    ("still", "still"),
    ("breezy", "breezy"),
    ("close", "close"),
];

const EFFECTS: &[(&str, &str)] = &[
    ("effect.haze", "Outlines nearby fade into a pale haze."),
    (
        "effect.dust",
        "Fine motes of dust hang motionless in the air.",
    ),
    (
        "effect.embers",
        "Faint embers drift lazily through the warm air.",
    ),
    ("effect.chill", "A biting chill hangs in the air."),
    ("effect", "The air softens distant outlines."),
];

pub fn describe_surface(token: &str) -> &'static str {
    lookup_dotted(SURFACES, token).unwrap_or("stone")
}

pub fn describe_form(token: &str) -> &'static str {
    lookup_dotted(FORMS, token).unwrap_or("worked surface")
}

pub fn describe_finish(token: &str) -> &'static str {
    lookup_dotted(FINISHES, token).unwrap_or("weathered")
}

pub fn describe_mark(token: &str) -> &'static str {
    lookup_dotted(MARKS, token).unwrap_or("surface markings")
}

pub fn describe_sound(token: &str) -> &'static str {
    lookup_dotted(SOUNDS, token).unwrap_or("The air is quiet.")
}

pub fn describe_scent(token: &str) -> &'static str {
    lookup_dotted(SCENTS, token).unwrap_or("The air carries no distinct scent.")
}

pub fn describe_air(token: &str) -> Option<&'static str> {
    lookup_dotted(AIR, token)
}

pub fn describe_effect(token: &str) -> Option<&'static str> {
    lookup_dotted(EFFECTS, token)
}

/// Deterministic 64-bit FNV-1a hash of `(cell_key, face, rule_id)` so Text,
/// ASCII, headless, and 3D agree on which faces receive procedural decorations.
fn procedural_hash(cell_key: &str, face: u8, rule_id: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x100000001b3);
        }
    };
    mix(&mut h, cell_key.as_bytes());
    mix(&mut h, &[0xff, face]);
    mix(&mut h, rule_id.as_bytes());
    // Final SplitMix64 avalanche.
    h ^= h >> 30;
    h = h.wrapping_mul(0xbf58476d1ce4e5b9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94d049bb133111eb);
    h ^ (h >> 31)
}

fn coverage_threshold(coverage: DecorationCoverage) -> u64 {
    match coverage {
        DecorationCoverage::Sparse => 20,
        DecorationCoverage::Moderate => 45,
        DecorationCoverage::Dense => 75,
    }
}

/// Iterator over deterministic procedural decoration rules that apply to `face`
/// (`0..6`, observer frame) on a solid cell with `cell_key`.
pub fn procedural_face_marks_iter<'a, 'k>(
    cell_key: &'k str,
    face: u8,
    gravity: Option<[i8; 3]>,
    rules: &'a [DecorationRuleView],
) -> impl Iterator<Item = &'a DecorationRuleView> + 'k
where
    'a: 'k,
{
    let normal = face_normal(face);
    rules.iter().filter(move |rule| {
        let Some(normal) = normal else {
            return false;
        };
        rule.on.matches_face(normal, gravity)
            && (procedural_hash(cell_key, face, &rule.id) % 100) < coverage_threshold(rule.coverage)
    })
}

/// Deterministically select procedural decoration rules that apply to `face`
/// (`0..6`, observer frame) on a solid cell with `cell_key`.
pub fn procedural_face_marks<'a>(
    cell_key: &str,
    face: u8,
    gravity: Option<[i8; 3]>,
    rules: &'a [DecorationRuleView],
) -> Vec<&'a DecorationRuleView> {
    procedural_face_marks_iter(cell_key, face, gravity, rules).collect()
}

/// Effective resolved appearance of one visible exposed face on a solid cell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResolvedFace<'a> {
    pub face: u8,
    pub form: Option<&'a str>,
    pub surface: Option<&'a str>,
    pub finish: Option<&'a str>,
    pub tone: Option<&'a str>,
    pub marks: Vec<&'a str>,
    pub overridden: bool,
}

impl<'a> ResolvedFace<'a> {
    /// Human-readable one-sentence inspection description shared by Text and ASCII.
    pub fn describe_inspection(&self) -> Option<String> {
        let surface = self.surface.map(describe_surface);
        let finish = self.finish.map(describe_finish);
        let form = self.form.map(describe_form);
        if surface.is_none() && finish.is_none() && form.is_none() && self.marks.is_empty() {
            return None;
        }
        let mut head = String::new();
        if let Some(fin) = finish {
            head.push_str(fin);
            head.push(' ');
        }
        if let Some(surf) = surface {
            head.push_str(surf);
        } else if let Some(f) = form {
            head.push_str(f);
        } else {
            head.push_str("stone");
        }
        if let (Some(_), Some(f)) = (surface, form) {
            if self.form == Some("shell.cut") {
                head.push_str(" (");
                head.push_str(f);
                head.push(')');
            }
        }
        let mut sentence = format!("The face shows {head}");
        if !self.marks.is_empty() {
            let mut distinct: Vec<&str> = Vec::new();
            for mark in &self.marks {
                let phrase = describe_mark(mark);
                if !distinct.contains(&phrase) {
                    distinct.push(phrase);
                }
            }
            sentence.push_str(" marked with ");
            sentence.push_str(&distinct.join(" and "));
        }
        sentence.push('.');
        Some(sentence)
    }
}

/// Resolve the effective appearance of observer-frame `face` (`0..6`) on `cell`
/// under `atmosphere`, applying sparse `FaceOverrideView` precedence over
/// procedural biome decorations.
pub fn resolve_face<'a>(
    cell: &'a CellView,
    face: u8,
    atmosphere: Option<&'a AtmosphereView>,
) -> ResolvedFace<'a> {
    let mut marks = Vec::new();
    let (form, surface, finish, tone, overridden) =
        resolve_face_into(cell, face, atmosphere, &mut marks);
    ResolvedFace {
        face,
        form,
        surface,
        finish,
        tone,
        marks,
        overridden,
    }
}

/// Zero-allocation variant of [`resolve_face`] that populates a caller-provided
/// `marks` buffer (clearing it first) and returns `(form, surface, finish, tone, overridden)`.
#[allow(clippy::type_complexity)]
pub fn resolve_face_into<'a>(
    cell: &'a CellView,
    face: u8,
    atmosphere: Option<&'a AtmosphereView>,
    marks: &mut Vec<&'a str>,
) -> (
    Option<&'a str>,
    Option<&'a str>,
    Option<&'a str>,
    Option<&'a str>,
    bool,
) {
    marks.clear();
    let ov: Option<&FaceOverrideView> = cell.face_overrides.iter().find(|o| o.face == face);
    let form = ov
        .and_then(|o| o.form.as_deref())
        .or_else(|| atmosphere.and_then(|a| a.form.as_deref()));
    let surface = ov
        .and_then(|o| o.surface.as_deref())
        .or_else(|| atmosphere.and_then(|a| a.surface.as_deref()));
    let finish = ov
        .and_then(|o| o.finish.as_deref())
        .or_else(|| atmosphere.and_then(|a| a.finish.as_deref()));
    let tone = ov
        .and_then(|o| o.tone.as_deref())
        .or_else(|| atmosphere.and_then(|a| a.tone.as_deref()));

    let suppress = ov.is_some_and(|o| o.suppress_procedural);
    if !suppress {
        if let Some(atmo) = atmosphere {
            for rule in procedural_face_marks_iter(&cell.key, face, atmo.gravity, &atmo.decorations)
            {
                marks.push(rule.pattern.as_str());
            }
        }
    }
    if let Some(o) = ov {
        for mark in &o.marks {
            if !marks.contains(&mark.as_str()) {
                marks.push(mark.as_str());
            }
        }
    }
    (form, surface, finish, tone, ov.is_some())
}

/// Detailed appearance is observable only on a disclosed, lit face of a solid.
pub fn visible_faces<'a>(
    cell: &'a CellView,
    atmosphere: Option<&'a AtmosphereView>,
) -> impl Iterator<Item = ResolvedFace<'a>> + 'a {
    visible_faces_for(cell, move |_| atmosphere)
}

/// Like [`visible_faces`], resolving each exposed face against its own
/// server-assigned atmosphere (supporting two-sided dividing walls).
pub fn visible_faces_for<'a>(
    cell: &'a CellView,
    face_atmosphere: impl Fn(u8) -> Option<&'a AtmosphereView> + 'a,
) -> impl Iterator<Item = ResolvedFace<'a>> + 'a {
    (0..6)
        .filter(move |face| cell.wall && cell.lit && cell.visible_faces & (1 << face) != 0)
        .map(move |face| resolve_face(cell, face, face_atmosphere(face)))
}

/// Report each distinct observed face description once, in observation order.
pub fn inspect_faces<'a>(faces: impl Iterator<Item = ResolvedFace<'a>>) -> Vec<String> {
    let mut descriptions = Vec::new();
    for description in faces.filter_map(|face| face.describe_inspection()) {
        if !descriptions.contains(&description) {
            descriptions.push(description);
        }
    }
    descriptions
}

/// Summarize the observer's area and marks on lit faces, including other visible areas.
pub fn describe_area_look<'a>(
    atmosphere: Option<&AtmosphereView>,
    cells: &'a [CellView],
    face_atmosphere: impl Fn(&CellView, u8) -> Option<&'a AtmosphereView>,
) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some((atmosphere, surface)) =
        atmosphere.and_then(|a| a.surface.as_deref().map(|s| (a, s)))
    {
        let surf = describe_surface(surface);
        let fin = atmosphere.finish.as_deref().map(describe_finish);
        let form = atmosphere.form.as_deref().map(describe_form);
        let desc = match (fin, form) {
            (Some(f), Some(fm)) if atmosphere.form.as_deref() == Some("shell.coursed") => {
                format!("The {fm} is {f} {surf}.")
            }
            (Some(f), _) => format!("The surrounding rock is {f} {surf}."),
            (None, Some(fm)) => format!("The passage is {fm} of {surf}."),
            (None, None) => format!("The surrounding surfaces are {surf}."),
        };
        parts.push(desc);
    }

    // Collect distinct marks observed on currently visible solid faces.
    let mut seen_marks: Vec<&'static str> = Vec::new();
    let mut saw_cut = false;
    for cell in cells {
        for resolved in visible_faces_for(cell, |face| face_atmosphere(cell, face)) {
            if resolved.overridden && resolved.form == Some("shell.cut") {
                saw_cut = true;
            }
            for mark in resolved.marks {
                let phrase = describe_mark(mark);
                if !seen_marks.contains(&phrase) {
                    seen_marks.push(phrase);
                }
            }
        }
    }
    if saw_cut {
        parts.push("Freshly cut stone faces break the older rock.".into());
    }
    if !seen_marks.is_empty() {
        parts.push(format!("Visible faces show {}.", seen_marks.join(", ")));
    }
    if let Some(effect) = atmosphere
        .and_then(|a| a.effect.as_deref())
        .and_then(describe_effect)
    {
        parts.push(effect.into());
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

/// Answer `listen` from disclosed area atmosphere.
pub fn describe_area_listen(atmosphere: &AtmosphereView) -> Option<&'static str> {
    atmosphere.sound.as_deref().map(describe_sound)
}

/// Answer `smell` from disclosed area atmosphere.
pub fn describe_area_smell(atmosphere: &AtmosphereView) -> Option<String> {
    if let Some(scent) = atmosphere.scent.as_deref() {
        return Some(describe_scent(scent).into());
    }
    atmosphere
        .air
        .as_deref()
        .and_then(describe_air)
        .map(|air| format!("The air feels {air}, carrying no distinct scent."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tor_protocol::{FaceSelector, Position};

    fn solid_cell(key: &str, visible_faces: u8, overrides: Vec<FaceOverrideView>) -> CellView {
        CellView {
            object_presentation: None,
            lit: true,
            door: None,
            trap: None,
            material: "stone".into(),
            key: key.into(),
            stairs_up: false,
            stairs_down: false,
            position: Position { x: 1, y: 0, z: 0 },
            wall: true,
            place_hint: false,
            asset: None,
            visible_faces,
            face_overrides: overrides,
            style: None,
        }
    }

    #[test]
    fn understone_recipes_name_distinct_forms_and_surfaces() {
        assert_eq!(describe_surface("stone.ashlar"), "dressed stone blocks");
        assert_eq!(
            describe_surface("stone.ruin_slate"),
            "weathered slate ashlar"
        );
        assert_eq!(describe_surface("ice.glacial"), "glacial ice");
        assert_eq!(describe_surface("stone.sandstone"), "red sandstone");
        assert_eq!(describe_surface("metal.iron"), "riveted dark iron");
        for (token, phrase) in [
            ("relief.flowstone", "folds of flowstone"),
            ("formation.stalagmite", "stalagmites"),
            ("formation.stalactite", "stalactites"),
            ("relief.columns", "basalt columns"),
            ("formation.lava_drip", "hardened lava drips"),
            ("relief.ropy", "ropy lava ridges"),
            ("cover.ash", "patches of ash"),
            ("relief.spiral", "carved spirals"),
            ("relief.panel", "carved wall panels"),
            ("relief.coffer", "recessed coffers"),
            ("relief.star_lozenge", "carved star lozenges"),
            ("relief.niche", "recessed sentinel niches"),
            ("formation.amethyst", "violet crystal clusters"),
            ("relief.strata_ledge", "wind-carved sandstone ledges"),
            ("relief.roots", "creeping gnarled roots"),
            ("relief.rivets", "riveted iron plates"),
            ("relief.grate", "recessed iron grating"),
            ("cover.frost", "sparkling rime frost"),
            ("cover.sand_drift", "wind-rippled sand drifts"),
            ("formation.icicle", "hanging icicles"),
            ("formation.ice_spire", "glacial ice spires"),
        ] {
            assert_eq!(describe_mark(token), phrase, "{token}");
        }
    }

    #[test]
    fn dotted_fallback_resolves_unknown_children_to_known_parents() {
        assert_eq!(describe_surface("stone.limestone.fossil"), "pale limestone");
        assert_eq!(describe_surface("stone.exotic"), "stone");
        assert_eq!(
            describe_sound("ambient.drip.slow"),
            "Water drips steadily against stone."
        );
    }

    #[test]
    fn face_override_supersedes_procedural_decoration() {
        let atmo = AtmosphereView {
            form: Some("shell.sculpted".into()),
            surface: Some("stone.limestone".into()),
            finish: Some("finish.damp".into()),
            gravity: Some([0, 0, -1]),
            decorations: vec![DecorationRuleView {
                id: "wall_folds".into(),
                pattern: "relief.ribs".into(),
                on: FaceSelector::Lateral,
                coverage: DecorationCoverage::Dense,
                tone: None,
            }],
            ..Default::default()
        };
        let cut_ov = FaceOverrideView {
            face: 0,
            form: Some("shell.cut".into()),
            marks: vec!["mark.tool".into()],
            suppress_procedural: true,
            ..Default::default()
        };
        let cell = solid_cell("cell-42", 1 << 0, vec![cut_ov]);
        let resolved = resolve_face(&cell, 0, Some(&atmo));
        assert_eq!(resolved.form, Some("shell.cut"));
        assert_eq!(resolved.surface, Some("stone.limestone"));
        assert_eq!(resolved.marks, vec!["mark.tool"]);
        let text = resolved.describe_inspection().unwrap();
        assert!(text.contains("pale limestone"));
        assert!(text.contains("shallow tool nicks"));
        assert!(!text.contains("shallow folds"));
    }

    #[test]
    fn procedural_placement_is_deterministic_and_gravity_aware() {
        let rules = vec![DecorationRuleView {
            id: "floor_folds".into(),
            pattern: "relief.ribs".into(),
            on: FaceSelector::Support,
            coverage: DecorationCoverage::Dense,
            tone: None,
        }];
        let mut hits_standard = 0;
        let mut hits_zero_g = 0;
        for i in 0..50 {
            let key = format!("cell-{i}");
            let a = procedural_face_marks(&key, 5, Some([0, 0, -1]), &rules);
            let b = procedural_face_marks(&key, 5, Some([0, 0, -1]), &rules);
            assert_eq!(a, b);
            hits_standard += a.len();
            hits_zero_g += procedural_face_marks(&key, 5, Some([0, 0, 0]), &rules).len();
        }
        assert!(hits_standard > 20);
        assert_eq!(hits_zero_g, 0);
    }

    #[test]
    fn describe_area_look_uses_each_cells_own_style_and_keeps_unstyled_cells_unstyled() {
        let near = AtmosphereView {
            surface: Some("wood".into()),
            gravity: Some([0, 0, -1]),
            decorations: vec![DecorationRuleView {
                id: "near_ribs".into(),
                pattern: "relief.ribs".into(),
                on: FaceSelector::Lateral,
                coverage: DecorationCoverage::Dense,
                tone: None,
            }],
            ..Default::default()
        };
        let far = AtmosphereView {
            surface: Some("stone.basalt".into()),
            gravity: Some([0, 0, -1]),
            decorations: vec![DecorationRuleView {
                id: "far_tools".into(),
                pattern: "mark.tool".into(),
                on: FaceSelector::Lateral,
                coverage: DecorationCoverage::Dense,
                tone: None,
            }],
            ..Default::default()
        };
        let styles = vec![near.clone(), far];
        // A cell in the far room (style = Some(1)) and an unstyled cave cell (style = None).
        let mut far_cells: Vec<CellView> = (0..12)
            .map(|i| {
                let mut c = solid_cell(&format!("far-{i}"), 1 << 0, vec![]);
                c.style = Some(1);
                c
            })
            .collect();
        let unstyled = solid_cell("unstyled-0", 1 << 0, vec![]);
        far_cells.push(unstyled);

        let mut observation = crate::test_support::observation();
        observation.atmosphere = Some(near);
        observation.cell_styles = styles;
        observation.visible_cells = far_cells;
        let look = describe_area_look(
            observation.atmosphere.as_ref(),
            &observation.visible_cells,
            |cell, face| observation.face_atmosphere(cell, face),
        )
        .unwrap();
        // Near room's ribs must NOT be reported on far-room or unstyled walls.
        assert!(
            !look.contains("shallow folds"),
            "unexpected near-room mark: {look}"
        );
        // Far room's tool marks SHOULD be reported.
        assert!(
            look.contains("shallow tool nicks"),
            "expected far-room mark: {look}"
        );
    }

    #[test]
    fn resolve_face_into_reuses_buffer_and_matches_resolve_face() {
        let atmo = AtmosphereView {
            form: Some("shell.sculpted".into()),
            surface: Some("stone.limestone".into()),
            finish: Some("finish.damp".into()),
            gravity: Some([0, 0, -1]),
            decorations: vec![DecorationRuleView {
                id: "wall_folds".into(),
                pattern: "relief.ribs".into(),
                on: FaceSelector::Lateral,
                coverage: DecorationCoverage::Dense,
                tone: None,
            }],
            ..Default::default()
        };
        let cell_a = solid_cell("cell-1", 1 << 0, vec![]);
        let cell_b = solid_cell(
            "cell-2",
            1 << 0,
            vec![FaceOverrideView {
                face: 0,
                form: Some("shell.cut".into()),
                marks: vec!["mark.tool".into()],
                suppress_procedural: true,
                ..Default::default()
            }],
        );
        let mut scratch = Vec::new();
        for cell in [&cell_a, &cell_b, &cell_a] {
            let expected = resolve_face(cell, 0, Some(&atmo));
            let (form, surface, finish, tone, overridden) =
                resolve_face_into(cell, 0, Some(&atmo), &mut scratch);
            assert_eq!(form, expected.form);
            assert_eq!(surface, expected.surface);
            assert_eq!(finish, expected.finish);
            assert_eq!(tone, expected.tone);
            assert_eq!(overridden, expected.overridden);
            assert_eq!(scratch, expected.marks);
        }
    }
}
