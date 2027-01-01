//! Grasp attachments in authored sprite coordinates. The weapon cutouts
//! have two known reference hands; each compatible body layout declares
//! its own socket positions in the same animation frames. Clothing and
//! visible item eligibility are resolved separately in attire.
use super::{motion::Pose, Tile, EDGE};

type Point = (i32, i32);
type Sockets = [Point; 2];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum GripCycle {
    Idle,
    Walk,
    Melee,
    Bow,
    Spell,
    Reach,
}

/// Standard art already has its cutouts aligned. Mounted uses the compact
/// rider sockets on the quadruped silhouette, not the leg/body anchors
/// of a biped. New atlas layouts can declare their own socket tables.
#[derive(Clone, Copy)]
pub(super) struct GripLayout(Option<&'static GripRig>);

struct PoseSockets {
    idle: &'static [Sockets],
    walk: &'static [Sockets],
    melee: &'static [Sockets],
    bow: &'static [Sockets],
    spell: &'static [Sockets],
    reach: &'static [Sockets],
}

impl PoseSockets {
    fn at(&self, cycle: GripCycle, phase: usize) -> Sockets {
        let sequence = match cycle {
            GripCycle::Idle => self.idle,
            GripCycle::Walk => self.walk,
            GripCycle::Melee => self.melee,
            GripCycle::Bow => self.bow,
            GripCycle::Spell => self.spell,
            GripCycle::Reach => self.reach,
        };
        sequence[phase]
    }
}

struct GripRig {
    sockets: PoseSockets,
    scale: (i32, i32),
    reach_scale: (i32, i32),
}

// Reference grip centres, measured on the authored delver cutouts of
// each sequence, including the independent offhand poses.
const REFERENCE_IDLE: [Sockets; 2] = [[(23, 20), (8, 20)], [(23, 19), (8, 19)]];
const REFERENCE_WALK: [Sockets; 8] = [
    [(25, 17), (6, 20)],
    [(25, 18), (8, 22)],
    [(23, 20), (11, 21)],
    [(22, 21), (15, 18)],
    [(22, 23), (18, 17)],
    [(22, 23), (15, 19)],
    [(23, 20), (11, 20)],
    [(25, 16), (8, 20)],
];
const REFERENCE_MELEE: [Sockets; 8] = [
    [(22, 20), (10, 20)],
    [(22, 16), (11, 20)],
    [(22, 12), (12, 19)],
    [(25, 15), (7, 20)],
    [(25, 18), (7, 20)],
    [(21, 23), (8, 21)],
    [(22, 23), (8, 21)],
    [(23, 21), (9, 21)],
];
const REFERENCE_BOW: [Sockets; 8] = [
    [(22, 20), (12, 20)],
    [(24, 17), (13, 17)],
    [(25, 16), (10, 16)],
    [(26, 16), (14, 16)],
    [(26, 17), (14, 17)],
    [(25, 18), (13, 18)],
    [(23, 20), (11, 20)],
    [(22, 21), (9, 21)],
];
const REFERENCE_SPELL: [Sockets; 8] = [
    [(22, 21), (10, 21)],
    [(21, 16), (12, 17)],
    [(22, 11), (12, 14)],
    [(24, 13), (8, 16)],
    [(26, 17), (7, 19)],
    [(25, 20), (9, 20)],
    [(23, 20), (10, 21)],
    [(22, 21), (9, 21)],
];
const REFERENCE_REACH: [Sockets; 8] = [
    [(22, 21), (9, 21)],
    [(23, 23), (10, 22)],
    [(25, 25), (11, 22)],
    [(27, 27), (11, 23)],
    [(26, 27), (11, 23)],
    [(22, 25), (11, 22)],
    [(20, 22), (10, 22)],
    [(21, 21), (9, 21)],
];

// The mounted rider's forehand and nearer hand follow the visible
// hands over the actual art. All four mounted action strips share the
// same rider poses; their different reference cutouts supply the item
// motion, not an invented second body animation.
const MOUNTED_IDLE: [Sockets; 2] = [[(25, 14), (22, 17)], [(25, 15), (23, 18)]];
const MOUNTED_WALK: [Sockets; 8] = [
    [(25, 14), (22, 17)],
    [(25, 14), (22, 17)],
    [(25, 13), (21, 16)],
    [(25, 13), (21, 16)],
    [(25, 14), (22, 17)],
    [(25, 16), (23, 19)],
    [(25, 15), (23, 18)],
    [(25, 13), (22, 16)],
];
const MOUNTED_ACTION: [Sockets; 8] = [
    [(25, 14), (22, 17)],
    [(25, 16), (21, 19)],
    [(24, 12), (20, 16)],
    [(25, 11), (23, 15)],
    [(25, 12), (22, 16)],
    [(25, 16), (22, 19)],
    [(25, 16), (22, 19)],
    [(25, 14), (22, 17)],
];

const REFERENCE: PoseSockets = PoseSockets {
    idle: &REFERENCE_IDLE,
    walk: &REFERENCE_WALK,
    melee: &REFERENCE_MELEE,
    bow: &REFERENCE_BOW,
    spell: &REFERENCE_SPELL,
    reach: &REFERENCE_REACH,
};

const MOUNTED_RIDER: GripRig = GripRig {
    sockets: PoseSockets {
        idle: &MOUNTED_IDLE,
        walk: &MOUNTED_WALK,
        melee: &MOUNTED_ACTION,
        bow: &MOUNTED_ACTION,
        spell: &MOUNTED_ACTION,
        reach: &MOUNTED_ACTION,
    },
    scale: (3, 4),
    // A lowered reference reach wrist must fit the mounted art's high
    // rider. Keep a single compact ratio throughout the reach sequence.
    reach_scale: (5, 8),
};

#[derive(Clone, Copy)]
struct Mount {
    source: Point,
    target: Point,
    scale: (i32, i32),
}

impl Mount {
    fn axis(self, source: i32, target: i32) -> [Option<usize>; EDGE] {
        let (numerator, denominator) = self.scale;
        std::array::from_fn(|point| {
            let scaled = (point as i32 - target) * denominator;
            let sample = source + scaled.signum() * ((scaled.abs() + numerator / 2) / numerator);
            (0..EDGE as i32)
                .contains(&sample)
                .then_some(sample as usize)
        })
    }

    fn stamp(self, art: &Tile) -> Tile {
        // Separable nearest-sample transform: calculate the two small
        // coordinate maps once, then copy the original palette values.
        let xs = self.axis(self.source.0, self.target.0);
        let ys = self.axis(self.source.1, self.target.1);
        let mut out = Tile::default();
        for (row, sy) in out.0.as_chunks_mut::<EDGE>().0.iter_mut().zip(ys) {
            if let Some(sy) = sy {
                let source = &art.0[sy * EDGE..(sy + 1) * EDGE];
                for (pixel, sx) in row.iter_mut().zip(xs) {
                    if let Some(sx) = sx {
                        *pixel = source[sx];
                    }
                }
            }
        }
        out
    }
}

impl GripLayout {
    pub(super) const STANDARD: Self = Self(None);
    pub(super) const MOUNTED: Self = Self(Some(&MOUNTED_RIDER));

    pub(super) fn retarget(self, art: Tile, frame: Pose, hand: usize) -> Tile {
        let Some(rig) = self.0 else { return art };
        let (cycle, phase) = frame.grip_frame();
        let source = REFERENCE.at(cycle, phase)[hand];
        let target = rig.sockets.at(cycle, phase)[hand];
        let scale = if cycle == GripCycle::Reach {
            rig.reach_scale
        } else {
            rig.scale
        };
        Mount {
            source,
            target,
            scale,
        }
        .stamp(&art)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapped_socket_preserves_the_authored_grip_and_palette() {
        let mut source = Tile::default();
        source.put(10, 14, 0xc27342);
        source.put(14, 18, 0xa8c8d2);
        let mount = Mount {
            source: (10, 14),
            target: (22, 11),
            scale: (3, 4),
        };
        let art = mount.stamp(&source);
        assert_eq!(art.0[11 * EDGE + 22], 0xc27342);
        assert_eq!(art.0[14 * EDGE + 25], 0xa8c8d2);
        assert!(art.0.iter().all(|&p| matches!(p, 0 | 0xc27342 | 0xa8c8d2)));
    }

    #[test]
    fn mounted_sockets_are_distinct_and_lie_on_authored_body() {
        use super::super::{action, actor, walking, Motion};
        use tor_client_3d_model::CreatureModel;
        let who = super::super::tests::figure(CreatureModel::Centaur);
        let witness = |cycle, phase, tile: Tile| {
            let mounts = MOUNTED_RIDER.sockets.at(cycle, phase);
            assert_ne!(mounts[0], mounts[1]);
            for (x, y) in mounts {
                assert!(
                    tile.0[y as usize * EDGE + x as usize] != 0,
                    "socket outside rider at {:?}",
                    (x, y)
                );
            }
        };
        for phase in 0..2 {
            witness(GripCycle::Idle, phase, actor(&who, phase as u8));
        }
        for phase in 0..8 {
            witness(GripCycle::Walk, phase, walking(&who, phase as u8, 1, 0));
            for (cycle, motion) in [
                (GripCycle::Melee, Motion::Melee),
                (GripCycle::Bow, Motion::Bow),
                (GripCycle::Spell, Motion::Cast),
                (GripCycle::Reach, Motion::Reach),
            ] {
                witness(cycle, phase, action(&who, motion, phase as u8, 1, 0));
            }
        }
    }
}
