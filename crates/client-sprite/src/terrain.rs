//! Small, opaque ground sprites and transparent travel landmarks.
//! Cosmetic variations follow a disclosed cell through camera movement.
//! Nothing in the artwork establishes passability or an interaction.
mod brush;
mod contact;
mod landmarks;
mod marks;
mod masonry;
mod stone;
#[cfg(test)]
mod tests;

use crate::art::Tile;
use brush::{blend, hash, tint};
pub use landmarks::{door, stairs};
use stone::Stone;
use tor_client_3d_model::View;
use tor_client_common::atmosphere::resolve_face;
use tor_protocol::{AtmosphereView, CellView, TokenMatch, VocabularyAxis};

#[derive(Clone, Copy)]
struct Site {
    seed: u32,
    wall: bool,
    neighbors: u8,
    frame: u8,
}

fn projected_faces(cell: &CellView, wall: bool) -> impl Iterator<Item = u8> + '_ {
    let faces: &[u8] = if wall { &[3, 0, 1, 2, 5] } else { &[5] };
    faces
        .iter()
        .copied()
        .filter(|f| cell.wall && cell.visible_faces & (1 << f) != 0)
}

pub(crate) struct Appearance<'a> {
    pub area: Option<&'a AtmosphereView>,
    pub surface: Option<&'a str>,
    pub details: Vec<&'static str>,
}

/// Inspect the same lit face as ground(), including any exposed side wedges.
/// A supporting solid contributes only its top face to the projected floor.
pub(crate) fn appearance<'a>(
    v: &'a View,
    cell: &'a CellView,
    wall: bool,
) -> Option<Appearance<'a>> {
    if !cell.lit {
        return None;
    }
    let mut faces = projected_faces(cell, wall);
    let main = faces.next();
    let area = match main {
        Some(face) => v.face_atmosphere(cell, face),
        None => v.cell_atmosphere(cell),
    };
    let mut surface = area.and_then(|a| a.surface.as_deref());
    let mut details = Vec::new();
    for face in main.into_iter().chain(faces.filter(|&f| f < 4)) {
        let resolved = resolve_face(cell, face, v.face_atmosphere(cell, face));
        if Some(face) == main {
            surface = resolved.surface;
        }
        for mark in resolved.marks {
            let phrase = tor_client_common::atmosphere::describe_mark(mark);
            if !details.contains(&phrase) {
                details.push(phrase);
            }
        }
    }
    Some(Appearance {
        area,
        surface,
        details,
    })
}

/// Current surface for one projected column. Use the supporting solid for a
/// floor when disclosed. Mask bits indicate walls to the N, E, S, W respectively.
pub fn ground(view: &View, cell: &CellView, wall: bool, wall_neighbors: u8, frame: u8) -> Tile {
    if !cell.lit {
        return remembered(wall, wall_neighbors);
    }
    let seed = cell.key.bytes().fold(0x811c9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x01000193)
    });
    let site = Site {
        seed: hash(seed),
        wall,
        neighbors: wall_neighbors,
        frame: frame % 4,
    };
    let mut shown = projected_faces(cell, wall);
    let Some(main) = shown.next() else {
        // An open cell has an area appearance, never a hidden floor's marks.
        let area = view.cell_atmosphere(cell);
        return paint(site, area, None, &cell.material);
    };
    let area = view.face_atmosphere(cell, main);
    let resolved = resolve_face(cell, main, area);
    let mut tile = paint(site, area, Some(&resolved), &cell.material);

    // A dividing wall may face two different rooms. Leave a wedge of each
    // additional exposed style visible on its own side of the top-down tile.
    for other in shown.filter(|&f| f < 4) {
        let side_area = view.face_atmosphere(cell, other);
        let side_face = resolve_face(cell, other, side_area);
        if !resolved.overridden && !side_face.overridden && resolved.marks == side_face.marks {
            continue;
        }
        let side = paint(site, side_area, Some(&side_face), &cell.material);
        for (i, pixel) in tile.0.iter_mut().enumerate() {
            let (x, y) = (i % 32, i / 32);
            let distance = [x, 31 - x, y, 31 - y];
            let d = distance[usize::from(other)];
            if d < distance[usize::from(main)]
                && (0..4).all(|s| cell.visible_faces & (1 << s) == 0 || d <= distance[s])
            {
                *pixel = side.0[i];
            }
        }
    }
    tile
}

/// Memory and body awareness have no current per-face details. The caller
/// handles dimming so objects and terrain receive the same lighting treatment.
pub fn remembered(wall: bool, wall_neighbors: u8) -> Tile {
    let mut tile = Tile::default();
    let d = Stone::Flagstone.dye();
    if wall {
        tile.0.fill(d.light);
        if wall_neighbors & 4 == 0 {
            brush::rect(&mut tile, 0, 16, 32, 16, d.shade);
            brush::span(&mut tile, 0, 15, 32, d.rim);
            brush::span(&mut tile, 0, 31, 32, d.ink);
        }
        masonry::edges(&mut tile, wall_neighbors, d);
    } else {
        tile.0.fill(d.mid);
        masonry::shadows(&mut tile, wall_neighbors);
    }
    tile
}

fn ancestor(axis: VocabularyAxis, token: &str) -> &str {
    match axis.classify(token) {
        TokenMatch::ChildOf(parent) => parent,
        _ => token,
    }
}

fn paint(
    site: Site,
    area: Option<&AtmosphereView>,
    face: Option<&tor_client_common::atmosphere::ResolvedFace<'_>>,
    material: &str,
) -> Tile {
    let surface = face
        .and_then(|f| f.surface)
        .or_else(|| area?.surface.as_deref())
        .unwrap_or(material);
    let form = face.and_then(|f| f.form).or_else(|| area?.form.as_deref());
    let tone = face
        .and_then(|f| f.tone)
        .or_else(|| area?.tone.as_deref())
        .map(|v| ancestor(VocabularyAxis::Tone, v));
    let finish = face
        .and_then(|f| f.finish)
        .or_else(|| area?.finish.as_deref())
        .map(|v| ancestor(VocabularyAxis::Finish, v));
    let effect = area
        .and_then(|a| a.effect.as_deref())
        .map(|v| ancestor(VocabularyAxis::Effect, v));
    let mut stone = Stone::resolve(surface, form);
    if matches!(surface, "stone" | "") && (tone == Some("grey") || effect == Some("effect.haze")) {
        stone = Stone::Mist;
    }
    let mut tile = match area.and_then(|a| a.mix.as_ref()) {
        Some(mix) => {
            let other = Stone::resolve(&mix.secondary_surface, mix.secondary_form.as_deref());
            contact::combine(site, stone, other, mix.weight, mix.style.as_deref())
        }
        None => masonry::draw(stone, site),
    };
    let dye = stone.dye();
    if let Some(face) = face {
        for mark in &face.marks {
            marks::draw(&mut tile, site, dye, mark);
        }
    }
    if let Some((wash, amount)) = match tone {
        Some("pale") => Some((0xffebbd, 12)),
        Some("charcoal") => Some((0x221c2b, 18)),
        Some("ochre" | "warm" | "rust") => Some((0xe48a46, 15)),
        Some("moss" | "green") => Some((0x55804d, 20)),
        Some("violet") => Some((0x8653d5, 18)),
        Some("frost" | "iron" | "slate") => Some((0x63a1bb, 14)),
        _ => None,
    } {
        tint(&mut tile, wash, amount);
    }
    let mut rng = brush::Dice(site.seed);
    match finish {
        Some("finish.damp") => {
            for _ in 0..4 {
                let (x, y) = (rng.n(28), 2 + rng.n(27));
                let col = blend(tile.0[(y * 32 + x) as usize], 0x87bdc9, 55);
                brush::span(&mut tile, x, y, 2 + rng.n(3), col);
            }
        }
        Some("finish.frosted") => tint(&mut tile, 0xbddfea, 22),
        Some("finish.worn") if site.seed % 4 == 1 => marks::draw(&mut tile, site, dye, "mark.wear"),
        Some("finish.painted") => tint(&mut tile, dye.accent, 27),
        _ => {}
    }
    match effect {
        Some("effect.haze") => tint(&mut tile, 0xbac6d5, 22),
        Some("effect.chill") => tint(&mut tile, 0x629ac1, 20),
        Some("effect.embers" | "effect.dust") if site.seed.is_multiple_of(5) => {
            let y = 7 + rng.n(20) - i32::from(site.frame);
            let x = 3 + rng.n(25);
            let color = if effect == Some("effect.embers") {
                0xf6a252
            } else {
                0xc5bfa5
            };
            if effect == Some("effect.embers") {
                brush::halo(&mut tile, x, y, color);
            }
            tile.put(x, y, color);
            tile.put(x, y + 1, blend(dye.shade, color, 80));
        }
        _ => {}
    }
    tile
}

/// Wall and floor samples for visual review, followed by material contacts.
pub fn gallery() -> Vec<(&'static str, Tile)> {
    use Stone::*;
    let mut samples = Vec::new();
    let site = Site {
        seed: 0xf72518,
        wall: true,
        neighbors: 10,
        frame: 1,
    };
    for (name, stone) in stone::SAMPLES {
        samples.push((*name, masonry::draw(*stone, site)));
        samples.push((
            *name,
            masonry::draw(
                *stone,
                Site {
                    wall: false,
                    neighbors: 1,
                    ..site
                },
            ),
        ));
    }
    for (name, a, b) in [
        ("Frosted basalt", Basalt, Ice),
        ("Crumbling court", Flagstone, Roots),
        ("Flooded sewer", Sewer, Watercourse),
        ("Crystal pocket", Mine, Geode),
        ("Buried pillars", Megalith, Earth),
        ("Volcanic dikes", Limestone, Basalt),
    ] {
        for wall in [true, false] {
            samples.push((
                name,
                contact::combine(Site { wall, ..site }, a, b, 43, None),
            ));
        }
    }
    samples
}
