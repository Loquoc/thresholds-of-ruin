//! Draw only aligned, disclosed mapping marks. Unknown cells remain blank;
//! neither a shared chart coordinate nor a printed glyph is an action target.
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use tor_client_common::charts::ChartDisplay;
use tor_protocol::chart_pages::{
    ChartAlignment, ChartKind, ChartMark, ChartPlayerPosition, MappingMark,
};

const WIDTH: i128 = 64;
// Leave four viewport lines for the heading, legend and summary.
const HEIGHT: i128 = 36;
pub(crate) const VIEWPORT_LINES: usize = HEIGHT as usize + 4;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
enum Mark {
    // When multiple marks share a coordinate, never overwrite a wall
    // with a generic passage. Explicit features can refine either.
    Passage,
    Wall,
    Doorway,
    Stairs,
    Trap,
}
impl Mark {
    fn from_fact(fact: &MappingMark) -> Self {
        match fact {
            MappingMark::WallFace { .. } => Self::Wall,
            MappingMark::Passage => Self::Passage,
            MappingMark::Doorway | MappingMark::SecretDoor => Self::Doorway,
            MappingMark::Stairs => Self::Stairs,
            MappingMark::TrapPresence => Self::Trap,
        }
    }

    fn glyph(self) -> char {
        match self {
            Self::Wall => crate::map::WALL_GLYPH,
            Self::Passage => crate::map::FLOOR_GLYPH,
            Self::Doorway => crate::map::CLOSED_DOOR_GLYPH,
            // The captured mark doesn't encode the direction or open state.
            Self::Stairs => crate::map::DOWN_STAIRS_GLYPH,
            Self::Trap => crate::map::TRAP_GLYPH,
        }
    }
}

type Panel = (u64, i64);
type Tile = (i128, i128);
type Marks = BTreeMap<(usize, usize), Mark>;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
struct PageKey {
    panel: Panel,
    tile: Tile,
}

#[derive(Debug, Hash)]
struct Page {
    key: PageKey,
    marks: Marks,
}

/// Read-only UI preference: no chart cells, visibility or player position.
#[derive(Debug)]
pub(crate) struct MapSelection {
    sample: (u64, u64),
    key: PageKey,
}

#[derive(Debug)]
pub(crate) struct ChartMap {
    pages: Vec<Page>,
    player: Option<(PageKey, usize, usize)>,
    sample: (u64, u64),
}

impl ChartMap {
    pub(crate) fn from_display(display: &ChartDisplay) -> Option<Self> {
        if display.kind != ChartKind::Mapping {
            return None;
        }
        let mut map = Self::from_rows_with_player(
            &display.components,
            &display.rows,
            display.player.as_ref(),
        )?;
        // The server's query token changes with the observation revision.
        // Fingerprint newly validated glyphs only to restore a UI preference,
        // never to accept cached rows or derive the player's position.
        let mut drawing = DefaultHasher::new();
        map.pages.hash(&mut drawing);
        map.sample = (display.acquired_at, drawing.finish());
        Some(map)
    }

    pub(crate) fn selection(&self, page: usize) -> Option<MapSelection> {
        Some(MapSelection {
            sample: self.sample,
            key: self.pages.get(page)?.key,
        })
    }

    pub(crate) fn restore(&self, selection: &MapSelection) -> Option<usize> {
        if selection.sample != self.sample {
            return None;
        }
        self.pages
            .binary_search_by_key(&selection.key, |page| page.key)
            .ok()
    }

    #[cfg(test)]
    fn from_rows(
        components: &[tor_protocol::chart_pages::ChartComponent],
        rows: &[tor_protocol::chart_pages::ChartRow],
    ) -> Option<Self> {
        Self::from_rows_with_player(components, rows, None)
    }

    fn from_rows_with_player(
        components: &[tor_protocol::chart_pages::ChartComponent],
        rows: &[tor_protocol::chart_pages::ChartRow],
        player: Option<&ChartPlayerPosition>,
    ) -> Option<Self> {
        let aligned: BTreeSet<_> = components
            .iter()
            .filter(|component| component.alignment == ChartAlignment::Aligned)
            .map(|component| component.component)
            .collect();
        let points = || {
            rows.iter().filter_map(|row| {
                let [x, y, z] = row.position?;
                let ChartMark::Mapping { fact } = &row.mark else {
                    return None;
                };
                aligned.contains(&row.component).then_some((
                    (row.component, z),
                    i128::from(x),
                    i128::from(y),
                    fact,
                ))
            })
        };
        // An aligned component shares a horizontal frame across its heights.
        // Picking an origin per height would make the same shaft jump sideways.
        let mut origins = BTreeMap::<u64, [i128; 2]>::new();
        for ((component, _), x, y, _) in points() {
            let origin = origins.entry(component).or_insert([x, y]);
            origin[0] = origin[0].min(x);
            origin[1] = origin[1].min(y);
        }
        let mut pages = BTreeMap::<_, Marks>::new();
        // Store only occupied pages, even when disclosed coordinates are far
        // apart. Widen before subtracting two bounded wire coordinates.
        for (panel, x, y, fact) in points() {
            let [left, top] = origins[&panel.0];
            let dx = x - left;
            let dy = y - top;
            let key = PageKey {
                panel,
                tile: (dy / HEIGHT, dx / WIDTH),
            };
            let marks = pages.entry(key).or_default();
            let mark = Mark::from_fact(fact);
            marks
                .entry(((dy % HEIGHT) as usize, (dx % WIDTH) as usize))
                .and_modify(|current| *current = (*current).max(mark))
                .or_insert(mark);
        }
        let player = player.and_then(|player| {
            let [x, y, z] = player.position;
            let [left, top] = *origins.get(&player.component)?;
            let dx = i128::from(x) - left;
            let dy = i128::from(y) - top;
            if dx < 0 || dy < 0 {
                return None;
            }
            let key = PageKey {
                panel: (player.component, z),
                tile: (dy / HEIGHT, dx / WIDTH),
            };
            pages
                .contains_key(&key)
                .then_some((key, (dy % HEIGHT) as usize, (dx % WIDTH) as usize))
        });
        (!pages.is_empty()).then(|| Self {
            player,
            pages: pages
                .into_iter()
                .map(|(key, marks)| Page { key, marks })
                .collect(),
            sample: Default::default(),
        })
    }

    pub(crate) fn len(&self) -> usize {
        self.pages.len()
    }

    /// Keep the same tile at the next disclosed height, or use the nearest
    /// occupied tile in that height. Never cross to another component.
    pub(crate) fn step_height(&self, index: usize, higher: bool) -> usize {
        let PageKey { panel, tile } = self.pages[index].key;
        let adjacent = if higher {
            Some(self.pages.partition_point(|page| page.key.panel <= panel))
        } else {
            self.pages
                .partition_point(|page| page.key.panel < panel)
                .checked_sub(1)
        };
        let Some(target) = adjacent
            .and_then(|i| self.pages.get(i))
            .map(|page| page.key.panel)
        else {
            return index;
        };
        if target.0 != panel.0 {
            return index;
        }
        let start = self.pages.partition_point(|page| page.key.panel < target);
        let end = self.pages.partition_point(|page| page.key.panel <= target);
        (start..end)
            .min_by_key(|&i| {
                let candidate = self.pages[i].key.tile;
                tile.0.abs_diff(candidate.0) + tile.1.abs_diff(candidate.1)
            })
            .unwrap_or(index)
    }

    /// A new panel starts at its own lowest mapped height without aligning it
    /// to the old panel. Matching numbers do not imply any spatial relationship.
    pub(crate) fn step_component(&self, index: usize, forward: bool) -> usize {
        let component = self.pages[index].key.panel.0;
        if forward {
            let next = self
                .pages
                .partition_point(|page| page.key.panel.0 <= component);
            return if next < self.pages.len() { next } else { index };
        }
        let first = self
            .pages
            .partition_point(|page| page.key.panel.0 < component);
        first.checked_sub(1).map_or(index, |previous| {
            let previous = self.pages[previous].key.panel.0;
            self.pages
                .partition_point(|page| page.key.panel.0 < previous)
        })
    }

    pub(crate) fn lines(&self, index: usize) -> Vec<String> {
        let index = index.min(self.pages.len() - 1);
        let page = &self.pages[index];
        let (component, z) = page.key.panel;
        let mut lines = vec![
            format!(
                "Saved map {}/{} | Panel {} | Height {z}",
                index + 1,
                self.len(),
                component.saturating_add(1)
            ),
            "Left/Right: view | </>: height | Shift+Left/Right: panel".into(),
            " # wall  . passage  + doorway  > stairs  ^ trap  (blank = unknown)".into(),
        ];
        let player = self.player.filter(|(key, ..)| *key == page.key);
        if player.is_some() {
            lines[2].push_str("  @ your known location");
        }
        let height = page
            .marks
            .keys()
            .next_back()
            .map_or(0, |(row, _)| row + 1)
            .max(player.map_or(0, |(_, row, _)| row + 1));
        let mut grid = vec![vec![' '; WIDTH as usize]; height];
        for (&(row, col), mark) in &page.marks {
            grid[row][col] = mark.glyph();
        }
        if let Some((_, row, col)) = player {
            grid[row][col] = '@';
        }
        lines.extend(grid.iter().map(|row| row.iter().collect::<String>()));
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tor_protocol::chart_pages::{ChartComponent, ChartRow};

    fn component(component: u64, alignment: ChartAlignment) -> ChartComponent {
        ChartComponent {
            component,
            alignment,
        }
    }

    fn row(component: u64, position: Option<[i64; 3]>, fact: MappingMark) -> ChartRow {
        ChartRow {
            component,
            position,
            mark: ChartMark::Mapping { fact },
        }
    }

    #[test]
    fn only_known_marks_appear_and_panels_or_heights_never_join() {
        let components = [
            component(0, ChartAlignment::Aligned),
            component(1, ChartAlignment::Aligned),
            component(2, ChartAlignment::Inconsistent),
        ];
        let rows = [
            row(
                0,
                Some([-4, -6, 0]),
                MappingMark::WallFace {
                    normal: Some([1, 0, 0]),
                },
            ),
            row(0, Some([-4, -6, 0]), MappingMark::Passage),
            row(0, Some([-3, -6, 0]), MappingMark::Passage),
            row(0, Some([-1, -6, 0]), MappingMark::Doorway),
            row(0, Some([0, -6, 0]), MappingMark::Passage),
            row(0, Some([0, -6, 0]), MappingMark::Stairs),
            row(0, Some([0, -6, 2]), MappingMark::TrapPresence),
            row(1, Some([-4, -6, 0]), MappingMark::SecretDoor),
            row(2, None, MappingMark::Stairs),
        ];
        let map = ChartMap::from_rows(&components, &rows).unwrap();
        assert_eq!(map.len(), 3);
        let first = map.lines(0);
        assert!(first[0].ends_with("Panel 1 | Height 0"));
        assert_eq!(first[3].trim_end(), "#. +>");
        let higher = map.lines(1);
        assert!(higher[0].ends_with("Panel 1 | Height 2"));
        assert_eq!(higher[3].trim_end(), "    ^");
        let separate = map.lines(2);
        assert!(separate[0].ends_with("Panel 2 | Height 0"));
        assert_eq!(separate[3].trim_end(), "+");
        assert!(first[3..].iter().all(|line| !line.contains('@')));
    }

    #[test]
    fn direct_navigation_skips_tiles_and_preserves_unknown_panel_relationships() {
        let components = [
            component(0, ChartAlignment::Aligned),
            component(1, ChartAlignment::Aligned),
        ];
        let rows = [
            row(0, Some([0, 0, 0]), MappingMark::Passage),
            row(0, Some([WIDTH as i64, 0, 0]), MappingMark::Passage),
            row(0, Some([0, 0, 2]), MappingMark::Stairs),
            row(1, Some([0, 0, -7]), MappingMark::Passage),
            row(1, Some([0, 0, 2]), MappingMark::Doorway),
        ];
        let map = ChartMap::from_rows(&components, &rows).unwrap();
        assert_eq!(map.len(), 5);
        assert_eq!(map.step_height(1, true), 2);
        assert_eq!(map.step_height(2, false), 0);
        assert_eq!(map.step_height(2, true), 2);
        assert_eq!(map.step_height(3, false), 3);
        assert_eq!(map.step_component(2, true), 3);
        assert_eq!(map.step_component(4, false), 0);
        assert_eq!(map.step_component(4, true), 4);
    }

    #[test]
    fn changing_height_keeps_the_same_part_of_an_aligned_map() {
        let components = [component(0, ChartAlignment::Aligned)];
        let east = WIDTH as i64 + 4;
        let rows = [
            row(0, Some([0, 0, 0]), MappingMark::Passage),
            row(0, Some([east, 0, 0]), MappingMark::Stairs),
            row(0, Some([0, 0, 2]), MappingMark::Passage),
            row(0, Some([east, 0, 2]), MappingMark::TrapPresence),
            row(0, Some([0, 0, 4]), MappingMark::Doorway),
        ];
        let map = ChartMap::from_rows(&components, &rows).unwrap();
        let upper_east = map.step_height(1, true);
        assert_eq!(map.lines(upper_east)[3].trim_end(), "    ^");
        assert_eq!(map.step_height(upper_east, false), 1);
        let sparse_upper = map.step_height(upper_east, true);
        assert_eq!(map.lines(sparse_upper)[3].trim_end(), "+");
    }

    #[test]
    fn a_typical_room_and_its_perimeter_fit_in_one_view() {
        let components = [component(0, ChartAlignment::Aligned)];
        let rows = (0..34)
            .flat_map(|y| (0..34).map(move |x| (x, y)))
            .filter(|&(x, y)| x == 0 || x == 33 || y == 0 || y == 33)
            .map(|(x, y)| {
                row(
                    0,
                    Some([x, y, 0]),
                    MappingMark::WallFace {
                        normal: Some([0, 1, 0]),
                    },
                )
            })
            .collect::<Vec<_>>();
        let map = ChartMap::from_rows(&components, &rows).unwrap();
        assert_eq!(
            map.len(),
            1,
            "a room should not require scrolling between strips"
        );
        let lines = map.lines(0);
        assert_eq!(lines.len(), 3 + 34);
        assert!(lines.len() < VIEWPORT_LINES);
        assert_eq!(lines[3].trim_end(), "#".repeat(34));
        assert_eq!(lines[4].trim_end(), format!("#{}#", " ".repeat(32)));
        assert_eq!(lines[36].trim_end(), "#".repeat(34));
    }

    #[test]
    fn widely_separated_marks_do_not_allocate_a_bounding_rectangle() {
        let components = [component(0, ChartAlignment::Aligned)];
        let rows = [
            row(0, Some([i64::MIN, i64::MIN, 0]), MappingMark::Stairs),
            row(0, Some([i64::MAX, i64::MAX, 0]), MappingMark::Doorway),
        ];
        let map = ChartMap::from_rows(&components, &rows).unwrap();
        assert_eq!(map.len(), 2);
        for index in 0..map.len() {
            let lines = map.lines(index);
            assert!(lines.len() <= 3 + HEIGHT as usize);
            assert!(lines[3..].iter().all(|line| line.len() == WIDTH as usize));
        }
    }

    #[test]
    fn unaligned_charts_fall_back_to_the_disclosed_text() {
        let components = [component(0, ChartAlignment::Inconsistent)];
        let rows = [row(0, None, MappingMark::TrapPresence)];
        assert!(ChartMap::from_rows(&components, &rows).is_none());
    }
}

#[cfg(test)]
mod marker_tests {
    use super::*;
    use tor_protocol::chart_pages::{ChartComponent, ChartRow};

    #[test]
    fn player_marker_uses_the_shared_origin_and_only_overlays_an_existing_tile() {
        let components = [ChartComponent {
            component: 0,
            alignment: ChartAlignment::Aligned,
        }];
        let row = |x, y, z| ChartRow {
            component: 0,
            position: Some([x, y, z]),
            mark: ChartMark::Mapping {
                fact: MappingMark::Passage,
            },
        };
        let rows = [row(-70, -40, 0), row(-6, -4, 1)];
        let view = |position: Option<[i64; 3]>| {
            ChartMap::from_rows_with_player(
                &components,
                &rows,
                position
                    .as_ref()
                    .map(|position| ChartPlayerPosition {
                        component: 0,
                        position: *position,
                    })
                    .as_ref(),
            )
            .unwrap()
        };
        let absent = view(None);
        let placed = view(Some([-6, -4, 1]));
        assert_eq!(absent.len(), 2);
        assert_eq!(placed.len(), 2);
        assert!(!placed.lines(0).join("\n").contains('@'));
        assert_eq!(placed.lines(1)[3].chars().next(), Some('@'));
        assert_eq!(absent.lines(1)[3].chars().next(), Some('.'));
        assert_eq!(placed.restore(&absent.selection(1).unwrap()), Some(1));
        for outside in [[-71, -4, 1], [-6, -41, 1], [-7, -4, 1], [-6, -4, 2]] {
            assert_eq!(view(Some(outside)).lines(1), absent.lines(1));
        }
    }
}
