//! A glimpse never enters the walking surface, target lookup or map memory.
use super::*;

// Broken courses of stone and a faceless figure. The public name of a glimpse
// is not a model, a target, or evidence that a particular creature is present.
const WALL: [&str; 12] = [
    "            ",
    "  +--  -+   ",
    " .   .    . ",
    " .   -    . ",
    "  --  -- -  ",
    "   .   .    ",
    " . -   .  . ",
    " -  ---  -- ",
    "     .      ",
    "   . .  .   ",
    "   -  --    ",
    "            ",
];
const FIGURE: [&str; 12] = [
    "     --     ",
    "    +..-    ",
    "   -....-   ",
    "   ......   ",
    "    ....    ",
    "   -....-   ",
    "  +......-  ",
    "  ........  ",
    "  . .... .  ",
    "    .  .    ",
    "       .    ",
    "            ",
];

fn trace(c: &mut Canvas, r: Rect, pixels: &[&str; 12], beat: u8) {
    for (row, line) in pixels.iter().enumerate() {
        for (col, dot) in line.bytes().enumerate() {
            if dot == b' ' {
                continue;
            }
            let x = col as i32 * r.w / 12;
            let y = row as i32 * r.h / 12;
            let w = (col as i32 + 1) * r.w / 12 - x;
            let h = (row as i32 + 1) * r.h / 12 - y;
            let block = Rect::new(r.x + x, r.y + y, w, h);
            match dot {
                b'+' => c.fill(block, 0x739eb5),
                b'-' => c.tint(block, 0x81bcda, [96, 116, 132, 112][usize::from(beat % 4)]),
                _ => c.tint(block, 0x89c5e4, 56),
            }
        }
    }
}

pub(super) fn draw(board: &Board, v: &View, c: &mut Canvas, lens: Lens, beat: u8) {
    let xy = |p: Position| (p.x, p.y);
    let mut occupied: BTreeSet<_> = v
        .actors
        .iter()
        .map(|a| xy(a.position))
        .chain(v.items.iter().map(|i| xy(i.position)))
        .collect();
    occupied.insert(xy(v.feet));
    if let Some(at) = v.hud.goal_position {
        occupied.insert(xy(at));
    }
    let bounds = Rect::new(0, 0, c.w, c.h).inset(-lens.size);
    for layer in &v.echoes {
        let figures = layer.actors.iter().map(|a| (a.position, true));
        let walls = layer
            .cells
            .iter()
            .filter(|cell| cell.wall)
            .map(|cell| (cell.position, false));
        for (at, figure) in figures.chain(walls) {
            if at.z != v.feet.z || !bounds.has(lens.pixel(at)) || v.object_models.contains_key(&at)
            {
                continue;
            }
            // Never place a figure on actionable ground. A wall may leave
            // a faint trace over bare ground where one can still walk.
            if board.columns.get(&xy(at)).is_some_and(|col| {
                figure
                    || !col.seen
                    || !col.lit
                    || col.wall
                    || col.door.is_some()
                    || col.up
                    || col.down
                    || col.trap
                    || col.relief.cover()
            }) || !occupied.insert(xy(at))
            {
                continue;
            }
            let (x, y) = lens.pixel(at);
            let s = lens.size;
            trace(
                c,
                Rect::new(x - s / 2, y - s / 2, s, s),
                if figure { &FIGURE } else { &WALL },
                beat,
            );
        }
    }
}
