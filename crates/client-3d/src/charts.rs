//! Chart text and numbered choices for the 3D frontend.
use tor_client_common::Connection;

pub(super) type Presentation = Vec<String>;

pub(super) fn project(connection: &Connection) -> Presentation {
    let state = &connection.state;
    let mut lines = Vec::new();
    if connection.charts.selected().is_none() {
        for (index, summary) in state.state().observation.charts.iter().enumerate().take(10) {
            lines.push(format!(
                "{} {}",
                (index + 1) % 10,
                tor_client_common::charts::kind_label(summary.kind)
            ));
        }
        if lines.is_empty() {
            lines.push("No detection charts have been disclosed.".into());
        }
    }
    lines.extend(connection.charts.lines(state));
    lines
}
