//! Species-native outfit recipes; geometry and composition remain separate.
use super::*;

const PHANTOM_BINDING: Vec3 = Vec3::new(0.17, 0.86, 0.98);

/// Native study garments use the same fitted straps, hems and limb slots as
/// wardrobe outfits. A shared gait need not imply a shared costume.
fn dungeon_outfit(l: &Look) -> Option<Outfit> {
    use CreatureModel::{BileDemon, DarkElf, Drider, Fairy, Giant, Goblin, Imp, Salamander};
    let mut o = Outfit::base(l);
    let hide = LEATHER * 0.66;
    let brass = GILT * 0.86;
    let harness = |shoulder_straps| TorsoOrnament::Harness {
        strap: hide,
        ring: brass,
        shoulder_straps,
    };
    let cross_straps = TorsoOrnament::CrossStraps {
        leather: LEATHER * 0.65,
        metal: GILT,
    };
    let points = |count, depth| Hem::Points { count, depth };
    o.bodice.edge = l.trim;
    match l.model {
        CreatureModel::Skeleton => {
            // The native skeleton has no implied human clothing. Equipment
            // claims replace only the regions they actually dress.
            o.bodice.cover = Cover::Bare;
            o.bodice.cut = Neckline::Closed;
        }
        CreatureModel::DarkAngel => {
            use crate::creatures::geometry::insignia;
            let dye = l.livery.unwrap_or_default();
            let strap = dye.leather.map_or(hide, insignia::rgb);
            let rim = dye.trim.map_or(l.trim, insignia::rgb);
            let metal = dye
                .metal
                .map_or(Vec3::new(0.151, 0.089, 0.138), insignia::metal);
            o.tunic = metal;
            o.bodice.edge = rim;
            o.head = Headwear::Diadem {
                metal: Vec3::new(0.207, 0.151, 0.184),
                trim: Vec3::new(0.66, 0.406, 0.234),
                broad: !l.v.woman,
            };
            if l.v.woman {
                o.bodice.cut = Neckline::CUIRASS;
                o.bodice.straps = Straps::Sweetheart;
                o.bodice.support = Support::Structured;
                o.armhole_edge = Some(rim);
            } else {
                o.bodice.cover = Cover::Bare;
                o.torso_ornament = Some(TorsoOrnament::Harness {
                    strap,
                    ring: rim,
                    shoulder_straps: None,
                });
            }
            o.trimmings.waist = Some(Waist::Pointed {
                color: metal,
                edge: rim,
            });
        }
        CreatureModel::HornedReaper => {
            use crate::creatures::geometry::insignia;
            let dye = l.livery.unwrap_or_default();
            o.tunic = dye
                .metal
                .map_or(Vec3::new(0.39, 0.073, 0.043), insignia::metal);
            o.bodice.edge = dye.trim.map_or(l.trim, insignia::rgb);
            if l.v.woman {
                o.bodice.cover = Cover::Bikini;
                o.bodice.bikini_band = Some(BikiniBand::DEEP_RISE);
                o.bodice.cut = Neckline::Closed;
                o.bodice.support = Support::Structured;
                o.trimmings.earrings = Some(Earrings::SizedHoops {
                    metal: GILT,
                    radius: 0.036,
                    thickness: 0.007,
                    front_facing: true,
                });
            } else {
                o.bodice.cover = Cover::Bare;
            }
        }
        Giant => {
            o.tunic = hide;
            o.belt = true;
            o.bodice.edge = brass;
            if l.v.woman {
                o.bodice.cover = Cover::Bikini;
                o.bodice.bikini_band = Some(BikiniBand::DEEP_DIP);
                o.bodice.support = Support::Structured;
                o.bodice.cut = Neckline::Closed;
            } else {
                o.bodice.cover = Cover::Bare;
                o.torso_ornament = Some(harness(None));
                o.baldric = Some(Baldric {
                    color: hide,
                    reverse: false,
                    buckle: true,
                });
            }
            o.legs = Legs::Bare(Pigment::Skin(1.));
            o.feet = Feet::Bare(Pigment::Skin(1.));
            o.skirt = Some(Skirt {
                color: LEATHER,
                length: if l.v.woman { 0.161 } else { 0.233 },
                cutaway: true,
                split: 0.088,
                hem: points(13, 0.53),
                trim: Some(hide),
                layers: [
                    Some(Layer {
                        longer: 0.047,
                        hem: points(11, 0.42),
                        ..Layer::petticoat(hide, false)
                    }),
                    None,
                ],
                ..Skirt::PLAIN
            });
        }
        Goblin => {
            o.head = Headwear::FoldedCap(Vec3::new(0.91, 0.79, 0.48));
            o.trimmings.calf_bindings = Some(CalfBindings::StuddedWrap {
                leather: LEATHER * 0.65,
                metal: GILT,
            });
            o.trimmings.earrings = Some(Earrings::SizedHoops {
                metal: GILT,
                radius: 0.025,
                thickness: 0.005,
                front_facing: false,
            });
            o.tunic = hide;
            o.bodice.edge = brass;
            o.bodice.support = Support::Structured;
            o.bodice.cut = Neckline::Closed;
            if l.v.woman {
                o.torso_ornament = Some(cross_straps);
                o.bodice.cover = Cover::Bikini;
                o.bodice.bikini_band = Some(BikiniBand::HIGH_BACK);
            } else {
                o.bodice.cover = Cover::Bare;
                o.torso_ornament = Some(harness(None));
                o.baldric = Some(Baldric {
                    color: hide,
                    reverse: false,
                    buckle: true,
                });
            }
            o.belt = true;
            o.legs = Legs::Bare(Pigment::Skin(1.));
            o.trimmings.armlets = Some(brass);
            o.details.forearm_bindings = Some(ForearmBindings::Leather {
                cut: LeatherBindingCut::StuddedBracer,
                leather: LEATHER * 0.65,
                metal: GILT,
            });
            o.skirt = Some(Skirt {
                color: LEATHER,
                length: 0.18,
                hem: points(11, 0.48),
                cutaway: true,
                split: 0.09,
                trim: Some(hide),
                ..Skirt::PLAIN
            });
            o.pouch = Some(Pouch {
                color: LEATHER * 1.3,
            });
            o.details.hip = Some(HipDecoration::HideTails {
                cloth: Vec3::new(0.56, 0.245, 0.114),
                sides: BeltPanelSides::Both,
            });
        }
        Imp | Drider => {
            o.tunic = hide;
            o.bodice.cover = if l.v.woman {
                Cover::Crop(points(5, 0.27))
            } else {
                Cover::Bare
            };
            o.bodice.cut = Neckline::fitted(l.v.woman, Neckline::SPLIT);
            o.bodice.support = Support::Structured;
            o.belt = true;
            if l.model == Imp {
                o.trimmings.earrings = Some(Earrings::SizedHoops {
                    metal: GILT,
                    radius: 0.023,
                    thickness: 0.005,
                    front_facing: false,
                });
                if l.v.woman {
                    o.bodice.cover = Cover::Bikini;
                    o.bodice.bikini_band = Some(BikiniBand::SHALLOW_DIP);
                    o.bodice.cut = Neckline::Closed;
                    o.bodice.straps = Straps::Halter;
                    o.bodice.edge = hide * 0.7;
                } else {
                    o.torso_ornament = Some(harness(Some(LEATHER)));
                }
                o.cuffs = Some(CuffWear::Soft(hide));
                o.details.forearm_bindings = Some(ForearmBindings::Leather {
                    cut: LeatherBindingCut::ThreeBands,
                    leather: LEATHER * 0.76,
                    metal: l.trim,
                });
                o.details.back_accessory = Some(BackAccessory::MinerSack {
                    leather: LEATHER,
                    stitch: Vec3::new(0.94, 0.82, 0.62) * 0.83,
                    metal: GILT,
                });
                o.details.hip = Some(HipDecoration::PickApron {
                    hide: Vec3::new(0.874, 0.659, 0.397),
                    ink: LEATHER * 0.53,
                });
                // Cut the side pieces high to free the hip in a deep crouch.
                o.pouch = Some(Pouch { color: LEATHER });
                o.skirt = Some(Skirt {
                    color: hide,
                    length: if l.v.woman { 0.136 } else { 0.175 },
                    hem: points(11, 0.43),
                    cutaway: true,
                    split: 0.085,
                    panel: Some((BONE * 0.85, 0.19)),
                    trim: Some(hide * 0.75),
                    ..Skirt::PLAIN
                });
            } else {
                o.trimmings.earrings = Some(Earrings::SizedHoops {
                    metal: GILT,
                    radius: 0.029,
                    thickness: 0.006,
                    front_facing: false,
                });
                // Drider waist plates meet a pointed belt. The harness sits
                // above a fitted bodice and releases with its armor slot.
                o.tunic = l.cloth;
                if l.v.woman {
                    o.bodice.cover = Cover::Crop(points(2, 0.38));
                    o.bodice.cut = Neckline::DEEP;
                    o.bodice.straps = Straps::Sweetheart;
                    o.bodice.edge = l.trim;
                }
                o.armhole_edge = l.v.woman.then_some(l.trim);
                o.trimmings.armlets = l.v.woman.then_some(l.trim);
                o.cuffs = Some(CuffWear::Soft(hide));
                o.legs = Legs::Fitted(Pigment::Fixed(l.cloth));
                o.torso_ornament = Some(TorsoOrnament::Harness {
                    strap: hide,
                    ring: l.trim,
                    shoulder_straps: None,
                });
                o.belt = false;
                o.trimmings.waist = Some(Waist::Pointed {
                    color: hide,
                    edge: l.trim,
                });
            }
        }
        DarkElf => {
            let olive = Vec3::new(0.29, 0.31, 0.16);
            o.tunic = if l.v.woman { hide } else { olive };
            o.bodice.edge = brass;
            o.bodice.support = Support::Structured;
            if l.v.woman {
                o.torso_ornament = Some(cross_straps);
                o.bodice.straps = Straps::Sweetheart;
                o.bodice.cut = Neckline::Plunge {
                    depth: 0.94,
                    width: 0.204,
                    wrap: false,
                };
                o.bodice.lacing = Some(brass);
                o.legs = Legs::Bare(Pigment::Skin(1.));
                o.trimmings.garter = Some(Garter::rounded(hide));
            } else {
                o.torso_ornament = Some(harness(None));
                o.baldric = Some(Baldric {
                    color: hide,
                    reverse: false,
                    buckle: true,
                });
                o.legs = Legs::Fitted(Pigment::Fixed(Vec3::new(0.21, 0.18, 0.14)));
            }
            o.hands = Handwear::Soft(LEATHER);
            o.details.forearm_bindings = Some(ForearmBindings::Leather {
                cut: LeatherBindingCut::StuddedBracer,
                leather: LEATHER * 0.65,
                metal: GILT,
            });
            o.pouch = Some(Pouch { color: LEATHER });
            o.belt = true;
            o.details.rear_belt = Some(RearBeltAccessory::BoltCase {
                leather: LEATHER * 0.65,
                metal: GILT,
            });
            o.feet = Feet::Boots(Boots {
                material: BootMaterial::Soft,
                color: Pigment::Fixed(hide),
                tall: true,
                heel: l.v.woman,
                buckles: true,
                cuffed: true,
            });
            o.skirt = Some(Skirt {
                color: olive,
                length: if l.v.woman { 0.425 } else { 0.29 },
                split: if l.v.woman { 0.271 } else { 0.09 },
                center_panel: l.v.woman.then_some(0.15),
                cutaway: l.v.woman,
                waist: SkirtWaist::Level(0.04),
                hem: points(4, 0.32),
                trim: Some(brass),
                ..Skirt::PLAIN
            });
        }
        Fairy => {
            o.head = Headwear::FlowerSprig {
                leaf: l.cloth,
                trim: l.trim,
            };
            let evergreen = l.cloth * 0.55;
            o.tunic = evergreen;
            o.bodice.cut = Neckline::fitted(l.v.woman, Neckline::WRAP);
            if l.v.woman {
                o.bodice.straps = Straps::Sweetheart;
                o.bodice.support = Support::Structured;
                o.feet = Feet::Shoes(Shoes {
                    color: l.trim,
                    heel: true,
                    sandal: true,
                    straps: 0.48,
                });
            } else {
                o.legs = Legs::Fitted(Pigment::Fixed(evergreen * 0.79));
                o.feet = Feet::Boots(Boots {
                    material: BootMaterial::Soft,
                    color: Pigment::Fixed(hide),
                    tall: false,
                    heel: false,
                    buckles: true,
                    cuffed: false,
                });
            }
            o.armhole_edge = Some(l.trim);
            o.bodice.edge = l.trim;
            o.torso_ornament = Some(TorsoOrnament::VineScrolls {
                thread: l.trim,
                court_collar: (!l.v.woman).then_some(l.cloth),
            });
            o.trimmings.armlets = Some(l.trim);
            o.trimmings.bracelets = Some(l.trim);
            o.details.forearm_bindings = Some(ForearmBindings::LeafFan {
                leaf: l.cloth,
                trim: l.trim,
            });
            o.details.shoulder_sleeve = Some(if l.v.woman {
                ShoulderSleeve::Drape {
                    sleeve: Sleeve {
                        color: Vec3::new(1., 0.873, 0.634),
                        cut: SleeveCut::Draped,
                        puff: false,
                        puff_lining: None,
                        sheer: true,
                        flare: None,
                    },
                    trim: l.trim,
                }
            } else {
                ShoulderSleeve::LeafCap {
                    leaf: l.cloth,
                    trim: l.trim,
                }
            });
            o.belt = true;
            o.details.hip = Some(HipDecoration::Leaves {
                cloth: l.cloth,
                trim: l.trim,
            });
            o.skirt = Some(Skirt {
                color: evergreen,
                length: if l.v.woman { 0.209 } else { 0.27 },
                waist: SkirtWaist::Belt,
                cutaway: true,
                split: if l.v.woman { 0.164 } else { 0.113 },
                hem: points(9, 0.43),
                trim: Some(l.trim),
                layers: [
                    Some(Layer {
                        longer: 0.07,
                        hem: points(7, 0.48),
                        ..Layer::petticoat(Vec3::new(0.8, 0.63, 0.29), false)
                    }),
                    None,
                ],
                ..Skirt::PLAIN
            });
        }
        BileDemon | Salamander => {
            // Skin on all four limbs and the seat must remain independent of
            // faction colours, even if the owner equips a dyed shirt.
            o.legs = Legs::Fitted(Pigment::Skin(1.));
            o.bodice.cover = Cover::Bare;
            if l.model == BileDemon {
                o.details.forearm_bindings = Some(ForearmBindings::Leather {
                    cut: LeatherBindingCut::SpikedBracer,
                    leather: l.cloth * 0.56,
                    metal: GILT,
                });
                o.trimmings.horn_adornment = Some(HornAdornment {
                    band: GILT,
                    weight: STEEL,
                });
                o.trimmings.face_jewelry = Some(FaceJewelry::NoseRing {
                    metal: GILT,
                    radius: 0.048,
                    thickness: 0.009,
                    attachment: Vec2::new(0.0, 0.132),
                });
            }
        }
        _ => return None,
    }
    if l.v.woman {
        // Use the wardrobe's necklace slot so outer layers and faction dyes
        // keep ownership of the same surfaces as an equipped accessory.
        o.trimmings.neck = match l.model {
            DarkElf => Some(Neck::Jewel {
                band: hide,
                gem: Vec3::new(0.28, 0.64, 0.27),
            }),
            Drider => Some(Neck::Choker(l.cloth)),
            Fairy => Some(Neck::Pendant {
                metal: l.trim,
                gem: Vec3::new(0.32, 0.82, 0.51),
            }),
            Giant => Some(Neck::Pendant {
                metal: brass,
                gem: Vec3::new(0.71, 0.14, 0.052),
            }),
            Imp => Some(Neck::Choker(hide)),
            Goblin => Some(Neck::Jewel {
                band: hide,
                gem: brass,
            }),
            _ => o.trimmings.neck,
        };
    }
    Some(o)
}

pub(super) fn compose(l: &Look) -> Outfit {
    if let Some(outfit) = dungeon_outfit(l) {
        return outfit;
    }
    let style = l.style;
    let fem = l.v.woman;
    if style.trailing_ghost() {
        let mut outfit = Outfit::base(l);
        outfit.bodice.cut = if fem { Neckline::WRAP } else { Neckline::SPLIT };
        outfit.bodice.edge = if fem {
            Vec3::new(0.10, 0.47, 0.46)
        } else {
            l.cloth * 0.88
        };
        if fem {
            outfit.bodice.straps = Straps::Strapless;
        }
        return outfit;
    }
    let tunic = match style {
        Style::Orc | Style::Troll => LEATHER * 0.9,
        // A purple waistcoat under the open green coat.
        Style::Leprechaun => Vec3::new(0.34, 0.16, 0.36),
        _ => l.cloth,
    };
    let trousers = [
        Vec3::new(0.25, 0.17, 0.12),
        Vec3::new(0.2, 0.22, 0.16),
        Vec3::new(0.34, 0.28, 0.2),
        Vec3::new(0.16, 0.17, 0.22),
        Vec3::new(0.36, 0.2, 0.14),
    ];
    let pants = match style {
        Style::Hero => trousers[l.v.shade as usize],
        Style::Guardian => l.skin,
        Style::Yeti => l.cloth,
        Style::Zombie => Vec3::new(0.3, 0.26, 0.2),
        Style::Vampire => DARK * 2.0,
        Style::Scout => Vec3::new(0.22, 0.2, 0.15),
        Style::Orc => Vec3::new(0.3, 0.2, 0.13),
        Style::Troll | Style::Nymph => l.skin,
        Style::Leprechaun => Vec3::new(0.2, 0.17, 0.15),
        Style::Medusa => Vec3::new(0.16, 0.1, 0.1),
        Style::Phantom => Vec3::new(0.2, 0.18, 0.24),
        Style::Wraith => DARK * 2.6,
        _ => l.cloth * 0.55 + LEATHER * 0.45,
    };
    // Bare-limbed kinds show skin where others wear sleeves.
    let arms = match style {
        Style::Sentinel => Arms::Plate,
        Style::Hobgoblin
        | Style::Zombie
        | Style::Orc
        | Style::Troll
        | Style::Nymph
        | Style::Medusa
        | Style::Phantom => Arms::Bare,
        Style::Guardian => Arms::Sleeves(l.skin),
        Style::Yeti | Style::Leprechaun => Arms::Sleeves(l.cloth),
        Style::Vampire => Arms::Sleeves(Vec3::new(0.22, 0.12, 0.17)),
        _ => Arms::Sleeves(tunic),
    };
    // Cloth trousers stand off the leg; skin, stockings and mail stay fitted.
    let legs = match style {
        Style::Vampire if fem => Legs::Bare(Pigment::Skin(1.0)),
        Style::Sentinel => Legs::Plate,
        Style::Hero
        | Style::Scout
        | Style::Common
        | Style::Vampire
        | Style::Hobgoblin
        | Style::Zombie
        | Style::Orc
        | Style::Leprechaun
        | Style::Phantom
        | Style::Wraith => Legs::Trousers(pants),
        Style::Guardian | Style::Troll | Style::Nymph => Legs::Fitted(Pigment::Skin(1.0)),
        _ => Legs::Fitted(Pigment::Fixed(pants)),
    };
    let bronze = geometry::insignia::metal(tor_protocol::livery::Metal::Bronze);
    let feet = match style {
        Style::Troll => Feet::Bare(Pigment::Skin(0.88)),
        Style::Nymph => Feet::Bare(Pigment::Skin(1.0)),
        _ => Feet::Boots(Boots {
            material: if matches!(style, Style::Sentinel | Style::Medusa) {
                BootMaterial::Plate
            } else {
                BootMaterial::Soft
            },
            color: match style {
                Style::Guardian => Pigment::Skin(0.85),
                Style::Yeti => Pigment::Skin(1.0),
                Style::Zombie => Pigment::Skin(0.8),
                _ => Pigment::Fixed(match style {
                    Style::Sentinel => STEEL,
                    Style::Vampire => DARK,
                    Style::Leprechaun => LEATHER * 0.9,
                    Style::Medusa => bronze,
                    Style::Wraith => Vec3::new(0.2, 0.16, 0.14),
                    _ => LEATHER * 0.75,
                }),
            },
            tall: fem && matches!(style, Style::Hero | Style::Scout | Style::Vampire),
            heel: geometry::heeled_boots(style, fem),
            buckles: matches!(
                style,
                Style::Hero | Style::Scout | Style::Hobgoblin | Style::Orc | Style::Leprechaun
            ),
            cuffed: !matches!(style, Style::Zombie | Style::Yeti),
        }),
    };
    let hands = match style {
        Style::Sentinel => Handwear::Plate(STEEL),
        Style::Hero | Style::Scout => Handwear::Soft(LEATHER),
        _ => Handwear::Bare(1.0),
    };
    let cuffs = match style {
        Style::Hero | Style::Scout | Style::Hobgoblin => Some(CuffWear::Soft(LEATHER)),
        Style::Orc | Style::Troll | Style::Nymph => Some(CuffWear::Soft(LEATHER * 0.85)),
        Style::Phantom => Some(CuffWear::Soft(PHANTOM_BINDING)),
        Style::Leprechaun => Some(CuffWear::Soft(CREAM)),
        Style::Medusa => Some(CuffWear::Metal(bronze)),
        Style::Sentinel => Some(CuffWear::Metal(STEEL * 0.85)),
        Style::Caster | Style::Vampire | Style::Wraith => Some(CuffWear::Soft(l.trim)),
        _ => None,
    };
    // A fitted outer garment: a jerkin, vest or coat over the tunic.
    let peplum = match style {
        Style::Hero | Style::Scout => Some((0.08, 0.06)),
        Style::Hobgoblin | Style::Orc => Some((0.06, 0.0)),
        _ => None,
    }
    .map(|(length, split)| {
        let color = LEATHER * if style == Style::Scout { 0.85 } else { 0.9 };
        Skirt {
            color,
            length,
            split,
            trim: Some(color * 0.7),
            cutaway: false,
            ..Skirt::PLAIN
        }
    });
    // The adventurer and scout wear leather at the waist. Let the
    // wearer's fold set its height and leave the colored bodice visible.
    let waist_leather = fem && matches!(style, Style::Hero | Style::Scout);
    let shell = |color: Vec3, top: f32, sleeveless: bool, leather: bool| {
        Some(Outer::Shell {
            color,
            top,
            sleeveless,
            leather,
            quilted: false,
            underbust: waist_leather,
            opening: match style {
                _ if waist_leather => ShellOpening::Closed,
                Style::Hero | Style::Scout | Style::Orc => ShellOpening::ShapedNeck,
                Style::Hobgoblin if fem => ShellOpening::ShapedNeck,
                Style::Vampire | Style::Wraith if fem => ShellOpening::PlungingCoat,
                Style::Leprechaun => ShellOpening::OpenCoat,
                _ => ShellOpening::Closed,
            },
            peplum,
        })
    };
    let outer = match style {
        Style::Hero => shell(LEATHER, 0.465, true, true),
        Style::Scout => shell(LEATHER * 0.85, 0.465, true, true),
        Style::Hobgoblin => shell(LEATHER * 0.9, 0.43, true, true),
        Style::Vampire => shell(Vec3::new(0.32, 0.05, 0.07), 0.47, false, false),
        Style::Orc => shell(LEATHER * 0.95, 0.44, true, true),
        Style::Leprechaun => shell(l.cloth, 0.47, false, false),
        Style::Wraith => shell(l.cloth * 1.15, 0.48, false, false),
        Style::Sentinel => Some(Outer::Cuirass),
        _ => None,
    };
    let skirt = match style {
        Style::Guardian | Style::Yeti | Style::Caster => None,
        Style::Sentinel => Some((CREAM * 0.86, 0.26)),
        Style::Zombie => Some((tunic * 0.8, 0.2)),
        Style::Vampire if fem => Some((DARK, 0.43)),
        Style::Vampire => Some((DARK, 0.3)),
        Style::Orc => Some((LEATHER * 0.8, 0.18)),
        Style::Troll => Some((l.cloth, 0.26)),
        Style::Leprechaun => Some((l.cloth, 0.4)),
        Style::Nymph => Some((l.cloth, 0.2)),
        Style::Medusa => Some((l.cloth, 0.62)),
        Style::Phantom => Some((l.cloth * 0.9, 0.5)),
        Style::Wraith => Some((l.cloth, 0.66)),
        Style::Hero | Style::Scout if fem => Some((tunic * 0.98, 0.19)),
        _ => Some((tunic * 0.98, 0.22)),
    };
    let skirt = skirt.map(|(color, length)| Skirt {
        color,
        length,
        split: match style {
            Style::Hero | Style::Scout => 0.055,
            Style::Leprechaun => 0.07,
            Style::Medusa => 0.05,
            Style::Vampire if fem => 0.215,
            _ => 0.0,
        },
        trim: match style {
            Style::Sentinel if fem => Some(GILT),
            Style::Medusa | Style::Leprechaun => Some(l.trim),
            Style::Vampire if fem => Some(Vec3::new(0.55, 0.11, 0.15)),
            _ => None,
        },
        cutaway: geometry::cutaway_coat(style) || fem && style == Style::Vampire,
        // Paired thigh openings frame an opaque central panel. The same
        // fitted relief keeps the moving hem clear of the legs.
        center_panel: (fem && style == Style::Vampire).then_some(0.18),
        waist: if fem && style == Style::Vampire {
            SkirtWaist::Belt
        } else {
            SkirtWaist::Natural
        },
        leg_relief: match style {
            Style::Medusa => Some(skirt_motion::LegRelief::FITTED),
            Style::Vampire if fem => Some(skirt_motion::LegRelief::CLOSE_SPLIT),
            _ => None,
        },
        pattern: match style {
            // Salvaged linen is lighter than the original cloth, not a gold trim.
            Style::Zombie => Pattern::Pieced(tunic.lerp(BONE, 0.45)),
            _ => Pattern::Plain,
        },
        swing_ease: match style {
            Style::Leprechaun => skirt_motion::FrontEase::Upper(0.075),
            Style::Sentinel => Skirt::ARMORED_SWING_EASE,
            _ => skirt_motion::FrontEase::None,
        },
        ..Skirt::PLAIN
    });
    let cloak = match style {
        Style::Hero => Some(Cloak::new(l.cloth * 0.62, l.trim)),
        Style::Wraith => Some(Cloak {
            length: 1.2,
            ragged: true,
            ..Cloak::new(l.cloth * 0.8, l.trim * 0.7)
        }),
        Style::Vampire => Some(Cloak {
            length: 1.23,
            ..Cloak::new(DARK, l.trim)
        }),
        _ => None,
    };
    // Scouts and casters wear their hoods up unless pushed back; a
    // wraith's is always up. Hoods sometimes end in a long soft point.
    let hood_down = matches!(style, Style::Caster | Style::Scout) && l.v.pattern >= 2;
    let hood = match style {
        Style::Caster => l.cloth,
        Style::Wraith => l.cloth * 0.85,
        _ => Vec3::new(0.3, 0.42, 0.22),
    };
    let head = match style {
        _ if matches!(
            l.model,
            CreatureModel::DarkAngel | CreatureModel::HornedReaper
        ) =>
        {
            Headwear::Bare
        }
        Style::Sentinel => Headwear::Helm,
        Style::Nymph => Headwear::LeafCrown(l.cloth),
        Style::Caster | Style::Scout if hood_down => Headwear::HoodDown(hood),
        Style::Caster | Style::Scout | Style::Wraith => Headwear::Hood {
            color: hood,
            pointed: style == Style::Scout || l.aura == Some(Accent::Ember),
        },
        _ => Headwear::Bare,
    };
    let neckline_edge = match style {
        Style::Medusa => l.trim,
        Style::Caster if fem => l.trim,
        Style::Sentinel | Style::Hero if fem => GILT,
        Style::Scout if fem => CREAM * 0.85,
        Style::Phantom if fem => PHANTOM_BINDING,
        Style::Vampire if fem => GILT * 0.72,
        _ => tunic * 0.72,
    };
    let torso_ornament = match style {
        Style::Hero => Some(TorsoOrnament::LacedFront { cord: BONE }),
        Style::Caster => Some(TorsoOrnament::Placket { color: l.trim }),
        Style::Hobgoblin => Some(TorsoOrnament::RivetedVest {
            strap: LEATHER * 0.75,
            rivets: IRON,
        }),
        Style::Zombie => Some(TorsoOrnament::StitchedFront { thread: BONE * 0.8 }),
        Style::Vampire => Some(TorsoOrnament::HighCollar {
            collar: l.trim,
            pads: Vec3::new(0.16, 0.08, 0.12),
            cravat: Vec3::new(0.88, 0.85, 0.8),
            buttons: Vec3::new(0.9, 0.75, 0.35),
        }),
        Style::Orc | Style::Troll => Some(TorsoOrnament::Harness {
            strap: match (style, fem) {
                (Style::Orc, true) => Vec3::new(0.12, 0.085, 0.095),
                (Style::Troll, true) => Vec3::new(0.81, 0.55, 0.31),
                _ => LEATHER * 0.62,
            },
            ring: Vec3::new(0.82, 0.58, 0.26),
            shoulder_straps: (style == Style::Troll).then_some(if fem {
                Vec3::new(0.62, 0.4, 0.24)
            } else {
                LEATHER * 0.7
            }),
        }),
        Style::Leprechaun => Some(TorsoOrnament::StockAndButtons {
            stock: CREAM,
            buttons: GILT,
            belt: LEATHER * 0.6,
        }),
        Style::Nymph => Some(TorsoOrnament::LeafBodice {
            leaves: l.cloth,
            pin: l.trim,
        }),
        Style::Medusa => Some(TorsoOrnament::NeckBandAndDisc { metal: l.trim }),
        Style::Phantom | Style::Wraith => Some(TorsoOrnament::KnottedSash {
            sash: if style == Style::Wraith {
                l.trim
            } else {
                LEATHER * 0.7
            },
            scarf: (style == Style::Wraith).then_some(l.trim * 0.9),
        }),
        _ => None,
    };
    let neck_drape = match style {
        Style::Hero => Some((tunic * 0.75, false, false)),
        Style::Caster => Some((l.cloth * 0.85, false, true)),
        Style::Scout => Some((Vec3::new(0.3, 0.42, 0.22), true, false)),
        Style::Orc => Some((l.trim, true, false)),
        Style::Phantom => Some((l.cloth * 0.85, true, false)),
        _ => None,
    }
    .map(|(color, tail, hood)| NeckDrape {
        color,
        tail,
        hood_mount: hood.then_some(HoodMount::Robe),
        meet_neckline: style == Style::Caster,
    });
    Outfit {
        veil: None,
        regalia: None,
        head,
        head_mount: match style {
            Style::Caster => Some(HoodMount::Robe),
            Style::Wraith => Some(HoodMount::Cape),
            _ => None,
        },
        tunic,
        bodice: Bodice {
            cover: Cover::Full,
            cut: Neckline::fitted(
                fem && !matches!(style, Style::Guardian | Style::Yeti),
                // Each kind's sheet sets how low her own garment plunges;
                // a mage's robe is the open-front court plunge.
                match style {
                    Style::Hero | Style::Vampire | Style::Nymph | Style::Caster | Style::Medusa => {
                        Neckline::COURT
                    }
                    Style::Sentinel => Neckline::CUIRASS,
                    // The ghosts' shrouds cross over, knotted at the waist.
                    Style::Phantom | Style::Wraith => Neckline::WRAP,
                    Style::Leprechaun | Style::Troll => Neckline::SPLIT,
                    Style::Hobgoblin => Neckline::COURT,
                    _ => Neckline::DEEP,
                },
            ),
            edge: neckline_edge,
            // On the open cuts the laces belong to the waist leather.
            lacing: (!fem && matches!(style, Style::Hero | Style::Scout)).then_some(LEATHER * 0.6),
            support: match style {
                _ if waist_leather => Support::Structured,
                Style::Orc
                | Style::Troll
                | Style::Vampire
                | Style::Leprechaun
                | Style::Sentinel
                | Style::Medusa => Support::Structured,
                Style::Nymph | Style::Zombie => Support::None,
                _ => Support::Loose,
            },
            ..Bodice::PLAIN
        },
        collar_edge: l.trim,
        details: GarmentDetails {
            hip: match style {
                Style::Zombie => Some(HipDecoration::TunicTatters { shade: 0.7 }),
                Style::Orc => Some(HipDecoration::Loincloth {
                    cloth: l.trim,
                    edge: GILT * 0.8,
                    ring: Vec3::new(0.82, 0.58, 0.26),
                }),
                Style::Troll => Some(HipDecoration::RaggedApron {
                    cloth: l.cloth,
                    apron: if fem {
                        Vec3::new(0.55, 0.25, 0.10)
                    } else {
                        LEATHER * 0.75
                    },
                }),
                Style::Leprechaun => Some(HipDecoration::BucklePouch {
                    metal: GILT,
                    pouch: LEATHER * 0.8,
                }),
                Style::Nymph => Some(HipDecoration::Leaves {
                    cloth: l.cloth,
                    trim: l.trim,
                }),
                Style::Phantom => Some(HipDecoration::TornHem {
                    length: 0.5,
                    cloth: l.cloth * 0.9,
                }),
                Style::Wraith => Some(HipDecoration::TornHem {
                    length: 0.66,
                    cloth: l.cloth,
                }),
                _ => None,
            },
            rear_belt: None,
            back_accessory: None,
            shoulder_discs: (style == Style::Medusa).then_some(l.trim),
            shoulder_sleeve: None,
            forearm_bindings: None,
            sleeve_tatters: match style {
                Style::Phantom => Some(l.cloth * 0.9 * 0.95),
                Style::Wraith => Some(l.cloth * 0.95),
                _ => None,
            },
        },
        robe: (style == Style::Caster).then_some(FittedRobe {
            color: l.cloth,
            trim: l.trim,
            fold_seed: l.v.shade,
        }),
        neck_drape,
        armhole_edge: matches!(style, Style::Medusa | Style::Phantom | Style::Nymph)
            .then_some(neckline_edge),
        torso_ornament,
        pouch: matches!(style, Style::Hero | Style::Scout).then_some(Pouch { color: LEATHER }),
        // The caster sash is the waistband, not a second layer over leather.
        belt: style != Style::Caster,
        trimmings: Trimmings {
            calf_bindings: matches!(style, Style::Troll | Style::Nymph).then_some(
                CalfBindings::Bands {
                    leather: LEATHER * 0.8,
                },
            ),
            neck: (fem && style == Style::Vampire).then_some(Neck::Jewel {
                band: DARK * 1.5,
                gem: Vec3::new(0.72, 0.06, 0.12),
            }),
            earrings: match (style, fem) {
                (Style::Nymph, true) => Some(Earrings::Drops { metal: l.trim }),
                (Style::Medusa, true) => Some(Earrings::Hoops { metal: l.trim }),
                (Style::Hobgoblin, true) => Some(Earrings::SizedHoops {
                    metal: GILT * 0.8,
                    radius: 0.018,
                    thickness: 0.0035,
                    front_facing: true,
                }),
                _ => None,
            },
            ..Trimmings::NONE
        },
        baldric: match style {
            Style::Hero => Some(Baldric {
                color: LEATHER * 0.7,
                reverse: true,
                buckle: true,
            }),
            Style::Scout => Some(Baldric {
                color: LEATHER,
                reverse: false,
                buckle: false,
            }),
            _ => None,
        },
        arms,
        cuffs,
        hands,
        legs,
        feet,
        outer,
        skirt,
        cloak,
    }
}

#[cfg(test)]
mod waist_ownership_tests {
    use super::*;

    #[test]
    fn adult_vampire_native_tailoring_keeps_the_modular_coverage_slots() {
        for build in 0..3 {
            let look = Look::preview_adjusted(CreatureModel::Vampire, 42, |v| {
                v.woman = true;
                v.build = build;
            });
            let native = Outfit::worn(&look);
            assert!(matches!(native.legs, Legs::Bare(Pigment::Skin(_))));
            assert!(matches!(
                native.feet,
                Feet::Boots(Boots {
                    tall: true,
                    heel: true,
                    ..
                })
            ));
            let skirt = native.skirt.unwrap();
            assert!(skirt.cutaway && skirt.center_panel.is_some() && !skirt.sheer);
            assert!(skirt.leg_relief.is_some());
            assert_eq!(skirt.waist, SkirtWaist::Belt);
            assert_eq!(native.bodice.cut, Neckline::COURT);
            assert_eq!(native.bodice.straps, Straps::Shoulders);
            assert!(matches!(native.trimmings.neck, Some(Neck::Jewel { .. })));
            let mut gear = Equipment::default();
            gear.select("breastplate").unwrap();
            let covered = look.clone().equipped(gear);
            assert!(Outfit::worn(&covered).torso_ornament.is_none());
            assert_eq!(
                Outfit::worn(&covered.equipped(Equipment::default())),
                native
            );
            let mut shirt = Equipment::default();
            shirt.select("t-shirt").unwrap();
            let changed = look.clone().equipped(shirt);
            assert_ne!(Outfit::worn(&changed).bodice.cut, native.bodice.cut);
            assert_eq!(
                Outfit::worn(&changed.equipped(Equipment::default())),
                native
            );
        }
        let male = Look::preview_adjusted(CreatureModel::Vampire, 42, |v| v.woman = false);
        let native = Outfit::worn(&male);
        assert!(matches!(native.legs, Legs::Trousers(_)));
        assert!(matches!(
            native.feet,
            Feet::Boots(Boots {
                tall: false,
                heel: false,
                ..
            })
        ));
        assert_eq!(native.skirt.unwrap().length, 0.3);
        assert!(native.trimmings.neck.is_none());
    }

    #[test]
    fn dungeon_accessories_follow_the_native_neck_slot() {
        use CreatureModel::{DarkElf, Drider, Fairy, Giant, Goblin, Imp};
        for model in [DarkElf, Drider, Fairy, Giant, Goblin, Imp] {
            for woman in [false, true] {
                let l = Look::preview_adjusted(model, 7, |v| v.woman = woman);
                let native = Outfit::worn(&l);
                assert_eq!(native.trimmings.neck.is_some(), woman, "{model:?}");
                let dyed = l.liveried(Some(tor_protocol::livery::Livery::ROYAL));
                assert_eq!(Outfit::worn(&dyed).trimmings.neck.is_some(), woman);
            }
        }
    }

    #[test]
    fn dungeon_fitted_cuts_and_riding_boots_follow_the_wearer() {
        use CreatureModel::{DarkAngel, DarkElf, Drider, Fairy};
        for (model, cut) in [
            (Drider, Neckline::DEEP),
            (DarkAngel, Neckline::CUIRASS),
            (Fairy, Neckline::WRAP),
        ] {
            let look = Look::preview_adjusted(model, 7, |v| v.woman = true);
            assert_eq!(Outfit::worn(&look).bodice.cut, cut);
        }
        for woman in [false, true] {
            let look = Look::preview_adjusted(DarkElf, 7, |v| v.woman = woman);
            let outfit = Outfit::worn(&look);
            assert!(matches!(outfit.feet,Feet::Boots(Boots{heel,..}) if heel==woman));
            let skirt = outfit.skirt.unwrap();
            assert_eq!(skirt.split > skirt.length * 0.5, woman);
        }
    }

    #[test]
    fn dungeon_garments_fit_both_bodies_and_release_their_slots() {
        use CreatureModel::{BileDemon, DarkElf, Drider, Fairy, Giant, Goblin, Imp, Salamander};
        for model in [
            Giant, Goblin, Drider, Fairy, Imp, DarkElf, BileDemon, Salamander,
        ] {
            for woman in [false, true] {
                let look = Look::with_choice(model, 7, Some(Variant { woman, ..default() }));
                let native = Outfit::worn(&look);
                assert_eq!(native.sleeve(look.skin), look.skin, "{model:?}");
                match model {
                    Imp if woman => assert_eq!(native.bodice.cover, Cover::Bikini),
                    Giant | Goblin if woman => assert_eq!(native.bodice.cover, Cover::Bikini),
                    Salamander | BileDemon => {
                        let dyed = look
                            .clone()
                            .liveried(Some(tor_protocol::livery::Livery::ROYAL));
                        assert_eq!(Outfit::worn(&dyed).seat(look.skin), look.skin);
                        assert!(native.skirt.is_none());
                    }
                    Fairy => assert!(matches!(
                        native.details.hip,
                        Some(HipDecoration::Leaves { .. })
                    )),
                    Drider => {
                        if woman {
                            assert_eq!(native.bodice.straps, Straps::Sweetheart);
                            assert_eq!(native.bodice.edge, look.trim);
                        }
                        assert!(matches!(
                            native.torso_ornament,
                            Some(TorsoOrnament::Harness { .. })
                        ));
                        assert!(matches!(
                            native.trimmings.waist,
                            Some(Waist::Pointed { .. })
                        ));
                    }
                    DarkElf => assert!(matches!(
                        native.feet,
                        Feet::Boots(Boots { buckles: true, .. })
                    )),
                    _ => assert!(matches!(
                        native.torso_ornament,
                        Some(TorsoOrnament::Harness { .. })
                    )),
                }
                if model == Imp {
                    assert!(native.skirt.unwrap().panel.is_some() && native.pouch.is_some());
                }
                let armored = look.equipped(Equipment {
                    body: Some(BodyItem::RingMail),
                    ..default()
                });
                assert!(Outfit::worn(&armored).torso_ornament.is_none(), "{model:?}");
                assert_eq!(Outfit::worn(&armored.equipped(default())), native);
            }
        }
    }

    #[test]
    fn native_monster_cuts_preserve_the_wrap_and_frame_medusas_crown() {
        for model in [
            CreatureModel::Medusa,
            CreatureModel::Ghost,
            CreatureModel::SolidGhost,
        ] {
            let costume = |woman| {
                compose(&Look::with_choice(
                    model,
                    18,
                    Some(Variant { woman, ..default() }),
                ))
                .bodice
            };
            let female = costume(true);
            if model == CreatureModel::Medusa {
                assert_eq!(female.cut, Neckline::COURT);
                assert_eq!(costume(false).cut, Neckline::Closed);
            } else {
                assert_eq!(female.cut, Neckline::WRAP);
                assert_eq!(costume(false).cut, Neckline::SPLIT);
                assert!(female.edge.y - female.edge.x > 0.2);
            }
        }
    }

    #[test]
    fn zombie_repair_crosses_the_existing_torn_hem_on_a_diagonal() {
        for woman in [false, true] {
            let look = Look::with_choice(
                CreatureModel::Zombie,
                18,
                Some(Variant { woman, ..default() }),
            );
            let skirt = Composition::resolve(&look).outfit.skirt.unwrap();
            let dye = |x, y| skirt.pattern.paint(skirt.color, Vec3::new(x, y, 0.14));
            assert_eq!(dye(0., 0.), skirt.color);
            assert!(dye(-0.16, -0.13).y > 2. * dye(0.16, -0.13).y);
            assert!(dye(0., -0.25).y > skirt.color.y);
        }
    }

    #[test]
    fn phantom_wrap_has_a_cool_binding_independent_of_the_wraith() {
        for model in [CreatureModel::Phantom, CreatureModel::Wraith] {
            for woman in [false, true] {
                let look = Look::with_choice(model, 18, Some(Variant { woman, ..default() }));
                let outfit = compose(&look);
                assert_eq!(
                    outfit.cuffs == Some(CuffWear::Soft(PHANTOM_BINDING)),
                    model == CreatureModel::Phantom
                );
                let edge = outfit.bodice.edge;
                if model == CreatureModel::Phantom && woman {
                    assert_eq!(outfit.bodice.cut, Neckline::WRAP);
                    assert!(edge.y > edge.x + 0.5 && edge.z > edge.y);
                } else {
                    assert_eq!(edge, look.cloth * 0.72);
                }
            }
        }
    }

    #[test]
    fn native_role_cuts_frame_the_open_front_without_crossing_it() {
        for model in [
            CreatureModel::Sentinel,
            CreatureModel::RedSentinel,
            CreatureModel::BlueSentinel,
            CreatureModel::Scout,
            CreatureModel::Human,
        ] {
            for build in 0..3 {
                let outfit = |woman| {
                    compose(&Look::with_choice(
                        model,
                        18,
                        Some(Variant {
                            woman,
                            build,
                            ..default()
                        }),
                    ))
                };
                let open = outfit(true);
                assert!(matches!(open.bodice.cut, Neckline::Plunge { .. }));
                assert!(open.bodice.lacing.is_none());
                assert_eq!(open.bodice.support, Support::Structured);
                assert_eq!(outfit(false).bodice.cut, Neckline::Closed);
                if matches!(model, CreatureModel::Human | CreatureModel::Scout) {
                    assert!(matches!(
                        open.outer,
                        Some(Outer::Shell {
                            underbust: true,
                            opening: ShellOpening::Closed,
                            ..
                        })
                    ));
                    assert!(open.bodice.edge.length() > open.tunic.length());
                    assert!(open.neck_drape.is_some());
                } else {
                    assert_eq!(open.outer, Some(Outer::Cuirass));
                    assert_eq!(open.bodice.edge, GILT);
                    assert_eq!(open.skirt.unwrap().trim, Some(GILT));
                }
            }
        }
    }

    #[test]
    fn native_caster_sash_replaces_generic_leather_belt() {
        for woman in [false, true] {
            for build in 0..3 {
                let look = Look::with_choice(
                    CreatureModel::Mage,
                    7,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let outfit = compose(&look);
                assert!(outfit.robe.is_some());
                assert!(matches!(
                    outfit.torso_ornament,
                    Some(TorsoOrnament::Placket { .. })
                ));
                assert!(!outfit.belt, "the caster sash owns the waistband; no second leather belt woman={woman} build={build}");
            }
        }
    }

    #[test]
    fn ordinary_native_belts_remain_with_their_pouches() {
        for model in [CreatureModel::Human, CreatureModel::Scout] {
            for woman in [false, true] {
                let look = Look::with_choice(model, 7, Some(Variant { woman, ..default() }));
                let outfit = compose(&look);
                assert!(outfit.robe.is_none());
                assert!(outfit.pouch.is_some());
                assert!(outfit.belt);
            }
        }
    }
}
