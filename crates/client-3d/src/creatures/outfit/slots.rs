//! Client-side visual construction sites and ownership, not permission to equip.
use super::equipment::{BackItem, BodyItem, Equipment, FootItem, HeadItem};
use super::outerwear::{OuterwearCut, OuterwearHood};
use super::*;
use crate::creatures::geometry::{
    equipment_footwear::FootwearAppearance, equipment_gloves::GloveAppearance,
    equipment_headwear::HeadwearKind,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Slot {
    InnerTop,
    OuterTop,
    TorsoPlate,
    Sleeves,
    ArmPlate,
    ShoulderArmor,
    Trousers,
    ThighPlate,
    KneePlate,
    WaistPanels,
    Skirt,
    Peplum,
    Cape,
    Robe,
    Apron,
    Wrap,
    Head,
    Veil,
    HoodCollar,
    Scarf,
    Earrings,
    FaceJewelry,
    HornAdornment,
    Necklace,
    Hands,
    Feet,
    BootTrim,
    CalfBindings,
    ArmholeTrim,
    TorsoTrim,
    Regalia,
    Cuffs,
    ForearmBinding,
    ShoulderFringe,
    ShoulderSleeve,
    ShoulderDisc,
    ShoulderPeaks,
    Armlets,
    Bracelets,
    Heraldry,
    Waist,
    Belt,
    Baldric,
    Pouch,
    Garter,
    HipDetail,
    ForearmCloth,
    RearBelt,
    FrontBeltPanel,
    RearBeltPanel,
    BackAccessory,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Slots(u64);

impl Slots {
    fn of(slots: &[Slot]) -> Self {
        let mut result = Self::default();
        for &slot in slots {
            result.add(slot);
        }
        result
    }

    pub(super) fn has(self, slot: Slot) -> bool {
        self.0 & (1 << slot as u8) != 0
    }

    fn add(&mut self, slot: Slot) {
        self.0 |= 1 << slot as u8;
    }

    fn join(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    fn common(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }
}

/// A recipe's identity is distinct from the sites it occupies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GearPiece {
    Shirt(shirts::ShirtAppearance),
    Body(BodyItem),
    Head(HeadItem),
    Hands(GloveAppearance),
    Feet(FootItem),
    Back(BackItem),
}

#[derive(Clone, Copy, Default)]
pub(super) struct Claims {
    pub(super) occupied: Slots,
    replaces: Slots,
    covers: Slots,
}

impl Claims {
    fn new(occupied: &[Slot], replaces: &[Slot], covers: &[Slot]) -> Self {
        Self {
            occupied: Slots::of(occupied),
            replaces: Slots::of(replaces),
            covers: Slots::of(covers),
        }
    }

    pub(super) fn merge(&mut self, other: Self) {
        self.occupied = self.occupied.join(other.occupied);
        self.replaces = self.replaces.join(other.replaces);
        self.covers = self.covers.join(other.covers);
    }
}

impl GearPiece {
    pub(super) fn parse(name: &str) -> Option<Self> {
        GloveAppearance::parse(name)
            .map(Self::Hands)
            .or_else(|| {
                outerwear::OuterwearAppearance::parse(name)
                    .map(|kind| Self::Back(BackItem::Appearance(kind)))
            })
            .or_else(|| shirts::ShirtAppearance::parse(name).map(Self::Shirt))
            .or_else(|| {
                HeadwearKind::parse(name).map(|kind| Self::Head(HeadItem::Appearance(kind)))
            })
            .or_else(|| {
                FootwearAppearance::parse(name).map(|kind| Self::Feet(FootItem::Appearance(kind)))
            })
            .or_else(|| match name {
                "helm" => Some(Self::Head(HeadItem::SteelHelm)),
                "boots" => Some(Self::Feet(FootItem::LeatherBoots)),
                "cloak" => Some(Self::Back(BackItem::TravelCloak)),
                _ => BodyItem::NAMES
                    .iter()
                    .find_map(|&(label, item)| (label == name).then_some(Self::Body(item))),
            })
    }

    pub(super) fn claims(self) -> Claims {
        use Slot::*;
        match self {
            Self::Shirt(_) => Claims::new(
                &[InnerTop, Sleeves],
                &[
                    InnerTop,
                    OuterTop,
                    TorsoPlate,
                    Sleeves,
                    ArmPlate,
                    ShoulderArmor,
                    ShoulderSleeve,
                    ArmholeTrim,
                    TorsoTrim,
                    Cuffs,
                    ForearmBinding,
                    ForearmCloth,
                ],
                &[],
            ),
            Self::Body(body) => {
                let mut result = Claims::new(
                    &[TorsoPlate],
                    &[TorsoPlate, ArmPlate, ShoulderArmor, ThighPlate, KneePlate],
                    &[
                        TorsoTrim,
                        Regalia,
                        RearBelt,
                        FrontBeltPanel,
                        RearBeltPanel,
                        ShoulderSleeve,
                    ],
                );
                if body.tassets().is_some() {
                    result.occupied.add(WaistPanels);
                    result.replaces.add(WaistPanels);
                }
                if body.articulated_limbs() {
                    result.merge(Claims::new(
                        &[ArmPlate, ThighPlate, KneePlate],
                        &[Cuffs, ForearmBinding],
                        &[ForearmCloth, CalfBindings],
                    ));
                } else if body.bracer().is_some() {
                    result.merge(Claims::new(&[Cuffs], &[Cuffs, ForearmBinding], &[]));
                }
                if super::super::geometry::body_armor_has_shoulder_caps(body) {
                    result.merge(Claims::new(
                        &[ShoulderArmor],
                        &[],
                        &[ShoulderFringe, ShoulderDisc, ShoulderPeaks],
                    ));
                }
                result
            }
            Self::Head(item) => {
                let mut result = Claims::new(&[Head], &[Head], &[Veil, HoodCollar]);
                if item.wear().covers_ears() {
                    result.covers.add(Earrings);
                }
                if !item.wear().exposes_horn_mounts() {
                    result.covers.add(HornAdornment);
                }
                if item.wear().covers_face() {
                    result.covers.add(FaceJewelry);
                }
                result
            }
            Self::Hands(_) => Claims::new(&[Hands], &[Hands], &[ForearmBinding]),
            Self::Feet(_) => Claims::new(&[Feet], &[Feet], &[BootTrim, CalfBindings]),
            Self::Back(item) => {
                let mut claims = match item {
                    BackItem::TravelCloak => Claims::new(&[Cape], &[Cape], &[]),
                    BackItem::Appearance(kind) => match kind.recipe().cut {
                        OuterwearCut::Drape(_) => Claims::new(&[Cape], &[Cape], &[]),
                        OuterwearCut::Robe => Claims::new(&[Robe], &[Cape, Robe], &[]),
                        OuterwearCut::Apron { .. } => {
                            Claims::new(&[Apron], &[Cape], &[FrontBeltPanel])
                        }
                        OuterwearCut::Wraps { .. } => Claims::new(&[Wrap], &[Cape], &[]),
                    },
                };
                // Keep rigid rear-belt containers clear of equipped back layers.
                claims.covers.add(RearBelt);
                claims.covers.add(BackAccessory);
                if matches!(item, BackItem::Appearance(kind) if kind.has_sleeves()) {
                    claims.covers.add(ShoulderSleeve);
                    claims.covers.add(ForearmBinding);
                }
                claims
            },
        }
    }
}

struct SecondaryClaim {
    requires_free: Slots,
    claims: Claims,
}

impl SecondaryClaim {
    fn admit(self, primary: Claims) -> Claims {
        if primary.occupied.common(self.requires_free) == Slots::default() {
            self.claims
        } else {
            Claims::default()
        }
    }
}

pub(super) fn admit_hood(primary: Claims, hood: OuterwearHood) -> Claims {
    use Slot::*;
    SecondaryClaim {
        requires_free: Slots::of(&[Head]),
        claims: match hood {
            OuterwearHood::None => Claims::default(),
            OuterwearHood::Lowered => Claims::new(&[HoodCollar], &[HoodCollar], &[]),
            OuterwearHood::Raised => Claims::new(
                &[Head, HoodCollar],
                &[Head, HoodCollar],
                &[Veil, Earrings, HornAdornment],
            ),
        },
    }
    .admit(primary)
}

/// Explicitly authored, so an unrelated cape cannot disown the robe's hood.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HoodMount {
    Cape,
    Robe,
}

impl HoodMount {
    fn slot(self) -> Slot {
        match self {
            Self::Cape => Slot::Cape,
            Self::Robe => Slot::Robe,
        }
    }
}

/// The leaf skirt decoration forms its own overlapping outer panels, not a
/// belt accessory. Other hip details use their own fitted drape or mount.
fn hip_detail_slots(detail: HipDecoration) -> Slots {
    use Slot::*;
    match detail {
        HipDecoration::Leaves { .. } => Slots::of(&[WaistPanels]),
        HipDecoration::HideTails { sides, .. } => {
            let mut slots = Slots::default();
            if sides.front() {
                slots.add(FrontBeltPanel);
            }
            if sides.rear() {
                slots.add(RearBeltPanel);
            }
            slots
        }
        HipDecoration::PickApron { .. } => Slots::of(&[FrontBeltPanel]),
        HipDecoration::TunicTatters { .. }
        | HipDecoration::Loincloth { .. }
        | HipDecoration::RaggedApron { .. }
        | HipDecoration::BucklePouch { .. }
        | HipDecoration::TornHem { .. } => Slots::of(&[HipDetail]),
    }
}

/// Retain only uncovered surfaces of a paired decoration. A single-panel
/// decoration is removed rather than protruding through an equipped apron.
fn retained_hip_detail(detail: HipDecoration, removed: Slots) -> Option<HipDecoration> {
    match detail {
        HipDecoration::HideTails { cloth, sides } => sides
            .retaining(
                !removed.has(Slot::FrontBeltPanel),
                !removed.has(Slot::RearBeltPanel),
            )
            .map(|sides| HipDecoration::HideTails { cloth, sides }),
        _ if hip_detail_slots(detail).common(removed) != Slots::default() => None,
        _ => Some(detail),
    }
}

fn inventory(o: &Outfit) -> Slots {
    use Slot::*;
    let mut present = Slots::of(&[InnerTop]);
    match o.outer {
        Some(Outer::Cuirass) => present.add(TorsoPlate),
        Some(Outer::Shell { peplum, .. }) => {
            present.add(OuterTop);
            if peplum.is_some() {
                present.add(Peplum);
            }
        }
        None => {}
    }
    match o.arms {
        Arms::Plate => present = present.join(Slots::of(&[ArmPlate, ShoulderArmor])),
        Arms::Bare => {}
        _ => present.add(Sleeves),
    }
    match o.legs {
        Legs::Plate => present = present.join(Slots::of(&[ThighPlate, KneePlate])),
        Legs::Bare(_) => {}
        _ => present.add(Trousers),
    }
    for (slot, has_piece) in [
        (Skirt, o.skirt.is_some()),
        (Cape, o.cloak.is_some()),
        (Robe, o.robe.is_some()),
        (Head, o.head != Headwear::Bare),
        (
            Veil,
            o.veil.is_some() || matches!(o.head, Headwear::Veiled { .. }),
        ),
        (
            HoodCollar,
            o.neck_drape.is_some_and(|d| d.hood_mount.is_some()),
        ),
        (Scarf, o.neck_drape.is_some_and(|d| d.hood_mount.is_none())),
        (Earrings, o.trimmings.earrings.is_some()),
        (FaceJewelry, o.trimmings.face_jewelry.is_some()),
        (HornAdornment, o.trimmings.horn_adornment.is_some()),
        (Necklace, o.trimmings.neck.is_some()),
        (Hands, !matches!(o.hands, Handwear::Bare(_))),
        (Feet, !matches!(o.feet, super::Feet::Bare(_))),
        (BootTrim, o.trimmings.boot_tops.is_some()),
        (CalfBindings, o.trimmings.calf_bindings.is_some()),
        (ArmholeTrim, o.armhole_edge.is_some()),
        (TorsoTrim, o.torso_ornament.is_some()),
        (Regalia, o.regalia.is_some()),
        (Cuffs, o.cuffs.is_some()),
        (ForearmBinding, o.details.forearm_bindings.is_some()),
        (ShoulderFringe, o.trimmings.shoulders.is_some()),
        (ShoulderDisc, o.details.shoulder_discs.is_some()),
        (ShoulderSleeve, o.details.shoulder_sleeve.is_some()),
        (ShoulderPeaks, o.trimmings.peaks.is_some()),
        (Armlets, o.trimmings.armlets.is_some()),
        (Bracelets, o.trimmings.bracelets.is_some()),
        (Heraldry, o.trimmings.heraldry.is_some()),
        (Waist, o.trimmings.waist.is_some()),
        (Belt, o.belt),
        (Baldric, o.baldric.is_some()),
        (Pouch, o.pouch.is_some()),
        (RearBelt, o.details.rear_belt.is_some()),
        (BackAccessory, o.details.back_accessory.is_some()),
        (Garter, o.trimmings.garter.is_some()),
        (ForearmCloth, o.details.sleeve_tatters.is_some()),
    ] {
        if has_piece {
            present.add(slot);
        }
    }
    if let Some(detail) = o.details.hip {
        present = present.join(hip_detail_slots(detail));
    }
    present
}

#[derive(Clone, Copy)]
struct Conflicts {
    replaced: Slots,
    covered: Slots,
    lost_mount: Slots,
}

impl Conflicts {
    fn removed(self) -> Slots {
        self.replaced.join(self.covered).join(self.lost_mount)
    }
}

fn conflicts(o: &Outfit, claims: Claims) -> Conflicts {
    use Slot::*;
    let present = inventory(o);
    let mut result = Conflicts {
        replaced: claims.replaces.common(present),
        covered: claims.covers.common(present),
        lost_mount: Slots::default(),
    };
    let shoulder_mount = o.trimmings.plate_shoulder_mount.then_some(ArmPlate);
    let edges = [
        (Head, o.head_mount.map(HoodMount::slot)),
        (
            HoodCollar,
            o.neck_drape.and_then(|d| d.hood_mount).map(HoodMount::slot),
        ),
        (Peplum, Some(OuterTop)),
        (RearBelt, Some(Belt)),
        (FrontBeltPanel, Some(Belt)),
        (RearBeltPanel, Some(Belt)),
        (ShoulderFringe, shoulder_mount),
        (ShoulderPeaks, shoulder_mount),
        (Cuffs, present.has(ArmPlate).then_some(ArmPlate)),
    ];
    loop {
        let removed = result.removed();
        for (piece, parent) in edges {
            if present.has(piece)
                && !removed.has(piece)
                && parent.is_some_and(|slot| removed.has(slot))
            {
                result.lost_mount.add(piece);
            }
        }
        if removed == result.removed() {
            return result;
        }
    }
}

pub(super) fn apply_preset_conflicts(o: &mut Outfit, claims: Claims) {
    use Slot::*;
    if claims.replaces.join(claims.covers) == Slots::default() {
        return;
    }
    let removed = conflicts(o, claims).removed();
    if removed.has(OuterTop) || removed.has(TorsoPlate) {
        o.outer = None;
    }
    if removed.has(ShoulderDisc) {
        o.details.shoulder_discs = None;
    }
    if removed.has(ShoulderSleeve) {
        o.details.shoulder_sleeve = None;
    }
    if removed.has(ShoulderFringe) {
        o.trimmings.shoulders = None;
    }
    if removed.has(ShoulderPeaks) {
        o.trimmings.peaks = None;
    }
    if removed.has(ArmPlate) {
        o.arms = Arms::Sleeves(o.tunic);
        o.trimmings.plate_shoulder_mount = false;
    }
    if removed.has(KneePlate) {
        o.legs = Legs::Fitted(Pigment::Fixed(IRON));
    }
    if removed.has(Cuffs) {
        o.cuffs = None;
    }
    if removed.has(ForearmBinding) {
        o.details.forearm_bindings = None;
    }
    if removed.has(ArmholeTrim) {
        o.armhole_edge = None;
    }
    o.details.hip = o
        .details
        .hip
        .and_then(|detail| retained_hip_detail(detail, removed));
    if removed.has(RearBelt) {
        o.details.rear_belt = None;
    }
    if removed.has(BackAccessory) {
        o.details.back_accessory = None;
    }
    if removed.has(ForearmCloth) {
        o.details.sleeve_tatters = None;
    }
    if removed.has(TorsoTrim) {
        o.torso_ornament = None;
    }
    if removed.has(Regalia) {
        o.regalia = None;
    }
    if removed.has(Veil) {
        o.veil = None;
    }
    if removed.has(Head) {
        o.head = Headwear::Bare;
        o.head_mount = None;
    }
    if removed.has(HoodCollar) {
        o.neck_drape = None;
    }
    if removed.has(Earrings) {
        o.trimmings.earrings = None;
    }
    if removed.has(FaceJewelry) {
        o.trimmings.face_jewelry = None;
    }
    if removed.has(HornAdornment) {
        o.trimmings.horn_adornment = None;
    }
    if removed.has(BootTrim) {
        o.trimmings.boot_tops = None;
    }
    if removed.has(CalfBindings) {
        o.trimmings.calf_bindings = None;
    }
    if removed.has(Cape) {
        o.cloak = None;
    }
    if removed.has(Robe) {
        o.robe = None;
    }
}

struct FitRule {
    selected: Slot,
    retained: Slot,
}

impl FitRule {
    fn applies(&self, selected: Claims, retained: Slots) -> bool {
        selected.occupied.has(self.selected) && retained.has(self.retained)
    }
}

const BOOT_BELOW_KNEE: FitRule = FitRule {
    selected: Slot::Feet,
    retained: Slot::KneePlate,
};

pub(super) fn footwear_fits_below_knee(gear: Equipment, outfit: &Outfit) -> bool {
    gear.feet
        .map(GearPiece::Feet)
        .is_some_and(|piece| BOOT_BELOW_KNEE.applies(piece.claims(), inventory(outfit)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Slot::*;

    fn study(model: CreatureModel, wardrobe: Wardrobe, woman: bool) -> Look {
        Look::with_choice(model, 17, Some(Variant { woman, ..default() })).dressed(wardrobe)
    }

    fn gear(items: &[&str]) -> Equipment {
        let mut gear = Equipment::default();
        for item in items {
            gear.select(item).unwrap();
        }
        gear
    }

    #[test]
    fn detached_shoulder_sleeves_follow_shared_equipment_claims() {
        for woman in [false, true] {
            let native = study(CreatureModel::Fairy, Wardrobe::Native, woman);
            let preset = Outfit::worn(&native);
            let sleeve = preset.details.shoulder_sleeve.expect("native sleeve");
            assert!(inventory(&preset).has(Slot::ShoulderSleeve));
            assert_eq!(preset.trimmings.armlets.is_some(), !woman);
            let mut recipient = study(CreatureModel::Human, Wardrobe::Commoner, woman);
            let mut transferred = Outfit::worn(&recipient);
            transferred.details.shoulder_sleeve = Some(sleeve);
            transferred.trimmings.armlets = Some(Vec3::ONE);
            recipient.outfit = Some(transferred);
            for base in [native, recipient] {
                for (name, retained) in [
                    ("t-shirt", false),
                    ("breastplate", false),
                    ("plate-mail", false),
                    ("robe", false),
                    ("mummy-wrapping", false),
                    ("cloak", true),
                    ("riding-gloves", true),
                    ("helm", true),
                ] {
                    let equipped = base.clone().equipped(gear(&[name]));
                    assert_eq!(
                        Outfit::worn(&equipped).details.shoulder_sleeve,
                        retained.then_some(sleeve),
                        "{name}"
                    );
                    if woman {
                        assert_eq!(
                            Outfit::worn(&equipped).trimmings.armlets.is_some(),
                            !retained,
                            "the fitted drape owns its band only while worn: {name}"
                        );
                    }
                    let restored = equipped.equipped(Equipment::default());
                    let resolved = Outfit::worn(&restored);
                    assert_eq!(resolved.details.shoulder_sleeve, Some(sleeve));
                    assert_eq!(resolved.trimmings.armlets.is_some(), !woman);
                }
            }
        }
    }

    #[test]
    fn foliage_forearm_bindings_follow_slot_coverage_and_livery() {
        use tor_protocol::livery::Livery;
        for woman in [false, true] {
            let native = study(CreatureModel::Fairy, Wardrobe::Native, woman);
            let binding = Outfit::worn(&native).details.forearm_bindings.unwrap();
            assert!(matches!(binding, ForearmBindings::LeafFan { .. }));
            let dyed = native.clone().liveried(Some(Livery::ROYAL));
            assert_eq!(
                Outfit::worn(&dyed).details.forearm_bindings,
                Some(ForearmBindings::LeafFan {
                    leaf: super::super::super::geometry::insignia::rgb(Livery::ROYAL.primary.unwrap()),
                    trim: super::super::super::geometry::insignia::rgb(Livery::ROYAL.trim.unwrap()),
                })
            );
            let mut recipient = study(CreatureModel::Human, Wardrobe::Commoner, woman);
            let mut outfit = Outfit::worn(&recipient);
            outfit.details.forearm_bindings = Some(binding);
            recipient.outfit = Some(outfit);
            for base in [native, recipient] {
                for (name, retained) in [
                    ("t-shirt", false),
                    ("plate-mail", false),
                    ("leather", false),
                    ("robe", false),
                    ("mummy-wrapping", false),
                    ("riding-gloves", false),
                    ("breastplate", true),
                    ("cloak", true),
                    ("helm", true),
                ] {
                    let equipped = base.clone().equipped(gear(&[name]));
                    assert_eq!(
                        Outfit::worn(&equipped).details.forearm_bindings,
                        retained.then_some(binding),
                        "{name}"
                    );
                    let restored = equipped.equipped(Equipment::default());
                    assert_eq!(Outfit::worn(&restored).details.forearm_bindings, Some(binding));
                }
            }
        }
    }

    #[test]
    fn typed_catalog_and_presets_cover_all_named_selections() {
        let names: Vec<_> = ["helm", "boots", "cloak"]
            .into_iter()
            .chain(shirts::ShirtAppearance::NAMES)
            .chain(GloveAppearance::NAMES)
            .chain(HeadwearKind::NAMES)
            .chain(FootwearAppearance::NAMES)
            .chain(BodyItem::NAMES.map(|(name, _)| name))
            .chain(outerwear::OuterwearAppearance::NAMES.map(|(name, _)| name))
            .collect();
        let mut ids = Vec::new();
        for name in &names {
            let id = GearPiece::parse(name).expect("catalog recipe");
            assert!(!ids.contains(&id), "{name} duplicates a typed identity");
            assert_ne!(id.claims().occupied, Slots::default(), "{name} has no slot");
            ids.push(id);
        }
        assert_eq!(ids.len(), 51);
        assert_eq!(Wardrobe::ALL.len(), 34);
        for woman in [false, true] {
            for wardrobe in Wardrobe::ALL {
                let look = study(CreatureModel::Human, wardrobe, woman);
                let preset = Outfit::worn(&look);
                for name in &names {
                    let selected = gear(&[name]);
                    let equipped = look.clone().equipped(selected);
                    assert_eq!(equipped.equipment, selected);
                    let resolved = Outfit::worn(&equipped);
                    assert_eq!(
                        resolved.feet == preset.feet,
                        selected.feet.is_none(),
                        "{wardrobe:?}: {name}"
                    );
                    assert_eq!(
                        Outfit::worn(&equipped.equipped(Equipment::default())),
                        preset
                    );
                }
            }
        }
    }

    #[test]
    fn authored_mounts_have_both_a_parent_and_an_accessory() {
        for model in [
            CreatureModel::Human,
            CreatureModel::Scout,
            CreatureModel::Mage,
            CreatureModel::Wraith,
            CreatureModel::Medusa,
            CreatureModel::RedSentinel,
        ] {
            for woman in [false, true] {
                for wardrobe in Wardrobe::ALL {
                    let o = Outfit::worn(&study(model, wardrobe, woman));
                    let present = inventory(&o);
                    if let Some(mount) = o.head_mount {
                        assert!(
                            present.has(Head) && present.has(mount.slot()),
                            "{model:?} {wardrobe:?}"
                        );
                    }
                    if let Some(mount) = o.neck_drape.and_then(|d| d.hood_mount) {
                        assert!(
                            present.has(HoodCollar) && present.has(mount.slot()),
                            "{model:?} {wardrobe:?}"
                        );
                    }
                    if o.trimmings.plate_shoulder_mount {
                        assert!(present.has(ArmPlate) && present.has(ShoulderFringe));
                    }
                }
            }
        }
    }

    #[test]
    fn replacement_uses_mount_identity_not_co_occurrence() {
        let mage = study(CreatureModel::Mage, Wardrobe::Native, true);
        let mut outfit = Outfit::worn(&mage);
        outfit.cloak = Some(Cloak::new(Vec3::ONE, Vec3::X));
        let apron = GearPiece::parse("apron").unwrap().claims();
        let changes = conflicts(&outfit, apron);
        assert!(changes.replaced.has(Cape));
        assert!(!changes.lost_mount.has(Head));
        let dressed = gear(&["apron"]).compose(outfit);
        assert!(dressed.cloak.is_none());
        assert_eq!(dressed.head, outfit.head);
        assert_eq!(dressed.neck_drape, outfit.neck_drape);
        assert_eq!(dressed.robe, outfit.robe);
        let changes = conflicts(&outfit, GearPiece::parse("robe").unwrap().claims());
        assert!(changes.replaced.has(Robe));
        assert!(changes.lost_mount.has(Head) && changes.lost_mount.has(HoodCollar));
        assert_eq!(gear(&["robe"]).compose(outfit).head, Headwear::Bare);

        let ranger = Outfit::worn(&study(CreatureModel::Human, Wardrobe::Ranger, false));
        let changes = conflicts(&ranger, apron);
        assert!(changes.lost_mount.has(Head));
        assert!(!changes.covered.has(Head));
    }

    #[test]
    fn same_shoulder_trim_follows_its_declared_mount() {
        let valkyrie = study(CreatureModel::Human, Wardrobe::Valkyrie, true);
        let mut original = Outfit::worn(&valkyrie);
        let shirt = gear(&["t-shirt"]);
        let mounted = Outfit::worn(&valkyrie.clone().equipped(shirt));
        assert!(original.trimmings.shoulders.is_some() && original.trimmings.peaks.is_some());
        assert!(mounted.trimmings.shoulders.is_none() && mounted.trimmings.peaks.is_none());
        original.trimmings.plate_shoulder_mount = false;
        let mut independent = valkyrie;
        independent.outfit = Some(original);
        let retained = Outfit::worn(&independent.equipped(shirt));
        assert_eq!(retained.trimmings.shoulders, original.trimmings.shoulders);
        assert_eq!(retained.trimmings.peaks, original.trimmings.peaks);
    }

    #[test]
    fn only_covered_regions_suppress_unattached_accessories() {
        let medusa = Outfit::worn(&study(CreatureModel::Medusa, Wardrobe::Native, true));
        assert!(
            conflicts(&medusa, GearPiece::parse("plate-mail").unwrap().claims())
                .covered
                .has(ShoulderDisc)
        );
        assert!(
            !conflicts(&medusa, GearPiece::parse("breastplate").unwrap().claims())
                .removed()
                .has(ShoulderDisc)
        );
        assert!(
            conflicts(&medusa, GearPiece::parse("helm").unwrap().claims())
                .covered
                .has(Earrings)
        );
        assert!(
            !conflicts(&medusa, GearPiece::parse("fedora").unwrap().claims())
                .removed()
                .has(Earrings)
        );
    }

    #[test]
    fn forearm_garment_detail_yields_to_replacement_or_coverage() {
        for model in [CreatureModel::Phantom, CreatureModel::Wraith] {
            let look = study(model, Wardrobe::Native, true);
            let original = Outfit::worn(&look);
            assert!(original.details.sleeve_tatters.is_some(), "{model:?}");
            assert!(original.details.hip.is_some(), "{model:?}");
            for (item, retains_tatters) in [
                ("breastplate", true),
                ("leather", true),
                ("t-shirt", false),
                ("hawaiian-shirt", false),
                ("splint-mail", false),
                ("banded-mail", false),
                ("plate-mail", false),
            ] {
                let outfit = Outfit::worn(&look.clone().equipped(gear(&[item])));
                assert_eq!(
                    outfit.details.sleeve_tatters,
                    original.details.sleeve_tatters.filter(|_| retains_tatters),
                    "{model:?}/{item}"
                );
                assert_eq!(outfit.details.hip, original.details.hip, "{model:?}/{item}");
            }
        }
    }

    #[test]
    fn armor_waist_panels_replace_overlapping_leaf_panels_not_the_base_skirt() {
        for model in [CreatureModel::Nymph, CreatureModel::Fairy] {
            for woman in [false, true] {
                let look = study(model, Wardrobe::Native, woman);
                let original = Outfit::worn(&look);
                assert!(matches!(
                    original.details.hip,
                    Some(HipDecoration::Leaves { .. })
                ));
                assert!(inventory(&original).has(WaistPanels));
                for (name, item) in BodyItem::NAMES {
                    let equipped = look.clone().equipped(gear(&[name]));
                    let outfit = Outfit::worn(&equipped);
                    assert_eq!(
                        outfit.details.hip,
                        original.details.hip.filter(|_| item.tassets().is_none()),
                        "{model:?}/{name}"
                    );
                    assert!(outfit.skirt.is_some(), "{model:?}/{name}");
                    assert_eq!(outfit.head, original.head, "{model:?}/{name}");
                    assert_eq!(
                        Outfit::worn(&equipped.equipped(Equipment::default())),
                        original
                    );
                }
                for name in ["t-shirt", "helm", "cloak"] {
                    assert_eq!(
                        Outfit::worn(&look.clone().equipped(gear(&[name])))
                            .details
                            .hip,
                        original.details.hip,
                        "{model:?}/{name}"
                    );
                }
            }
        }
        // A hanging apron is not a competing waist panel; its geometry
        // already fits over the resolved skirt stack.
        for model in [CreatureModel::Orc, CreatureModel::Troll] {
            let look = study(model, Wardrobe::Native, true);
            let original = Outfit::worn(&look);
            assert!(inventory(&original).has(HipDetail));
            for (name, _) in BodyItem::NAMES {
                assert_eq!(
                    Outfit::worn(&look.clone().equipped(gear(&[name])))
                        .details
                        .hip,
                    original.details.hip,
                    "{model:?}/{name}"
                );
            }
        }
    }

    #[test]
    fn raised_hood_clears_the_wearer_without_hiding_permanent_anatomy() {
        let nymph = study(CreatureModel::Nymph, Wardrobe::Native, true);
        let medusa = study(CreatureModel::Medusa, Wardrobe::Native, true);
        let cloak = gear(&["hooded-cloak"]);
        let nymph_before = Outfit::worn(&nymph);
        let medusa_before = Outfit::worn(&medusa);
        assert!(nymph_before.trimmings.earrings.is_some());
        assert!(medusa_before.trimmings.earrings.is_some());
        let below = Outfit::worn(&medusa.clone().equipped(cloak));
        assert!(matches!(below.head, Headwear::HoodDown(_)));
        assert!(below.cloak.is_some());
        assert_eq!(below.trimmings.earrings, medusa_before.trimmings.earrings);
        let raised = Outfit::worn(&nymph.clone().equipped(cloak));
        assert!(matches!(raised.head, Headwear::Hood { .. }));
        assert!(raised.cloak.is_some());
        assert!(raised.trimmings.earrings.is_none());
        let with_hat = Outfit::worn(&nymph.clone().equipped(gear(&["hooded-cloak", "fedora"])));
        assert!(matches!(
            with_hat.head,
            Headwear::Equipment(HeadwearKind::Fedora)
        ));
        assert_eq!(with_hat.trimmings.earrings, nymph_before.trimmings.earrings);
        assert_eq!(Outfit::worn(&nymph), nymph_before);
        assert_eq!(Outfit::worn(&medusa), medusa_before);
        // Lateral horns cannot be compressed into a hood any more than a
        // serpent crown can. The outerwear remains equipped and its collar
        // retains its own mount. Independent headgear still owns its slot.
        for model in [CreatureModel::HornedReaper, CreatureModel::BileDemon] {
            for woman in [false, true] {
                let look = study(model, Wardrobe::Native, woman);
                let before = Outfit::worn(&look);
                let below = Outfit::worn(&look.clone().equipped(cloak));
                assert!(matches!(below.head, Headwear::HoodDown(_)), "{model:?}");
                assert_eq!(below.head_mount, Some(HoodMount::Cape));
                assert!(below.cloak.is_some());
                assert_eq!(below.trimmings.horn_adornment, before.trimmings.horn_adornment);
                assert_eq!(below.trimmings.earrings, before.trimmings.earrings);
                let with_hat = Outfit::worn(&look.clone().equipped(gear(&["hooded-cloak", "fedora"])));
                assert!(matches!(with_hat.head, Headwear::Equipment(HeadwearKind::Fedora)));
                assert!(with_hat.cloak.is_some());
                assert_eq!(Outfit::worn(&look), before);
            }
        }
    }

    #[test]
    fn the_new_body_armor_replaces_preset_plate_but_explicit_plate_survives_a_shirt() {
        for wardrobe in [
            Wardrobe::Paladin,
            Wardrobe::Valkyrie,
            Wardrobe::Knight,
            Wardrobe::RoyalGroom,
        ] {
            let look = study(CreatureModel::Human, wardrobe, true);
            let preset = Outfit::worn(&look);
            assert_eq!(preset.outer, Some(Outer::Cuirass));
            for (pieces, expected) in [
                (&["t-shirt"][..], None),
                (&["breastplate"][..], Some(BodyItem::SteelBreastplate)),
                (
                    &["hawaiian-shirt", "plate-mail"][..],
                    Some(BodyItem::PlateMail),
                ),
            ] {
                let result = Composition::resolve(&look.clone().equipped(gear(pieces)));
                assert_eq!(result.body, expected);
                assert_ne!(result.outfit.outer, Some(Outer::Cuirass));
            }
        }
    }
}
