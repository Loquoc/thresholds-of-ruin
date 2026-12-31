//! A magical survey is an illustration, never an ordinary board. Only the
//! validated, complete sample can supply its symbols. Neither a component
//! identifier nor an actor or item handle reaches hit testing here.
use std::collections::BTreeMap;
use tor_client_3d_model::CreatureModel;
use tor_client_common::{charts::ChartDisplay, Connection, Palette};
use tor_protocol::{chart_pages::*, ReplyContext};

pub type Presentation = Option<std::sync::Arc<Reading>>;

#[derive(Clone, PartialEq, Eq)]
pub struct Reading {
    pub shown: ReplyContext,
    pub kind: ChartKind,
    pub caption: &'static str,
    pub layers: Vec<Layer>,
    pub count: usize,
}

#[derive(Clone, PartialEq, Eq, Default)]
pub struct Layer {
    pub player: Option<[i64; 2]>,
    pub points: Vec<([i64; 2], usize)>,
    pub labels: Vec<Label>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Label {
    pub name: String,
    pub creature: Option<CreatureModel>,
    pub color: u32,
    pub count: usize,
}

impl Label {
    fn new(mark: &ChartMark, palette: &Palette) -> Self {
        let mut creature = None;
        let (name, color) = match mark {
            ChartMark::Monster { name, asset } => {
                creature = Some(tor_client_3d_model::creature_model(
                    palette,
                    asset.as_deref(),
                ));
                (
                    if name.is_empty() {
                        "Creature"
                    } else {
                        name.as_str()
                    },
                    0xf78571,
                )
            }
            ChartMark::Food => ("Food", 0x9ee389),
            ChartMark::Magic => ("Magic", 0xc89afa),
            ChartMark::Mapping { fact } => match fact {
                MappingMark::WallFace { .. } => ("Wall", 0x8596ad),
                MappingMark::Passage => ("Passage", 0x79cfc5),
                MappingMark::Doorway => ("Door", 0xf0a45c),
                MappingMark::SecretDoor => ("Secret door", 0xca8ff1),
                MappingMark::Stairs => ("Stairs", 0xf5de84),
                MappingMark::TrapPresence => ("Trap", 0xff7469),
            },
        };
        Self {
            name: crate::game::capital(name),
            creature,
            color,
            count: 0,
        }
    }
}

// Keep layers and unplaced signs separate even if their numbers happen to
// coincide. Numbering for players is local to the illustration.
fn layers(
    rows: &[ChartRow],
    player: Option<&ChartPlayerPosition>,
    palette: &Palette,
) -> Vec<Layer> {
    let mut groups = BTreeMap::new();
    for row in rows {
        let (layer, indices) = groups
            .entry((row.component, row.position.map(|pos| pos[2])))
            .or_insert_with(|| (Layer::default(), BTreeMap::new()));
        // Different wall normals draw the very same symbol in this view.
        // Share its legend row while retaining every sample on the map.
        let symbol = match &row.mark {
            ChartMark::Mapping {
                fact: MappingMark::WallFace { .. },
            } => &ChartMark::Mapping {
                fact: MappingMark::WallFace { normal: None },
            },
            other => other,
        };
        let i = *indices.entry(symbol).or_insert_with(|| {
            layer.labels.push(Label::new(&row.mark, palette));
            layer.labels.len() - 1
        });
        layer.labels[i].count += 1;
        if let Some([x, y, _]) = row.position {
            layer.points.push(([x, y], i));
        }
    }
    let here = player.map(|p| (p.component, Some(p.position[2])));
    if let (Some(p), Some(key)) = (player, here) {
        if let Some((layer, _)) = groups.get_mut(&key) {
            layer.player = Some([p.position[0], p.position[1]]);
        }
    }
    let mut result: Vec<_> = groups.into_values().map(|(layer, _)| layer).collect();
    // Lead with the layer containing the character if the sample locates them.
    if let Some(i) = result.iter().position(|layer| layer.player.is_some()) {
        result.rotate_left(i);
    }
    result
}

fn caption(
    summary: Option<&ChartSummary>,
    display: Option<&ChartDisplay>,
    loading: bool,
) -> &'static str {
    if loading {
        return "Tracing the signs…";
    }
    let Some(info) = summary else {
        return "That reading has faded.";
    };
    if display.is_none() {
        return match info.status {
            ChartStatus::Inactive => "This sense is inactive.",
            ChartStatus::Empty => "Nothing was detected.",
            _ => "This reading is unavailable.",
        };
    }
    if info
        .latest_attempt
        .as_ref()
        .is_some_and(|a| a.status == ChartAttemptStatus::Empty)
    {
        return "Earlier reading. The latest search found nothing.";
    }
    match info.mode {
        ChartMode::Live => "Current reading",
        ChartMode::Historical => "Earlier reading. Things may have moved.",
    }
}

pub fn project(connection: &Connection) -> Presentation {
    let pages = &connection.charts;
    let kind = pages.selected()?;
    let info = connection
        .state
        .state()
        .observation
        .charts
        .iter()
        .find(|s| s.kind == kind);
    let display = pages.display().filter(|d| d.kind == kind);
    Some(std::sync::Arc::new(Reading {
        shown: connection.state.reply_context(),
        kind,
        caption: caption(info, display, pages.loading()),
        count: display.map_or(0, |d| d.rows.len()),
        layers: display.map_or_else(Vec::new, |d| {
            layers(&d.rows, d.player.as_ref(), &connection.palette)
        }),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinct_places_altitudes_and_unplaced_marks_never_merge() {
        let food = |component, position| ChartRow {
            component,
            position,
            mark: ChartMark::Food,
        };
        let rows = [
            food(6, Some([1, 2, 0])),
            food(6, Some([1, 2, 2])),
            food(20, Some([1, 2, 0])),
            food(20, Some([1, 2, 0])),
            food(20, None),
        ];
        let player = ChartPlayerPosition {
            component: 20,
            position: [2, 2, 0],
        };
        let result = layers(&rows, Some(&player), &Palette::default());
        assert_eq!(result.len(), 4);
        assert_eq!(result[0].player, Some([2, 2]));
        assert_eq!(result[0].labels[0].count, 2);
        assert_eq!(result[0].points.len(), 2);
        assert_eq!(result.iter().filter(|l| l.points.is_empty()).count(), 1);
        assert!(result.iter().skip(1).all(|l| l.player.is_none()));
    }
    #[test]
    fn a_legend_groups_identical_wall_symbols_without_losing_their_locations() {
        let rows: Vec<_> = [Some([1, 0, 0]), Some([0, -1, 0]), Some([-1, 0, 0]), None]
            .into_iter()
            .enumerate()
            .map(|(n, normal)| ChartRow {
                component: 3,
                position: Some([n as i64, 4, 0]),
                mark: ChartMark::Mapping {
                    fact: MappingMark::WallFace { normal },
                },
            })
            .collect();
        let result = layers(&rows, None, &Palette::default());
        assert_eq!(result[0].labels.len(), 1);
        assert_eq!(result[0].labels[0].name, "Wall");
        assert_eq!(result[0].labels[0].count, 4);
        assert_eq!(
            result[0].points,
            [([0, 4], 0), ([1, 4], 0), ([2, 4], 0), ([3, 4], 0)]
        );
    }

    #[test]
    fn creature_symbols_do_not_reveal_the_asset_key() {
        let mark = ChartMark::Monster {
            name: "moon moth".into(),
            asset: Some("hidden.asset".into()),
        };
        let label = Label::new(&mark, &Palette::default());
        assert_eq!(label.name, "Moon moth");
        assert!(label.creature.is_some());
    }
}
