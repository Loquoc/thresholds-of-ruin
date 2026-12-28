use super::*;

#[test]
fn illustrated_help_keeps_all_five_topics_readable_at_minimum_size() {
    let mut c = Canvas::new(960, 580);
    for topic in 0..5 {
        let mut touch_rows = Vec::new();
        for touch in [true, false] {
            let mut g = Game {
                touch,
                page: Page::Help,
                page_index: topic,
                ..Game::default()
            };
            let mut f = Frame::default();
            c.pixels.fill(INK);
            f.sheet(&mut g, &mut c);
            assert_eq!((g.page_index, f.page_count), (topic, 5));
            assert_eq!(f.scroll(&g, 1), (topic < 4).then_some(Action::PageBy(1)));
            assert_eq!(f.scroll(&g, -1), (topic > 0).then_some(Action::PageBy(-1)));
            assert_eq!(f.hit(&g, 480, 290, false), None);
            for button in &f.buttons {
                let r = button.rect;
                assert!(
                    r.w >= 48
                        && r.h >= 48
                        && r.x >= 0
                        && r.y >= 0
                        && r.x + r.w <= c.w
                        && r.y + r.h <= c.h
                );
                let (x, y) = r.center();
                assert_eq!(f.hit(&g, x, y, false), Some(button.action.clone()));
                assert!(matches!(button.action, Action::Back | Action::PageBy(_)));
            }
            // Independently look for the violet star in the map lesson and
            // verify that the lesson text adapts to the input method.
            if topic == 1 {
                assert!(c.pixels.contains(&0xe6a6ff));
            }
            let rows = &c.pixels[120 * 960..450 * 960];
            if touch {
                touch_rows.extend_from_slice(rows);
            } else {
                assert!(rows != touch_rows.as_slice(), "identical topic {topic}");
            }
        }
    }
}
