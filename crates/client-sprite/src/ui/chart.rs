//! Read-only magical surveys have their own projection and no board lens.
use super::*;
use crate::charts::Layer;
use tor_client_common::charts::kind_label;
use tor_protocol::chart_pages::ChartKind;

impl Frame {
    pub(super) fn chart(&mut self, g: &mut Game, c: &mut Canvas, kind: ChartKind) {
        c.pixels.fill(INK);
        self.button(
            c,
            Rect::new(22, 18, 126, 54),
            Icon::Back,
            "Journal",
            Action::Back,
            false,
        );
        c.centered(c.w / 2, 35, kind_label(kind), 32, LIGHT, c.w - 335);
        let Some(reading) = g
            .reading
            .as_deref()
            .filter(|r| r.kind == kind && g.view.as_deref().is_some_and(|v| v.shown == r.shown))
        else {
            c.centered(
                c.w / 2,
                c.h / 2,
                if g.ready {
                    "No reading is available."
                } else {
                    "Tracing the signs…"
                },
                26,
                MUTED,
                c.w - 80,
            );
            return;
        };
        if reading.layers.is_empty() {
            c.centered(c.w / 2, c.h / 2, reading.caption, 26, MUTED, c.w - 80);
            return;
        }
        c.centered(c.w / 2, 68, reading.caption, 20, MUTED, c.w - 330);
        let details = Rect::new(c.w - 338, 94, 314, c.h - 186);
        let area = Rect::new(24, 94, details.x - 38, details.h);
        let rows = ((details.h - 82) / 54).max(1) as usize;
        let count: usize = reading
            .layers
            .iter()
            .map(|l| l.labels.len().div_ceil(rows))
            .sum();
        g.page_index = g.page_index.min(count.saturating_sub(1));
        let mut i = g.page_index;
        for (index, layer) in reading.layers.iter().enumerate() {
            let pages = layer.labels.len().div_ceil(rows);
            if i >= pages {
                i -= pages;
                continue;
            }
            draw_layer(c, area, layer, kind);
            c.panel(details, EDGE, 0x101c2b);
            let total = layer.labels.iter().map(|l| l.count).sum::<usize>();
            let noun = if total == 1 { "sign" } else { "signs" };
            c.line(
                details.x + 20,
                details.y + 33,
                &format!("Area {}   ·   {total} {noun}", index + 1),
                23,
                GOLD,
                details.w - 40,
            );
            c.rule(details.x + 16, details.y + 60, details.w - 32, EDGE);
            for (n, label) in layer.labels.iter().skip(i * rows).take(rows).enumerate() {
                let y = details.y + 95 + n as i32 * 54;
                c.diamond(details.x + 22, y, 6, label.color);
                let x = if let Some(model) = label.creature {
                    c.tile(
                        &crate::cast::sprite(model, false, 0),
                        Rect::new(details.x + 36, y - 21, 42, 42),
                    );
                    details.x + 85
                } else {
                    details.x + 40
                };
                let text = if label.count > 1 {
                    format!("{}   × {}", label.name, label.count)
                } else {
                    label.name.clone()
                };
                c.line(x, y, &text, 21, LIGHT, details.x + details.w - x - 10);
            }
            if layer.player.is_some() {
                c.diamond(area.x + 8, c.h - 51, 6, GOLD);
                c.line(area.x + 26, c.h - 51, "You at the time", 19, MUTED, 205);
            }
            break;
        }
        if count > 1 {
            self.paging(g, c, Rect::new(c.w / 2 - 150, c.h - 76, 300, 54), count);
        }
    }
}

fn draw_layer(c: &mut Canvas, r: Rect, layer: &Layer, kind: ChartKind) {
    c.panel(r, 0x95724b, 0x0d1725);
    let inner = r.inset(30);
    if layer.points.is_empty() {
        c.centered(
            r.center().0,
            r.center().1,
            "Positions unknown",
            24,
            MUTED,
            r.w - 30,
        );
        return;
    }
    let (mut lo, mut hi) = (layer.points[0].0, layer.points[0].0);
    for p in layer.points.iter().map(|p| p.0).chain(layer.player) {
        for i in 0..2 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    // Fit only disclosed marks, even for spans across both signs of an i64.
    let span = |i: usize| hi[i].abs_diff(lo[i]) as f64;
    let unit = (inner.w as f64 / (1. + span(0)))
        .min(inner.h as f64 / (1. + span(1)))
        .min(42.);
    let project = |pos: [i64; 2]| {
        let axis =
            |i: usize| ((pos[i].abs_diff(lo[i]) as f64 - span(i) * 0.5) * unit).round() as i32;
        (r.center().0 + axis(0), r.center().1 + axis(1))
    };
    let size = (unit as i32).clamp(3, 42);
    for &(at, n) in &layer.points {
        let label = &layer.labels[n];
        let (x, y) = project(at);
        if kind == ChartKind::Mapping {
            c.fill(
                Rect::new(x - size / 2, y - size / 2, size, size),
                label.color,
            );
        } else if let Some(model) = label.creature.filter(|_| size >= 19) {
            c.tile(
                &crate::cast::sprite(model, false, 0),
                Rect::new(x - size / 2, y - size / 2, size, size),
            );
        } else {
            c.diamond(x, y, (size / 3).clamp(3, 10), label.color);
        }
    }
    if let Some(at) = layer.player {
        let (x, y) = project(at);
        c.diamond(x, y, 10, INK);
        c.diamond(x, y, 8, GOLD);
        c.diamond(x, y, 3, LIGHT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::charts::{Label, Reading};
    use crate::tests::view;
    #[test]
    fn map_symbols_are_separate_from_board_clicks_and_stale_charts_disappear() {
        let mut v = view();
        v.chart_kinds = vec![ChartKind::Mapping];
        let mut g = Game {
            ready: true,
            ..Game::default()
        };
        g.receive(Box::new(v), 0);
        let mut layer = Layer::default();
        layer.labels.push(Label {
            name: "Wall".to_owned(),
            count: 2,
            creature: None,
            color: 0xa9b7d3,
        });
        layer.points.push(([i64::MIN, 0], 0));
        layer.points.push(([i64::MAX, 1], 0));
        g.reading = Some(std::sync::Arc::new(Reading {
            shown: g.view.as_ref().unwrap().shown.clone(),
            kind: ChartKind::Mapping,
            caption: "Earlier reading",
            count: 4,
            layers: vec![layer.clone(), layer],
        }));
        g.open(Page::Chart(ChartKind::Mapping));
        let mut c = Canvas::new(980, 590);
        let mut f = Frame::default();
        f.draw(&mut g, &mut c, &Picture::title(), 0);
        assert_eq!(f.page_count, 2);
        assert!(f.lens.is_none());
        assert_eq!(f.hit(&g, 300, 315, false), None);
        assert_eq!(f.hit(&g, 300, 315, true), None);
        assert!(c.pixels.contains(&0xa9b7d3));
        let mut changed = g.view.clone().unwrap();
        changed.shown.revision += 1;
        g.receive(changed, 1);
        assert!(g.reading.is_none());
    }
}
