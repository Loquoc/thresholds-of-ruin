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
    ("stone", "stone"),
    ("earth.clay", "clay"),
    ("earth.sand", "packed sand"),
    ("earth", "earth"),
    ("wood", "wood"),
    ("metal", "dull metal"),
    ("plaster", "plaster"),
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
    ("relief.incised", "incised lines"),
    ("relief", "carved relief"),
    ("mark.band", "thin mineral banding"),
    ("mark.stain", "mineral staining"),
    ("mark.wear", "worn patches"),
    ("mark.tool", "shallow tool nicks"),
    ("mark", "surface markings"),
    ("cover.scatter", "scattered grit"),
    ("cover.growth", "clinging moss"),
    ("cover", "surface cover"),
    ("formation.crystal", "crystal clusters"),
    ("formation.spire", "stone spires"),
    ("formation.rubble", "loose rubble"),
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

/// Deterministically select procedural decoration rules that apply to `face`
/// (`0..6`, observer frame) on a solid cell with `cell_key`.
pub fn procedural_face_marks<'a>(
    cell_key: &str,
    face: u8,
    gravity: Option<[i8; 3]>,
    rules: &'a [DecorationRuleView],
) -> Vec<&'a DecorationRuleView> {
    let Some(normal) = face_normal(face) else {
        return Vec::new();
    };
    rules
        .iter()
        .filter(|rule| {
            rule.on.matches_face(normal, gravity)
                && (procedural_hash(cell_key, face, &rule.id) % 100)
                    < coverage_threshold(rule.coverage)
        })
        .collect()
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

    let mut marks = Vec::new();
    let suppress = ov.is_some_and(|o| o.suppress_procedural);
    if !suppress {
        if let Some(atmo) = atmosphere {
            for rule in procedural_face_marks(&cell.key, face, atmo.gravity, &atmo.decorations) {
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

    ResolvedFace {
        face,
        form,
        surface,
        finish,
        tone,
        marks,
        overridden: ov.is_some(),
    }
}

/// Summarize an area's atmosphere and observed face marks for `look` / entry narration.
///
/// The area description itself uses `atmosphere` (the observer's current room),
/// while each visible wall face resolves its decorations against that cell's
/// own disclosed style in `cell_styles` (leaving unstyled cells unstyled when
/// `cell_styles` is non-empty).
pub fn describe_area_look(
    atmosphere: &AtmosphereView,
    cell_styles: &[AtmosphereView],
    cells: &[CellView],
) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(surface) = atmosphere.surface.as_deref() {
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
        if !cell.wall || cell.visible_faces == 0 {
            continue;
        }
        let cell_atmo = if let Some(idx) = cell.style {
            cell_styles.get(idx as usize)
        } else if cell_styles.is_empty() {
            Some(atmosphere)
        } else {
            None
        };
        for face in 0..6u8 {
            if cell.visible_faces & (1u8 << face) == 0 {
                continue;
            }
            let resolved = resolve_face(cell, face, cell_atmo);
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
    if let Some(effect) = atmosphere.effect.as_deref().and_then(describe_effect) {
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

        let look = describe_area_look(&near, &styles, &far_cells).unwrap();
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
}
