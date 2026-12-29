//! Dye the authored pattern before slot replacement. The owner of a garment
//! supplies its finish, so a captured piece never borrows a wearer's palette.
use super::super::geometry::insignia::{metal, rgb};
use super::*;
use tor_protocol::livery::Livery;

/// Keep the cloth, lining, trim and hide channels independent. A partial
/// finish must not replace unrelated colors or create new garment layers.
pub(super) fn preset(mut outfit: Outfit, look: &Look) -> Outfit {
    let Some(dye) = look.livery else {
        return outfit;
    };
    // The guard has its own tailored tabard. Stone and fur are anatomy.
    if !dresses(look) {
        return outfit;
    }
    let lining = dye.secondary.map(rgb);
    let trim = dye.trim.map(rgb);
    let leather = dye.leather.map(rgb);
    // Resolve the preset before composition replaces the boots or leg
    // armor. Captured footwear carries an independent item finish.
    match &mut outfit.feet {
        Feet::Boots(Boots {
            material,
            color: Pigment::Fixed(color),
            ..
        }) => {
            let finish = if *material == BootMaterial::Plate {
                dye.metal.map(metal)
            } else {
                leather
            };
            *color = finish.unwrap_or(*color);
        }
        Feet::Shoes(shoes) => {
            // Only the straps and sole of a sandal take this pigment.
            let finish = match look.wardrobe {
                Wardrobe::Maiden | Wardrobe::Witch => leather,
                Wardrobe::Princess => lining,
                Wardrobe::Goddess
                | Wardrobe::Pharaoh
                | Wardrobe::Genie
                | Wardrobe::Juliet
                | Wardrobe::RoyalPrincess
                | Wardrobe::RoyalBride => trim,
                _ => None,
            };
            shoes.color = finish.unwrap_or(shoes.color);
        }
        Feet::Bare(_) | Feet::Boots(_) => {}
    }
    match &mut outfit.hands {
        Handwear::Plate(color) => *color = dye.metal.map(metal).unwrap_or(*color),
        Handwear::Soft(color) => *color = leather.unwrap_or(*color),
        Handwear::Bare(_) => {}
    }
    if look.style == Style::Sentinel && look.outfit.is_none() {
        // Replacing articulated plate exposes the tunic at the arms. A
        // separately equipped shirt still replaces this base in composition.
        if look
            .equipment
            .body
            .is_some_and(|armor| !armor.articulated_limbs())
        {
            outfit.tunic = dye.primary.map_or(outfit.tunic, rgb);
        }
        return outfit;
    }
    let field = dye.primary.map(rgb);
    let accents = trim.or(lining);
    // Retain pale bridal satin and use the house colors on the brocade,
    // contrast lining and stones. A vampire's velvet stays shadowed.
    let bridal = look.wardrobe == Wardrobe::RoyalBride;
    let dark = matches!(
        look.wardrobe,
        Wardrobe::VampireNoble | Wardrobe::Necromancer
    ) || (look.outfit.is_none() && matches!(look.style, Style::Vampire | Style::Wraith));
    let cloth = if bridal {
        None
    } else {
        field.map(|c| if dark { c * 0.62 } else { c })
    };
    let binding = if bridal { field.or(accents) } else { accents };
    if let Some(Outer::Shell {
        color,
        leather: hide,
        peplum,
        ..
    }) = &mut outfit.outer
    {
        let coat = if *hide { leather } else { cloth };
        if let Some(value) = coat {
            *color = value;
            if let Some(hem) = peplum {
                hem.color = value * 0.90;
            }
        }
        if let Some(hem) = peplum {
            tint(&mut hem.trim, binding);
        }
    }
    // The waistcoat contrasts with the outer coat. Leather jerkins leave
    // the tunic as the main swatch, including through the open neckline.
    let tunic = if matches!(outfit.outer, Some(Outer::Shell { leather: false, .. })) {
        lining.or(cloth)
    } else {
        cloth
    };
    outfit.tunic = tunic.unwrap_or(outfit.tunic);
    outfit.bodice.edge = binding.unwrap_or(outfit.bodice.edge);
    outfit.collar_edge = binding.unwrap_or(outfit.collar_edge);
    tint(&mut outfit.bodice.lacing, lining);
    tint(&mut outfit.armhole_edge, binding);
    brocade(&mut outfit.bodice.pattern, binding);
    if let Some(robe) = &mut outfit.robe {
        robe.color = cloth.unwrap_or(robe.color);
        robe.trim = binding.unwrap_or(robe.trim);
    }
    if let Some(cape) = &mut outfit.cloak {
        cape.exterior = cloth.map_or(cape.exterior, |c| c * 0.8);
        cape.lining = lining.unwrap_or(cape.lining);
        tint(&mut cape.embroidery, trim);
    }
    if let Some(skirt) = &mut outfit.skirt {
        skirt.color = cloth.unwrap_or(skirt.color);
        tint(&mut skirt.trim, binding);
        brocade(&mut skirt.pattern, binding);
        if let Some((panel, _)) = &mut skirt.panel {
            *panel = lining.unwrap_or(*panel);
        }
        for layer in skirt.layers.iter_mut().flatten() {
            layer.color = lining.unwrap_or(layer.color);
            tint(&mut layer.trim, binding);
            brocade(&mut layer.pattern, binding);
        }
    }
    if let Some(drape) = &mut outfit.neck_drape {
        drape.color = if drape.hood_mount.is_some() {
            cloth
        } else {
            lining
        }
        .unwrap_or(drape.color);
    }
    match &mut outfit.head {
        Headwear::Hood { color, .. } | Headwear::HoodDown(color) | Headwear::FoldedCap(color) => {
            *color = cloth.unwrap_or(*color)
        }
        Headwear::Tricorn { color, trim } | Headwear::WitchHat { color, band: trim } => {
            *color = cloth.unwrap_or(*color);
            *trim = binding.unwrap_or(*trim);
        }
        Headwear::Circlet { color, gem, .. } => {
            *color = trim.unwrap_or(*color);
            tint(gem, field);
        }
        Headwear::LeafCrown(leaves) => *leaves = field.unwrap_or(*leaves),
        Headwear::FlowerSprig { leaf, trim: edge } => {
            *leaf = field.unwrap_or(*leaf);
            *edge = trim.unwrap_or(*edge);
        }
        Headwear::Wreath(leaves) => *leaves = trim.unwrap_or(*leaves),
        Headwear::Crown { metal, gem } => {
            *metal = trim.unwrap_or(*metal);
            *gem = field.unwrap_or(*gem);
        }
        Headwear::Diadem {
            metal: plate,
            trim: binding,
            ..
        } => {
            *plate = dye.metal.map_or(*plate, metal);
            *binding = trim.unwrap_or(*binding);
        }
        Headwear::WingedHelm {
            metal: plate,
            feathers,
        } => {
            *plate = dye.metal.map_or(*plate, metal);
            *feathers = field.unwrap_or(*feathers);
        }
        Headwear::Veiled { cap, veil } => {
            *cap = cloth.unwrap_or(*cap);
            *veil = lining.unwrap_or(*veil);
        }
        _ => {}
    }
    dye_trimmings(&mut outfit.trimmings, field, lining, trim, leather);
    if let Some(horns) = &mut outfit.trimmings.horn_adornment {
        horns.weight = dye.metal.map_or(horns.weight, metal);
    }
    if outfit.trimmings.plate_shoulder_mount {
        tint(&mut outfit.trimmings.peaks, dye.metal.map(metal));
    }
    if let Some(regalia) = &mut outfit.regalia {
        regalia.metal = trim.unwrap_or(regalia.metal);
        regalia.gem = field.unwrap_or(regalia.gem);
    }
    if let Some(veil) = &mut outfit.veil {
        veil.trim = binding.unwrap_or(veil.trim);
        veil.gem = field.unwrap_or(veil.gem);
    }
    if let Some(heraldry) = &mut outfit.trimmings.heraldry {
        heraldry.field = field.unwrap_or(heraldry.field);
        heraldry.edge = trim.unwrap_or(heraldry.edge);
        heraldry.emblem = lining.unwrap_or(heraldry.emblem);
    }
    match &mut outfit.arms {
        Arms::Styled(sleeve) => {
            sleeve.color = cloth.unwrap_or(sleeve.color);
            tint(&mut sleeve.puff_lining, lining);
            tint(&mut sleeve.flare, binding);
        }
        Arms::Sleeves(color) => *color = cloth.unwrap_or(*color),
        Arms::Bare | Arms::Plate => {}
    }
    match &mut outfit.cuffs {
        Some(CuffWear::Soft(color)) => *color = binding.unwrap_or(*color),
        Some(CuffWear::Metal(color)) => {
            // Plate-mounted cuffs retain their authored house binding when
            // no metal is specified, as before. Independent bracers use
            // metal rather than the neighboring cloth's trim.
            *color = if outfit.arms == Arms::Plate {
                binding.unwrap_or(*color)
            } else {
                dye.metal.map(metal).unwrap_or(*color)
            };
        }
        None => {}
    }
    match &mut outfit.details.forearm_bindings {
        Some(ForearmBindings::Leather {
            leather: hide,
            metal: studs,
            ..
        }) => {
            *hide = leather.unwrap_or(*hide);
            *studs = dye.metal.map(metal).or(trim).unwrap_or(*studs);
        }
        Some(ForearmBindings::LeafFan { leaf, trim: edge }) => {
            *leaf = field.unwrap_or(*leaf);
            *edge = trim.unwrap_or(*edge);
        }
        None => {}
    }
    tint(&mut outfit.details.shoulder_discs, trim);
    match &mut outfit.details.shoulder_sleeve {
        Some(ShoulderSleeve::LeafCap { leaf, trim: edge }) => {
            *leaf = field.unwrap_or(*leaf);
            *edge = trim.unwrap_or(*edge);
        }
        Some(ShoulderSleeve::Drape { trim: edge, .. }) => {
            *edge = trim.unwrap_or(*edge);
        }
        None => {}
    }
    tint(&mut outfit.details.sleeve_tatters, cloth);
    if let Some(RearBeltAccessory::BoltCase { leather: hide, metal }) =
        &mut outfit.details.rear_belt
    {
        *hide = leather.unwrap_or(*hide);
        *metal = trim.unwrap_or(*metal);
    }
    if let Some(BackAccessory::MinerSack { leather: hide, stitch, metal }) =
        &mut outfit.details.back_accessory
    {
        *hide = leather.unwrap_or(*hide);
        *stitch = lining.unwrap_or(*stitch);
        *metal = trim.unwrap_or(*metal);
    }
    if let Some(pouch) = &mut outfit.pouch {
        pouch.color = leather.unwrap_or(pouch.color);
    }
    if let Some(baldric) = &mut outfit.baldric {
        baldric.color = leather.unwrap_or(baldric.color);
    }
    match &mut outfit.details.hip {
        Some(HipDecoration::Loincloth {
            cloth: fabric,
            edge,
            ring,
        }) => {
            *fabric = cloth.unwrap_or(*fabric);
            *edge = lining.unwrap_or(*edge);
            *ring = trim.unwrap_or(*ring);
        }
        Some(HipDecoration::TornHem { cloth: fabric, .. }) => *fabric = cloth.unwrap_or(*fabric),
        Some(HipDecoration::HideTails { cloth, .. }) => *cloth = field.unwrap_or(*cloth),
        Some(HipDecoration::PickApron { hide, ink }) => {
            *hide = leather.unwrap_or(*hide);
            *ink = trim.unwrap_or(*ink);
        }
        Some(HipDecoration::RaggedApron {
            cloth: fabric,
            apron,
        }) => {
            *fabric = cloth.unwrap_or(*fabric);
            *apron = leather.unwrap_or(*apron);
        }
        Some(HipDecoration::BucklePouch { metal, pouch }) => {
            *metal = trim.unwrap_or(*metal);
            *pouch = leather.unwrap_or(*pouch);
        }
        Some(HipDecoration::Leaves {
            cloth: leaves,
            trim: edge,
        }) => {
            *leaves = field.map_or(*leaves, |color| color * 0.78);
            *edge = binding.unwrap_or(*edge);
        }
        _ => {}
    }
    match &mut outfit.torso_ornament {
        Some(TorsoOrnament::KnottedSash { sash, scarf }) => {
            *sash = lining.unwrap_or(*sash);
            tint(scarf, lining);
        }
        Some(TorsoOrnament::Placket { color }) => *color = lining.unwrap_or(*color),
        Some(TorsoOrnament::Harness {
            strap,
            ring,
            shoulder_straps,
        }) => {
            *strap = leather.unwrap_or(*strap);
            *ring = trim.unwrap_or(*ring);
            tint(shoulder_straps, leather);
        }
        Some(TorsoOrnament::CrossStraps {
            leather: strap,
            metal,
        }) => {
            *strap = leather.unwrap_or(*strap);
            *metal = trim.unwrap_or(*metal);
        }
        Some(TorsoOrnament::RivetedVest { strap, rivets }) => {
            *strap = leather.unwrap_or(*strap);
            *rivets = dye.metal.map_or(*rivets, metal);
        }
        Some(TorsoOrnament::HighCollar {
            collar,
            pads,
            buttons,
            ..
        }) => {
            *collar = field.unwrap_or(*collar);
            *pads = cloth.unwrap_or(*pads);
            *buttons = trim.unwrap_or(*buttons);
        }
        Some(TorsoOrnament::Corset { metal, gem }) => {
            *metal = trim.unwrap_or(*metal);
            *gem = field.unwrap_or(*gem);
        }
        Some(TorsoOrnament::StockAndButtons { belt, buttons, .. }) => {
            *belt = leather.unwrap_or(*belt);
            *buttons = trim.unwrap_or(*buttons);
        }
        Some(TorsoOrnament::LacedFront { cord }) => *cord = binding.unwrap_or(*cord),
        Some(TorsoOrnament::StitchedFront { thread }) => *thread = binding.unwrap_or(*thread),
        Some(TorsoOrnament::LeafBodice { leaves, pin }) => {
            *leaves = field.unwrap_or(*leaves);
            *pin = trim.unwrap_or(*pin);
        }
        Some(TorsoOrnament::VineScrolls {
            thread,
            court_collar,
        }) => {
            *thread = trim.unwrap_or(*thread);
            tint(court_collar, field);
        }
        Some(TorsoOrnament::NeckBandAndDisc { metal }) => *metal = trim.unwrap_or(*metal),
        None => {}
    }
    outfit
}

// Keep the setting and inset distinct. Where a dark band sits against
// the skin, reserve the bright trim for the stone itself.
fn dye_trimmings(
    pieces: &mut Trimmings,
    field: Option<Vec3>,
    lining: Option<Vec3>,
    trim: Option<Vec3>,
    leather: Option<Vec3>,
) {
    if let Some(fringe) = &mut pieces.shoulders {
        match fringe.kind {
            FringeKind::Leaves => {
                fringe.color = field.unwrap_or(fringe.color);
                fringe.accent = trim.unwrap_or(fringe.accent);
            }
            FringeKind::Feathers => fringe.accent = trim.unwrap_or(fringe.accent),
            FringeKind::Fur => {}
        }
    }
    if let Some(garter) = &mut pieces.garter {
        garter.color = leather.unwrap_or(garter.color);
    }
    tint(&mut pieces.armlets, trim);
    tint(&mut pieces.bracelets, trim);
    if let Some(binding) = &mut pieces.calf_bindings {
        match binding {
            CalfBindings::Bands { leather: color } => *color = leather.unwrap_or(*color),
            CalfBindings::StuddedWrap {
                leather: color,
                metal,
            } => {
                *color = leather.unwrap_or(*color);
                *metal = trim.unwrap_or(*metal);
            }
        }
    }
    if let Some(earrings) = &mut pieces.earrings {
        match earrings {
            Earrings::GemDrops { metal, gem } => {
                *metal = trim.unwrap_or(*metal);
                *gem = field.unwrap_or(*gem);
            }
            Earrings::Drops { metal }
            | Earrings::Hoops { metal }
            | Earrings::SizedHoops { metal, .. } => *metal = trim.unwrap_or(*metal),
        }
    }
    if let Some(FaceJewelry::NoseRing { metal, .. }) = &mut pieces.face_jewelry {
        *metal = trim.unwrap_or(*metal);
    }
    if let Some(horns) = &mut pieces.horn_adornment {
        horns.band = trim.unwrap_or(horns.band);
    }
    match &mut pieces.neck {
        Some(
            Neck::Collar {
                metal,
                beads: stone,
            }
            | Neck::Pendant { metal, gem: stone },
        ) => {
            *metal = trim.unwrap_or(*metal);
            *stone = field.unwrap_or(*stone);
        }
        Some(Neck::Jewel { band, gem }) => {
            *band = field.unwrap_or(*band);
            *gem = trim.unwrap_or(*gem);
        }
        Some(Neck::Teeth { cord }) => *cord = leather.unwrap_or(*cord),
        Some(Neck::Choker(band) | Neck::Stand(band)) => *band = lining.unwrap_or(*band),
        None => {}
    }
    match &mut pieces.waist {
        Some(Waist::Jeweled { metal, gem }) => {
            *metal = trim.unwrap_or(*metal);
            *gem = field.unwrap_or(*gem);
        }
        Some(Waist::Coins(metal) | Waist::Crossed(metal)) => *metal = trim.unwrap_or(*metal),
        Some(Waist::Sash(sash)) => *sash = lining.unwrap_or(*sash),
        Some(Waist::Pointed { color, edge }) => {
            *color = lining.unwrap_or(*color);
            *edge = trim.unwrap_or(*edge);
        }
        None => {}
    }
}

fn tint(target: &mut Option<Vec3>, dye: Option<Vec3>) {
    if let (Some(color), Some(new)) = (target, dye) {
        *color = new;
    }
}

fn brocade(pattern: &mut Pattern, dye: Option<Vec3>) {
    if let (Pattern::Brocade { thread, .. }, Some(new)) = (pattern, dye) {
        *thread = new;
    }
}

pub(super) fn shirt(outfit: &mut Outfit, dye: Livery) {
    if let Some(field) = dye.primary.map(rgb) {
        outfit.tunic = field;
        if let Arms::Styled(sleeve) = &mut outfit.arms {
            sleeve.color = field;
        }
    }
    if let Some(trim) = dye.trim.or(dye.secondary).map(rgb) {
        outfit.bodice.edge = trim;
        outfit.collar_edge = trim;
    }
}

pub(super) fn panel(skirt: &mut Skirt, item: BodyItem, dye: Livery) {
    let backing = match item {
        BodyItem::Leather | BodyItem::StuddedLeather | BodyItem::RingMail => dye.leather.map(rgb),
        _ => dye.metal.map(metal),
    };
    skirt.color = backing.unwrap_or(skirt.color);
    tint(&mut skirt.trim, dye.trim.map(rgb));
    // Sew the contrasting central cloth into the free panel. The previous
    // skirt may still occupy the layer beneath it and keeps its own dyes.
    if let Some(field) = dye.primary {
        skirt.panel = Some((rgb(field), 0.072));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wearer(model: CreatureModel, woman: bool) -> Look {
        Look::with_choice(model, 42, Some(Variant { woman, ..default() }))
    }

    #[test]
    fn faction_dye_keeps_authored_cuts_and_skin_across_the_wardrobe() {
        for woman in [false, true] {
            for wardrobe in Wardrobe::ALL {
                let plain = wearer(CreatureModel::Human, woman).dressed(wardrobe);
                let native = Outfit::worn(&plain);
                let dyed = plain.clone().liveried(Some(Livery::ROYAL));
                let outfit = Outfit::worn(&dyed);
                assert_ne!(outfit, native, "{wardrobe:?} {woman}");
                assert_eq!(outfit.bodice.cut, native.bodice.cut);
                assert_eq!(outfit.bodice.straps, native.bodice.straps);
                assert_eq!(
                    outfit.skirt.map(|s| (s.length, s.split, s.fullness)),
                    native.skirt.map(|s| (s.length, s.split, s.fullness))
                );
                if matches!(native.hands, Handwear::Bare(_)) {
                    assert_eq!(outfit.hands, native.hands);
                }
                assert_eq!(
                    outfit.legs, native.legs,
                    "leave hose, trousers and skin alone"
                );
                assert_eq!(Outfit::worn(&dyed.liveried(None)), native);
            }
        }
    }

    #[test]
    fn accessory_metals_and_stones_use_separate_channels() {
        let dye = Livery::ROYAL;
        let field = rgb(dye.primary.unwrap());
        let rim = rgb(dye.trim.unwrap());
        for wardrobe in [Wardrobe::Pharaoh, Wardrobe::Genie] {
            let look = wearer(CreatureModel::Human, true).dressed(wardrobe);
            let base = Outfit::worn(&look);
            let outfit = Outfit::worn(&look.clone().liveried(Some(dye)));
            assert!(
                matches!(outfit.head, Headwear::Circlet { color, gem: Some(stone), .. }
                if color == rim && stone == field)
            );
            let trim_only = Outfit::worn(&look.liveried(Some(Livery {
                trim: dye.trim,
                ..default()
            })));
            let Headwear::Circlet { gem, broad, .. } = base.head else {
                unreachable!()
            };
            assert_eq!(
                trim_only.head,
                Headwear::Circlet {
                    color: rim,
                    gem,
                    broad
                }
            );
            if wardrobe == Wardrobe::Pharaoh {
                assert!(
                    matches!(outfit.trimmings.neck, Some(Neck::Collar {metal, beads})
                    if metal == rim && beads == field)
                );
            } else {
                assert_eq!(outfit.trimmings.waist, Some(Waist::Coins(rim)));
            }
        }
        let fey = Outfit::worn(&wearer(CreatureModel::Nymph, true).liveried(Some(dye)));
        assert_eq!(fey.head, Headwear::LeafCrown(field));
        let fairy = Outfit::worn(&wearer(CreatureModel::Fairy, true).liveried(Some(dye)));
        assert_eq!(
            fairy.head,
            Headwear::FlowerSprig {
                leaf: field,
                trim: rim,
            }
        );
        let small = Outfit::worn(&wearer(CreatureModel::Leprechaun, false).liveried(Some(dye)));
        let hide = rgb(dye.leather.unwrap());
        assert!(
            matches!(small.details.hip, Some(HipDecoration::BucklePouch {metal,pouch})
            if metal == rim && pouch == hide)
        );
        assert!(
            matches!(small.torso_ornament, Some(TorsoOrnament::StockAndButtons {buttons,belt,..})
            if buttons == rim && belt == hide)
        );
    }

    #[test]
    fn guard_under_light_armor_keeps_uniform_sleeves_until_a_shirt_replaces_them() {
        for woman in [false, true] {
            let guard = wearer(CreatureModel::Sentinel, woman).liveried(Some(Livery::ROYAL));
            let mut gear = Equipment::default();
            gear.select_finished("leather", Some(Livery::VERDANT))
                .unwrap();
            let light = Outfit::worn(&guard.clone().equipped(gear));
            assert_eq!(
                light.arms,
                Arms::Sleeves(rgb(Livery::ROYAL.primary.unwrap()))
            );
            gear.select_finished("t-shirt", Some(Livery::CRIMSON))
                .unwrap();
            let replaced = Outfit::worn(&guard.equipped(gear));
            assert_eq!(replaced.tunic, rgb(Livery::CRIMSON.primary.unwrap()));
            assert_ne!(replaced.arms, light.arms);
        }
    }

    #[test]
    fn robe_and_captured_equipment_keep_separate_palettes() {
        let mage = wearer(CreatureModel::Mage, true).liveried(Some(Livery::ROYAL));
        let base = Outfit::worn(&mage);
        let robe = base.robe.unwrap();
        assert_eq!(robe.color, rgb(Livery::ROYAL.primary.unwrap()));
        assert_eq!(robe.color, base.tunic);
        assert_eq!(robe.trim, rgb(Livery::ROYAL.trim.unwrap()));
        let mut gear = Equipment::default();
        gear.select("t-shirt").unwrap();
        gear.select("boots").unwrap();
        gear.select("cloak").unwrap();
        let plain = Outfit::worn(&mage.clone().equipped(gear));
        assert_eq!(plain.tunic, shirts::ShirtAppearance::TShirt.color(true));
        gear.finishes.shirt = Some(Livery::VERDANT);
        gear.finishes.back = Some(Livery::CRIMSON);
        gear.finishes.feet = Some(Livery::OBSIDIAN);
        let worn = Outfit::worn(&mage.equipped(gear));
        assert_eq!(worn.tunic, rgb(Livery::VERDANT.primary.unwrap()));
        assert_eq!(
            worn.cloak.unwrap().exterior,
            rgb(Livery::CRIMSON.primary.unwrap())
        );
        assert_eq!(
            worn.boot(Vec3::ZERO),
            rgb(Livery::OBSIDIAN.leather.unwrap())
        );
    }

    #[test]
    fn wardrobe_finishes_follow_footwear_and_shoulder_materials() {
        let dye = Livery::VERDANT;
        let steel = metal(dye.metal.unwrap());
        let trim = rgb(dye.trim.unwrap());
        let leather = rgb(dye.leather.unwrap());
        let field = rgb(dye.primary.unwrap());
        for woman in [false, true] {
            let base = wearer(CreatureModel::Human, woman);
            for style in [Wardrobe::Knight, Wardrobe::Paladin, Wardrobe::Valkyrie] {
                let plain = base.clone().dressed(style);
                let hide = Livery {
                    leather: dye.leather,
                    ..default()
                };
                assert_eq!(
                    Outfit::worn(&plain.clone().liveried(Some(hide))).feet,
                    Outfit::worn(&plain).feet
                );
                let plate = Livery {
                    metal: dye.metal,
                    ..default()
                };
                let fitted = Outfit::worn(&plain.clone().liveried(Some(plate)));
                assert_eq!(fitted.boot(Vec3::ZERO), steel);
                if style == Wardrobe::Valkyrie {
                    assert_eq!(fitted.trimmings.peaks, Some(steel));
                    let wing = Outfit::worn(&plain.liveried(Some(dye)))
                        .trimmings
                        .shoulders
                        .unwrap();
                    assert_eq!(wing.accent, trim);
                    assert_eq!(
                        wing.color,
                        Outfit::worn(&base.clone().dressed(style))
                            .trimmings
                            .shoulders
                            .unwrap()
                            .color
                    );
                }
            }
            let dressed = |style| Outfit::worn(&base.clone().dressed(style).liveried(Some(dye)));
            for style in [
                Wardrobe::Goddess,
                Wardrobe::Pharaoh,
                Wardrobe::Genie,
                Wardrobe::Juliet,
            ] {
                assert_eq!(dressed(style).boot(Vec3::ZERO), trim);
            }
            assert_eq!(dressed(Wardrobe::Maiden).boot(Vec3::ZERO), leather);
            assert_eq!(
                dressed(Wardrobe::Jungle).trimmings.garter.unwrap().color,
                leather
            );
            let leaves = dressed(Wardrobe::Druid).trimmings.shoulders.unwrap();
            assert_eq!((leaves.color, leaves.accent), (field, trim));
            assert_eq!(
                dressed(Wardrobe::Barbarian).trimmings.shoulders,
                Outfit::worn(&base.clone().dressed(Wardrobe::Barbarian))
                    .trimmings
                    .shoulders
            );
        }
    }

    #[test]
    fn faction_finishes_preserve_glove_and_boot_recipes() {
        use crate::creatures::geometry::{
            equipment_footwear::FootwearAppearance, equipment_gloves::GloveAppearance,
        };
        let wearer = wearer(CreatureModel::Scout, true).liveried(Some(Livery::ROYAL));
        for gloves in GloveAppearance::ALL {
            let mut gear = Equipment::default();
            gear.select(gloves.name()).unwrap();
            gear.finishes.hands = Some(Livery::CRIMSON);
            let worn = Outfit::worn(&wearer.clone().equipped(gear));
            assert_eq!(
                worn.hands,
                Handwear::Soft(gloves.dyed_color(gear.finishes.hands))
            );
            assert_ne!(worn.hands, Handwear::Soft(gloves.color()));
        }
        for boots in FootwearAppearance::ALL {
            let mut gear = Equipment::default();
            gear.select(boots.name()).unwrap();
            gear.finishes.feet = Some(Livery::CRIMSON);
            let worn = Outfit::worn(&wearer.clone().equipped(gear));
            assert_eq!(worn.boot(Vec3::ZERO), boots.colors(gear.finishes.feet).0);
            assert_eq!(boots.colors(None), (boots.color(), boots.trim()));
        }
    }

    #[test]
    fn partial_leather_finish_never_tints_exposed_skin_or_cloth() {
        for model in [
            CreatureModel::Human,
            CreatureModel::Scout,
            CreatureModel::Zombie,
            CreatureModel::Medusa,
        ] {
            let look = wearer(model, true);
            let before = Outfit::worn(&look);
            let after = Outfit::worn(&look.liveried(Some(Livery {
                leather: Livery::CRIMSON.leather,
                ..default()
            })));
            assert_eq!(before.tunic, after.tunic);
            assert_eq!(before.bodice.cut, after.bodice.cut);
            if matches!(
                before.feet,
                Feet::Boots(Boots {
                    color: Pigment::Skin(_),
                    ..
                })
            ) {
                assert_eq!(before.feet, after.feet);
            }
        }
    }
}
