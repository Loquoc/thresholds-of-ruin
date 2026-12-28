//! Keep the observer's plane and each glimpse distinct. Nothing in an
//! echo is a target, including a figure which shares a familiar name.
use super::*;

pub(super) fn sheet(v: &View, travel: bool, ready: bool) -> Sheet {
    let mut s = if travel {
        Sheet::new("Plane travel", Icon::Star)
    } else {
        Sheet::new("Plane sight", Icon::Eye)
    };
    if !v.has_planes {
        s.prose("You cannot sense another plane here.");
        return s;
    }
    if let Some(current) = &v.hud.plane_description {
        s.prose(format!("You are in {}.", current.trim_end_matches('.')));
    }
    if travel {
        if ready && controls::can_try_return(v) {
            s.prose("Visiting another plane? If your stay allows it, you can return to your home plane. Crossing takes time.");
            s.option(Icon::Star, "Try to return home", Action::Return);
        } else {
            s.prose("You cannot attempt a return right now.");
        }
    }
    if v.echoes.is_empty() {
        s.prose("Only your own plane is visible.");
    } else {
        s.prose("Pale outlines belong to another plane. They show neither obstacles nor targets on this one.");
    }
    for layer in &v.echoes {
        s.prose(format!(
            "You glimpse {}.",
            layer.plane.description.trim_end_matches('.')
        ));
        let mut figures: Vec<_> = layer
            .actors
            .iter()
            .map(|a| {
                let p = a.position;
                let distance = u64::from(p.x.abs_diff(v.feet.x))
                    + u64::from(p.y.abs_diff(v.feet.y))
                    + u64::from(p.z.abs_diff(v.feet.z));
                (distance, p, a.name.as_str())
            })
            .collect();
        figures.sort_unstable();
        figures.dedup();
        // A very large crowd should not bury every other plane or hold up
        // the window while the player pages through it.
        const LIMIT: usize = 16;
        if figures.len() > LIMIT {
            s.prose(format!(
                "{} figures in sight. The nearest {LIMIT} are listed.",
                figures.len()
            ));
        }
        for (_, at, name) in figures.into_iter().take(LIMIT) {
            let label = if name.is_empty() {
                "Figure".to_owned()
            } else {
                capital(name)
            };
            let mut parts = offsets(v.feet, at);
            if at.z != v.feet.z {
                let elevation = if at.z > v.feet.z { "up" } else { "down" };
                parts.push(format!("{} {elevation}", at.z.abs_diff(v.feet.z)));
            }
            if parts.is_empty() {
                parts.push("Here".into());
            }
            s.prose(format!("{label}  ·  {}", parts.join("  ·  ")));
        }
    }
    s
}
