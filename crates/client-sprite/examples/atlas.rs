//! Review art at an integral scale, independently of a live session.
//! A gallery contains the whole cosmetic vocabulary and is never a play menu.
use std::path::PathBuf;
use tor_sprite::{
    art::Tile,
    canvas::{Canvas, Rect, GOLD, INK, LIGHT},
    cast, icons, terrain,
};

fn main() -> Result<(), tor_sprite::Error> {
    let dest = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("Pass an output directory")?,
    );
    std::fs::create_dir_all(&dest)?;
    for (title, name, rows) in [
        ("The menagerie", "cast", cast::gallery()),
        (
            "Creature fall in progress",
            "fall-mid",
            cast::death_gallery(3),
        ),
        ("Settled creature poses", "fallen", cast::death_gallery(6)),
        ("Relics and equipment", "items", icons::gallery()),
        ("Walls and floors", "terrain", terrain::gallery()),
    ] {
        let w = 1280;
        let h = 110 + rows.len().div_ceil(8) as i32 * 124;
        let mut c = Canvas::new(w, h);
        c.centered(w / 2, 38, title, 36, LIGHT, w);
        c.rule(70, 72, w - 140, GOLD);
        for (idx, (label, t)) in rows.iter().enumerate() {
            let x = 32 + (idx % 8) as i32 * 152;
            let y = 92 + (idx / 8) as i32 * 124;
            c.panel(Rect::new(x, y, 146, 116), 0x37495e, 0x162235);
            c.tile(t, Rect::new(x + 41, y + 13, 64, 64));
            c.centered(x + 73, y + 93, label, 18, LIGHT, 136)
        }
        c.save(&dest.join(format!("{name}.png")))?;
    }
    let mut c = Canvas::new(192, 192);
    c.pixels.fill(INK);
    c.panel(Rect::new(2, 2, 188, 188), GOLD, 0x142f3f);
    let hero: Tile = cast::gallery().remove(0).1;
    c.tile(&hero, Rect::new(0, 0, 192, 192));
    c.save(&dest.join("delver.png"))?;
    Ok(())
}
