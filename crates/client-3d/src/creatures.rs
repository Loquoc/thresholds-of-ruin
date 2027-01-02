//! Creatures: jointed, hand-carved figures in the props' palette, animated in
//! code. Typed recipes select body plans, proportions, colours and cosmetic
//! details from disclosed appearance data.
//!
//! A rig is a hierarchy of joint entities. Each frame the pose is worked out
//! from the creature's state (idle, walking, acting, hurt, dodging, dying) and
//! written to the joints. Corpses are the same rigs held in their death pose.
use crate::props::{hash, rand, Accent, Builder, Model, Parts, PropLibrary};
use bevy::{math::Affine3A, prelude::*};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use tor_client_3d_model::CreatureModel;
use tor_protocol::AppearanceGender;

/// Keep source coordinates available for fitting after renderer extraction.
/// Mutable asset access publishes a modification even when no bits change, so
/// warmed library meshes must take the immutable path.
fn retained_mesh<'a>(meshes: &'a mut Assets<Mesh>, handle: &Handle<Mesh>) -> &'a Mesh {
    use bevy::asset::RenderAssetUsages;
    if !meshes
        .get(handle)
        .expect("cached model mesh")
        .asset_usage
        .contains(RenderAssetUsages::MAIN_WORLD)
    {
        meshes
            .get_mut(handle)
            .expect("cached model mesh")
            .asset_usage |= RenderAssetUsages::MAIN_WORLD;
    }
    meshes.get(handle).expect("retained model mesh")
}

/// The body plans.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Plan {
    Arthropod,
    Biped,
    Bird,
    Quadruped,
    Centaur,
    Serpent,
    Floater,
    /// Rooted in place: a plant on its stem.
    Rooted,
    Marker,
}

/// Disclosed inputs that must match before an installed body can be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BodyAppearance {
    pub model: CreatureModel,
    pub seed: Option<tor_protocol::AppearanceSeed>,
    pub gender: Option<AppearanceGender>,
    pub livery: Option<tor_protocol::livery::Livery>,
}

impl BodyAppearance {
    pub(crate) const fn new(
        model: CreatureModel,
        seed: Option<tor_protocol::AppearanceSeed>,
        gender: Option<AppearanceGender>,
    ) -> Self {
        Self {
            model,
            seed,
            gender,
            livery: None,
        }
    }
    pub(crate) fn with_livery(mut self, finish: Option<tor_protocol::livery::Livery>) -> Self {
        self.livery = finish;
        self
    }

    pub(crate) fn resolve(self) -> (u64, Look) {
        let seed = individual(self.seed);
        (
            seed,
            Look::observed(self.model, seed, self.gender).liveried(self.livery),
        )
    }
}

#[derive(Clone, Copy)]
enum BodyChoice {
    Seeded,
    Preview(Variant),
    Assigned(AppearanceGender),
}

/// Visual hand sockets, in the same order as Wearing::held_grips.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GripSide {
    Right,
    Left,
}

impl GripSide {
    pub(crate) const ALL: [Self; 2] = [Self::Right, Self::Left];

    pub(crate) const fn index(self) -> usize {
        match self {
            Self::Right => 0,
            Self::Left => 1,
        }
    }

    pub(crate) const fn joint(self) -> J {
        match self {
            Self::Right => J::HandR,
            Self::Left => J::HandL,
        }
    }

    fn arm_chain(self) -> [J; 3] {
        match self {
            Self::Right => [J::ArmR, J::ForeR, J::HandR],
            Self::Left => [J::ArmL, J::ForeL, J::HandL],
        }
    }
}

/// What a creature looks like.
#[derive(Clone, Debug)]
pub struct Look {
    model: CreatureModel,
    pub key: String,
    pub plan: Plan,
    pub scale: f32,
    style: Style,
    skin: Vec3,
    cloth: Vec3,
    trim: Vec3,
    eyes: Option<Accent>,
    /// A glow carried by the creature (staff orb, wisp fire, ice).
    aura: Option<Accent>,
    hunch: f32,
    /// Walk cycles per cell; heavier creatures stride slower.
    stride: f32,
    /// This individual's variation within its kind.
    v: Variant,
    /// The clothes and armour it was dressed in, if not its kind's own.
    outfit: Option<outfit::Outfit>,
    /// Its cache identity before it was dressed: the body every outfit is
    /// cut for.
    body_key: Option<String>,
    /// Preset identity is separate from independent equipped visual pieces.
    wardrobe: Wardrobe,
    equipment: Equipment,
    /// Only occupied palms requiring a different mesh, not item identity.
    grip_pose: [bool; 2],
    livery: Option<tor_protocol::livery::Livery>,
}

/// How one individual differs from others of its kind: for people, sex,
/// build, skin, hair and beard; for beasts, coat shade and markings. Rolled
/// from a seed, so the same individual always looks the same.
#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Variant {
    pub woman: bool,
    /// 0 slender, 1 average, 2 sturdy.
    pub build: u8,
    pub skin: u8,
    pub hair: u8,
    pub hair_tone: u8,
    pub beard: bool,
    /// Coat shade and pattern for beasts, 0 to 1 in steps.
    pub shade: u8,
    pub pattern: u8,
    /// A woman's chest volume, in steps about her kind's typical size:
    /// 0 much smaller, 2 typical, 4 much larger.
    pub bust: u8,
    /// Her chest's contour: 0 to 2 her kind's typical contour, 3 and up one
    /// of the contour families in turn.
    pub bust_form: u8,
    /// 0 even, 1 her left side fuller, 2 her right.
    pub bust_lean: u8,
    /// A woman's figure: 0 straighter, 1 balanced, 2 hourglass.
    pub figure: u8,
}

impl Default for Variant {
    fn default() -> Self {
        Self {
            woman: false,
            build: 1,
            skin: 1,
            hair: 0,
            hair_tone: 1,
            beard: false,
            shade: 2,
            pattern: 0,
            bust: 2,
            bust_form: 0,
            bust_lean: 0,
            figure: 1,
        }
    }
}

impl Variant {
    /// Roll an individual from a seed; `people` allows women and men.
    pub fn roll(seed: u64, people: bool) -> Self {
        let woman = people && rand(seed, 101) < 0.5;
        Self::roll_body(seed, woman, !woman)
    }

    fn roll_body(seed: u64, woman: bool, can_have_beard: bool) -> Self {
        let pick = |k: u32, n: u8| ((rand(seed, k) * n as f32) as u8).min(n - 1);
        Self {
            woman,
            build: pick(102, 3),
            skin: pick(103, 5),
            hair: pick(104, 5),
            hair_tone: pick(105, 6),
            beard: can_have_beard && rand(seed, 106) < 0.4,
            shade: pick(107, 5),
            pattern: pick(108, 4),
            // Two rolls averaged: most women are near their kind's typical
            // size, a few well above or below it.
            bust: (((rand(seed, 109) + rand(seed, 110)) * 2.5) as u8).min(4),
            bust_form: pick(111, 3 + anatomy::BustContour::FAMILIES.len() as u8),
            bust_lean: if rand(seed, 112) < 0.7 {
                0
            } else {
                1 + pick(113, 2)
            },
            figure: pick(114, 3),
        }
    }

    fn code(&self) -> String {
        let bust = if self.woman {
            format!(
                "b{}{}{}f{}",
                self.bust, self.bust_form, self.bust_lean, self.figure
            )
        } else {
            String::new()
        };
        format!(
            "{}{}{}{}{}{}{}{}{bust}",
            u8::from(self.woman),
            self.build,
            self.skin,
            self.hair,
            self.hair_tone,
            u8::from(self.beard),
            self.shade,
            self.pattern
        )
    }

    /// -1 to 1 across the shade steps, for nudging a colour.
    fn shade_f(&self) -> f32 {
        self.shade as f32 / 2.0 - 1.0
    }
}

/// Offline bestiary preview choice; live creatures use their server-owned seed.
pub static PLAYER_LOOK: std::sync::OnceLock<Variant> = std::sync::OnceLock::new();

/// Human skin tones, fair to deep.
const SKINS: [Vec3; 5] = [
    Vec3::new(0.96, 0.78, 0.64),
    Vec3::new(0.88, 0.67, 0.5),
    Vec3::new(0.76, 0.54, 0.37),
    Vec3::new(0.58, 0.39, 0.25),
    Vec3::new(0.42, 0.27, 0.17),
];

/// Hair colours: black, dark brown, chestnut, auburn, blond, grey.
const HAIRS: [Vec3; 6] = [
    Vec3::new(0.07, 0.06, 0.06),
    Vec3::new(0.22, 0.14, 0.09),
    Vec3::new(0.38, 0.22, 0.11),
    Vec3::new(0.52, 0.22, 0.1),
    Vec3::new(0.8, 0.62, 0.34),
    Vec3::new(0.62, 0.62, 0.64),
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Style {
    Hero,
    Sentinel,
    Caster,
    Scout,
    Guardian,
    Hobgoblin,
    Zombie,
    Vampire,
    Yeti,
    Emu,
    Quagga,
    Horse,
    Unicorn,
    Centaur,
    Snake,
    Wisp,
    Ice,
    Common,
    Orc,
    Troll,
    Leprechaun,
    Nymph,
    Medusa,
    Phantom,
    Ghost,
    SolidGhost,
    Wraith,
    Bat,
    Kestrel,
    Griffin,
    Dragon,
    Jabberwock,
    Aquator,
    Xeroc,
    Flytrap,
    Rattlesnake,
}

impl Style {
    /// Winged creatures always drawn on the wing, never perched.
    fn flies(self) -> bool {
        matches!(self, Style::Bat | Style::Kestrel)
    }

    /// See-through in every light: its normal look, not a hidden state.
    fn ghostly(self) -> bool {
        matches!(self, Style::Phantom | Style::Ghost)
    }

    fn trailing_ghost(self) -> bool {
        matches!(self, Style::Ghost | Style::SolidGhost)
    }

    /// The four-legged Rogue beasts built by their own recipes.
    fn rogue_beast(self) -> bool {
        matches!(
            self,
            Style::Griffin | Style::Dragon | Style::Jabberwock | Style::Aquator | Style::Xeroc
        )
    }
}

const LEATHER: Vec3 = Vec3::new(0.34, 0.2, 0.12);
const IRON: Vec3 = Vec3::new(0.42, 0.43, 0.47);
const STEEL: Vec3 = Vec3::new(0.7, 0.72, 0.76);
const GILT: Vec3 = Vec3::new(0.86, 0.66, 0.3);
const CREAM: Vec3 = Vec3::new(0.93, 0.86, 0.68);
const WOOD: Vec3 = Vec3::new(0.45, 0.29, 0.16);
const BONE: Vec3 = Vec3::new(0.86, 0.82, 0.7);
const SKIN: Vec3 = Vec3::new(0.86, 0.66, 0.5);
const DARK: Vec3 = Vec3::new(0.06, 0.05, 0.06);

impl Look {
    /// Resolve the same procedural look for every observer of this individual.
    pub fn of(model: CreatureModel, seed: u64) -> Look {
        Self::with_choice(model, seed, None)
    }

    /// Offline gallery control, never an override for a live server creature.
    pub fn preview(model: CreatureModel, player: bool, seed: u64) -> Look {
        Self::with_choice(
            model,
            seed,
            player.then(|| PLAYER_LOOK.get().copied()).flatten(),
        )
    }

    /// One individual with some of its variation set, for controlled studies.
    pub fn preview_adjusted(
        model: CreatureModel,
        seed: u64,
        adjust: impl FnOnce(&mut Variant),
    ) -> Look {
        let mut v = Self::with_choice(model, seed, None).v;
        adjust(&mut v);
        Self::with_choice(model, seed, Some(v))
    }

    fn with_choice(model: CreatureModel, seed: u64, choice: Option<Variant>) -> Look {
        Self::resolve(
            model,
            seed,
            choice.map_or(BodyChoice::Seeded, BodyChoice::Preview),
        )
    }

    fn observed(model: CreatureModel, seed: u64, gender: Option<AppearanceGender>) -> Look {
        Self::resolve(
            model,
            seed,
            gender.map_or(BodyChoice::Seeded, BodyChoice::Assigned),
        )
    }

    fn resolve(model: CreatureModel, seed: u64, choice: BodyChoice) -> Look {
        let mut look = Self::designed(model);
        let people = look.plan != Plan::Arthropod
            && matches!(
                look.style,
                Style::Hero
                    | Style::Caster
                    | Style::Sentinel
                    | Style::Scout
                    | Style::Vampire
                    | Style::Zombie
                    | Style::Hobgoblin
                    | Style::Centaur
                    | Style::Common
                    | Style::Orc
                    | Style::Troll
                    | Style::Leprechaun
                    | Style::Nymph
                    | Style::Medusa
                    | Style::Phantom
                    | Style::Ghost
                    | Style::SolidGhost
                    | Style::Wraith
            );
        // Paired animal shapes use the disclosed body choice too. Facial
        // hair still belongs exclusively to humanoid recipes.
        let paired = people
            || matches!(
                model,
                CreatureModel::Unicorn
                    | CreatureModel::DragonWhelp
                    | CreatureModel::Hellhound
                    | CreatureModel::Fly
                    | CreatureModel::Firefly
                    | CreatureModel::Spider
                    | CreatureModel::Beetle
            );
        look.v = if model == CreatureModel::Placeholder {
            Variant::default()
        } else {
            match choice {
                BodyChoice::Seeded => Variant::roll(seed, paired),
                BodyChoice::Preview(variant) => variant,
                BodyChoice::Assigned(gender) => Variant::roll_body(
                    seed,
                    paired && gender == AppearanceGender::Female,
                    people && gender == AppearanceGender::Male,
                ),
            }
        };
        if look.style.trailing_ghost() {
            // Both optical modes resolve the same study silhouettes.
            look.v.beard = match choice {
                BodyChoice::Assigned(gender) => gender == AppearanceGender::Male,
                _ => !look.v.woman,
            };
        }
        dungeon::traits(&mut look);
        look.individualise();
        dungeon::finish(&mut look);
        look.key = format!("{}:{}", look.key, look.v.code());
        look.scale *= BODY_SCALE;
        look
    }

    /// The same individual dressed from the wardrobe. Only humanoids that
    /// wear separable clothes can be redressed; the rest are returned as they
    /// are. Each outfit is cut for this wearer and cached apart. Replacing an
    /// outfit retains the original body's identity; Native restores that look.
    pub fn dressed(mut self, wardrobe: Wardrobe) -> Look {
        if !outfit::dresses(&self) {
            return self;
        }
        self.wardrobe = wardrobe;
        self.outfit =
            (wardrobe != Wardrobe::Native).then(|| outfit::Outfit::from_wardrobe(wardrobe, &self));
        self.refresh_clothing_key();
        self
    }

    /// Replace the independent visual loadout, retaining the selected preset.
    /// Empty equipment reveals that preset's original pieces. Supported visual
    /// attachments are resolved separately from whole-wardrobe support.
    pub(crate) fn equipped(mut self, equipment: Equipment) -> Look {
        if !outfit::dresses(&self) && self.plan != Plan::Centaur {
            return self;
        }
        self.equipment = equipment.for_body(&self);
        self.refresh_clothing_key();
        self
    }

    /// Resolve an exact requested composition, rejecting unsupported bodies and
    /// recipes instead of invoking the interactive wardrobe's fallback policy.
    /// Keep this renderer-local: gameplay equip permission belongs to the server.
    pub(crate) fn composed(self, wardrobe: Wardrobe, equipment: Equipment) -> Result<Self, String> {
        if (!self.dresses() && wardrobe != Wardrobe::Native)
            || equipment.for_body(&self) != equipment
        {
            return Err("cannot wear the requested composition".into());
        }
        if wardrobe.recipe_for(self.woman()) != wardrobe {
            return Err("outfit requires a female body; implicit fallback is forbidden".into());
        }
        Ok(self.dressed(wardrobe).equipped(equipment))
    }

    pub(crate) fn equipment(&self) -> Equipment {
        self.equipment
    }

    pub(crate) fn supports_livery(&self) -> bool {
        matches!(self.plan, Plan::Biped | Plan::Centaur)
            && !matches!(self.style, Style::Guardian | Style::Yeti)
    }

    pub(crate) fn liveried(mut self, finish: Option<tor_protocol::livery::Livery>) -> Self {
        // Only authored clothing and fittings participate. A beast's coat,
        // scales or plumage are not an outfit.
        if self.supports_livery() && finish != self.livery {
            self.livery = finish;
            self.refresh_clothing_key();
        }
        self
    }

    /// Palms that have an expressive open shape in the unoccupied recipe.
    /// A native right fist does not become open just because it holds no prop.
    fn expressive_palms(&self) -> [bool; 2] {
        if self.plan != Plan::Biped || matches!(self.style, Style::Guardian | Style::Yeti) {
            return [false; 2];
        }
        let expressive_left = self.v.woman
            || self.style.trailing_ghost()
            || matches!(
                self.style,
                Style::Zombie
                    | Style::Vampire
                    | Style::Troll
                    | Style::Medusa
                    | Style::Phantom
                    | Style::Wraith
                    | Style::Caster
                    | Style::Leprechaun
                    | Style::Nymph
            );
        [self.style.trailing_ghost(), expressive_left]
    }

    /// Only occupancy that changes a palm mesh participates in the shape key.
    pub(crate) fn resolved_grip_pose(&self, occupied: [bool; 2]) -> [bool; 2] {
        let expressive = self.expressive_palms();
        GripSide::ALL.map(|side| expressive[side.index()] && occupied[side.index()])
    }

    /// The composed palm shape is shared by the mesh, gestures and stand-ins.
    fn open_palms(&self) -> [bool; 2] {
        let expressive = self.expressive_palms();
        GripSide::ALL.map(|side| {
            expressive[side.index()]
                && !self.grip_pose[side.index()]
                && !(side == GripSide::Left && self.equipment.shield.is_some())
        })
    }

    pub(crate) fn with_grip_occupancy(mut self, occupied: [bool; 2]) -> Self {
        self.grip_pose = self.resolved_grip_pose(occupied);
        self.refresh_clothing_key();
        self
    }

    fn refresh_clothing_key(&mut self) {
        let body = self.body_key.take().unwrap_or_else(|| self.key.clone());
        self.key = body.clone();
        if self.wardrobe != Wardrobe::Native {
            self.key.push_str(&format!(":{:?}", self.wardrobe));
        }
        if !self.equipment.is_empty() {
            self.key
                .push_str(&format!(":equipment:{:?}", self.equipment));
        }
        if self.grip_pose != [false; 2] {
            self.key.push_str(&format!(":grips:{:?}", self.grip_pose));
        }
        if let Some(finish) = self.livery {
            self.key.push_str(&format!(":livery:{finish:?}"));
        }
        if self.wardrobe != Wardrobe::Native
            || !self.equipment.is_empty()
            || self.grip_pose != [false; 2]
            || self.livery.is_some()
        {
            self.body_key = Some(body);
        }
    }

    /// Explicit presentation carriage leaves specialized locomotion native.
    pub(crate) fn supports_carriage(&self) -> bool {
        self.plan == Plan::Biped
            && !self.style.trailing_ghost()
            && !matches!(self.style, Style::Guardian | Style::Yeti | Style::Zombie)
    }

    /// Whether this look can be redressed from the wardrobe.
    pub fn dresses(&self) -> bool {
        outfit::dresses(self)
    }

    pub(crate) fn alternates_in_lineups(&self) -> bool {
        (self.dresses() && self.model != CreatureModel::Skeleton) || self.plan == Plan::Centaur
    }

    /// Apply this individual's variation to the designed look.
    fn individualise(&mut self) {
        let v = self.v;
        let s = v.shade_f();
        // Builds and sexes differ a little in height.
        self.scale *= [0.97, 1.0, 1.03][v.build as usize] * if v.woman { 0.965 } else { 1.0 };
        match self.style {
            Style::Ghost | Style::SolidGhost => {
                self.hunch = if v.woman { -0.035 } else { 0.105 };
                if self.style == Style::Ghost {
                    self.skin = self.skin.lerp(Vec3::new(0.68, 0.82, 0.81), 0.34);
                }
            }
            Style::Hero | Style::Caster | Style::Sentinel | Style::Scout | Style::Common => {
                self.skin = SKINS[v.skin as usize];
                // Each wears their own colours: scouts pick a tunic from a
                // palette; robes and tabards keep their house hue, lighter or darker.
                match self.style {
                    Style::Scout => {
                        self.cloth = [
                            Vec3::new(0.24, 0.27, 0.18),
                            Vec3::new(0.32, 0.24, 0.15),
                            Vec3::new(0.2, 0.25, 0.28),
                            Vec3::new(0.3, 0.32, 0.2),
                        ][v.pattern as usize];
                    }
                    Style::Caster | Style::Sentinel => self.cloth *= 1.0 + 0.14 * s,
                    _ => {}
                }
            }
            Style::Centaur => {
                // The rider's skin, and the horse's coat from bay to chestnut to dun.
                self.cloth = SKINS[v.skin as usize];
                self.skin = [
                    Vec3::new(0.3, 0.17, 0.09),
                    Vec3::new(0.42, 0.24, 0.12),
                    Vec3::new(0.5, 0.29, 0.15),
                    Vec3::new(0.58, 0.4, 0.22),
                    Vec3::new(0.66, 0.52, 0.32),
                ][v.shade as usize];
            }
            Style::Hobgoblin => {
                self.skin = [
                    Vec3::new(0.82, 0.5, 0.28),
                    Vec3::new(0.76, 0.52, 0.3),
                    Vec3::new(0.68, 0.55, 0.3),
                    Vec3::new(0.84, 0.45, 0.3),
                    Vec3::new(0.62, 0.46, 0.26),
                ][v.skin as usize];
            }
            Style::Zombie => {
                self.skin = [
                    Vec3::new(0.44, 0.6, 0.42),
                    Vec3::new(0.5, 0.58, 0.48),
                    Vec3::new(0.4, 0.52, 0.44),
                    Vec3::new(0.52, 0.6, 0.4),
                    Vec3::new(0.46, 0.54, 0.5),
                ][v.skin as usize];
            }
            Style::Vampire => {
                self.skin = [
                    Vec3::new(0.86, 0.84, 0.9),
                    Vec3::new(0.8, 0.78, 0.86),
                    Vec3::new(0.74, 0.72, 0.8),
                    Vec3::new(0.84, 0.8, 0.82),
                    Vec3::new(0.7, 0.68, 0.76),
                ][v.skin as usize];
            }
            Style::Quagga | Style::Horse => {
                self.skin *= 1.0 + 0.1 * s;
            }
            Style::Unicorn => {
                self.cloth = self.cloth.lerp(Vec3::new(0.2, 0.18, 0.34), 0.3 + 0.3 * s);
            }
            Style::Emu => {
                self.skin *= 1.0 + 0.12 * s;
            }
            Style::Snake => {
                self.skin = [
                    Vec3::new(0.27, 0.46, 0.2),
                    Vec3::new(0.2, 0.42, 0.24),
                    Vec3::new(0.36, 0.44, 0.18),
                    Vec3::new(0.18, 0.4, 0.32),
                    Vec3::new(0.3, 0.5, 0.16),
                ][v.shade as usize];
                self.cloth = [
                    Vec3::new(0.82, 0.74, 0.3),
                    Vec3::new(0.86, 0.8, 0.5),
                    Vec3::new(0.84, 0.56, 0.24),
                    Vec3::new(0.8, 0.76, 0.36),
                ][v.pattern as usize];
            }
            Style::Yeti => {
                self.cloth = [
                    Vec3::new(0.9, 0.91, 0.94),
                    Vec3::new(0.92, 0.89, 0.82),
                    Vec3::new(0.8, 0.83, 0.88),
                    Vec3::new(0.94, 0.93, 0.9),
                    Vec3::new(0.84, 0.82, 0.8),
                ][v.shade as usize];
            }
            Style::Guardian => {
                self.skin = [
                    Vec3::new(0.64, 0.6, 0.55),
                    Vec3::new(0.58, 0.57, 0.58),
                    Vec3::new(0.7, 0.62, 0.5),
                    Vec3::new(0.5, 0.52, 0.56),
                    Vec3::new(0.66, 0.56, 0.5),
                ][v.shade as usize];
            }
            Style::Orc => {
                self.skin = [
                    Vec3::new(0.52, 0.6, 0.26),
                    Vec3::new(0.46, 0.56, 0.24),
                    Vec3::new(0.58, 0.62, 0.3),
                    Vec3::new(0.42, 0.52, 0.28),
                    Vec3::new(0.55, 0.56, 0.22),
                ][v.skin as usize];
            }
            Style::Troll => {
                self.skin = [
                    Vec3::new(0.66, 0.56, 0.24),
                    Vec3::new(0.6, 0.52, 0.22),
                    Vec3::new(0.7, 0.6, 0.3),
                    Vec3::new(0.56, 0.5, 0.26),
                    Vec3::new(0.64, 0.5, 0.2),
                ][v.skin as usize];
            }
            Style::Leprechaun | Style::Nymph => {
                self.skin = SKINS[(v.skin as usize).min(3)];
                if self.style == Style::Leprechaun {
                    // Each wears a coat of their own green.
                    self.cloth = [
                        Vec3::new(0.12, 0.38, 0.22),
                        Vec3::new(0.1, 0.32, 0.18),
                        Vec3::new(0.16, 0.42, 0.2),
                        Vec3::new(0.08, 0.34, 0.26),
                    ][v.pattern as usize];
                } else {
                    self.cloth = [
                        Vec3::new(0.3, 0.5, 0.18),
                        Vec3::new(0.24, 0.44, 0.2),
                        Vec3::new(0.38, 0.52, 0.2),
                        Vec3::new(0.28, 0.48, 0.26),
                    ][v.pattern as usize];
                }
            }
            Style::Medusa => {
                self.skin = [
                    Vec3::new(0.62, 0.66, 0.4),
                    Vec3::new(0.56, 0.62, 0.38),
                    Vec3::new(0.66, 0.64, 0.42),
                    Vec3::new(0.52, 0.58, 0.4),
                    Vec3::new(0.6, 0.6, 0.36),
                ][v.skin as usize];
                self.cloth *= 1.0 + 0.12 * s;
            }
            Style::Phantom | Style::Wraith => {
                self.skin = [
                    Vec3::new(0.66, 0.72, 0.82),
                    Vec3::new(0.6, 0.66, 0.78),
                    Vec3::new(0.7, 0.74, 0.8),
                    Vec3::new(0.62, 0.7, 0.76),
                    Vec3::new(0.56, 0.62, 0.74),
                ][v.skin as usize];
                self.cloth *= 1.0 + 0.1 * s;
            }
            Style::Bat
            | Style::Kestrel
            | Style::Griffin
            | Style::Dragon
            | Style::Jabberwock
            | Style::Aquator
            | Style::Xeroc
            | Style::Flytrap => {
                self.skin *= 1.0 + 0.08 * s;
            }
            Style::Rattlesnake => {
                self.skin *= 1.0 + 0.1 * s;
                self.cloth *= 1.0 - 0.06 * s;
            }
            _ => {}
        }
    }

    /// The look as designed, a person about 1.85 units tall.
    fn designed(model: CreatureModel) -> Look {
        let base = |plan, style, skin, cloth, trim| Look {
            model,
            key: format!("{style:?}:{model:?}"),
            plan,
            scale: 1.0,
            style,
            skin,
            cloth,
            trim,
            eyes: None,
            aura: None,
            hunch: 0.0,
            stride: 1.0,
            v: Variant::default(),
            outfit: None,
            body_key: None,
            wardrobe: Wardrobe::Native,
            equipment: Equipment::default(),
            grip_pose: [false; 2],
            livery: None,
        };
        if let Some(recipe) = dungeon::design(model) {
            return Look {
                scale: recipe.scale,
                stride: recipe.stride,
                hunch: recipe.hunch,
                eyes: recipe.eyes,
                ..base(
                    recipe.plan,
                    recipe.style,
                    recipe.skin,
                    recipe.cloth,
                    recipe.trim,
                )
            };
        }
        let teal = Vec3::new(0.045, 0.6, 0.55);
        if model == CreatureModel::Placeholder {
            return base(Plan::Marker, Style::Common, SKIN, teal, LEATHER);
        }
        if model == CreatureModel::Human {
            return base(
                Plan::Biped,
                Style::Hero,
                SKIN,
                teal,
                Vec3::new(0.1, 0.3, 0.3),
            );
        }
        if matches!(model, CreatureModel::Bird | CreatureModel::Emu) {
            return Look {
                scale: 0.95,
                ..base(
                    Plan::Bird,
                    Style::Emu,
                    Vec3::new(0.62, 0.38, 0.17),
                    Vec3::new(0.72, 0.75, 0.8),
                    Vec3::new(0.62, 0.62, 0.66),
                )
            };
        }
        if matches!(model, CreatureModel::Serpent | CreatureModel::Snake) {
            return Look {
                scale: 1.45,
                ..base(
                    Plan::Serpent,
                    Style::Snake,
                    Vec3::new(0.27, 0.46, 0.2),
                    Vec3::new(0.82, 0.74, 0.3),
                    Vec3::new(0.85, 0.8, 0.62),
                )
            };
        }
        if matches!(model, CreatureModel::Unicorn | CreatureModel::BlackUnicorn) {
            return Look {
                scale: 1.1,
                eyes: Some(Accent::Violet),
                aura: Some(Accent::Violet),
                stride: 0.8,
                ..base(
                    Plan::Quadruped,
                    Style::Unicorn,
                    // Display-space charcoal remains black after the shared
                    // sRGB decode, with enough blue-violet value to show form.
                    Vec3::new(0.16, 0.17, 0.235),
                    Vec3::new(0.3, 0.24, 0.42),
                    Vec3::new(0.24, 0.25, 0.31),
                )
            };
        }
        if matches!(model, CreatureModel::Quagga | CreatureModel::Equine) {
            return Look {
                stride: 0.85,
                ..base(
                    Plan::Quadruped,
                    if model == CreatureModel::Quagga {
                        Style::Quagga
                    } else {
                        Style::Horse
                    },
                    Vec3::new(0.55, 0.38, 0.22),
                    Vec3::new(0.88, 0.84, 0.74),
                    Vec3::new(0.2, 0.14, 0.1),
                )
            };
        }
        if model == CreatureModel::Centaur {
            return Look {
                scale: 1.05,
                stride: 0.8,
                ..base(
                    Plan::Centaur,
                    Style::Centaur,
                    Vec3::new(0.5, 0.29, 0.15),
                    SKIN * 0.92,
                    LEATHER,
                )
            };
        }
        if model == CreatureModel::Wisp {
            return Look {
                aura: Some(Accent::Ember),
                ..base(
                    Plan::Floater,
                    Style::Wisp,
                    Vec3::new(1.0, 0.5, 0.2),
                    Vec3::ONE,
                    Vec3::ONE,
                )
            };
        }
        if model == CreatureModel::Ice {
            return Look {
                scale: 1.15,
                aura: Some(Accent::Travel),
                ..base(
                    Plan::Floater,
                    Style::Ice,
                    Vec3::new(0.7, 0.85, 0.95),
                    Vec3::ONE,
                    Vec3::ONE,
                )
            };
        }
        if model == CreatureModel::Yeti {
            return Look {
                scale: 1.22,
                hunch: 0.3,
                stride: 0.8,
                eyes: Some(Accent::Travel),
                ..base(
                    Plan::Biped,
                    Style::Yeti,
                    Vec3::new(0.26, 0.29, 0.38),
                    Vec3::new(0.9, 0.91, 0.94),
                    Vec3::new(0.75, 0.8, 0.86),
                )
            };
        }
        if model == CreatureModel::Guardian {
            return Look {
                scale: 1.18,
                eyes: Some(Accent::Teal),
                stride: 0.75,
                ..base(
                    Plan::Biped,
                    Style::Guardian,
                    Vec3::new(0.64, 0.6, 0.55),
                    Vec3::new(0.55, 0.52, 0.48),
                    Vec3::new(0.3, 0.42, 0.28),
                )
            };
        }
        if let Some(look) = Self::rogue(model, &base) {
            return look;
        }
        if model == CreatureModel::Hobgoblin {
            return Look {
                scale: 0.95,
                hunch: 0.15,
                eyes: None,
                ..base(
                    Plan::Biped,
                    Style::Hobgoblin,
                    Vec3::new(0.8, 0.52, 0.3),
                    Vec3::new(0.3, 0.27, 0.22),
                    IRON,
                )
            };
        }
        if model == CreatureModel::Zombie {
            return Look {
                hunch: 0.25,
                stride: 0.7,
                eyes: Some(Accent::White),
                ..base(
                    Plan::Biped,
                    Style::Zombie,
                    Vec3::new(0.44, 0.6, 0.42),
                    Vec3::new(0.35, 0.3, 0.24),
                    Vec3::new(0.25, 0.22, 0.2),
                )
            };
        }
        if model == CreatureModel::Vampire {
            return Look {
                eyes: Some(Accent::Danger),
                ..base(
                    Plan::Biped,
                    Style::Vampire,
                    Vec3::new(0.86, 0.84, 0.9),
                    DARK,
                    Vec3::new(0.5, 0.06, 0.08),
                )
            };
        }
        if matches!(
            model,
            CreatureModel::Sentinel | CreatureModel::RedSentinel | CreatureModel::BlueSentinel
        ) {
            let tabard = match model {
                CreatureModel::RedSentinel => Vec3::new(0.66, 0.16, 0.13),
                CreatureModel::BlueSentinel => Vec3::new(0.18, 0.3, 0.68),
                _ => Vec3::new(0.4, 0.4, 0.42),
            };
            return base(Plan::Biped, Style::Sentinel, SKIN, tabard, STEEL);
        }
        if matches!(model, CreatureModel::Mage | CreatureModel::RedMage) {
            let robe = if model == CreatureModel::RedMage {
                Vec3::new(0.66, 0.16, 0.13)
            } else {
                Vec3::new(0.22, 0.42, 0.44)
            };
            return Look {
                aura: None,
                ..base(
                    Plan::Biped,
                    Style::Caster,
                    SKIN,
                    robe,
                    Vec3::new(0.9, 0.75, 0.4),
                )
            };
        }
        if model == CreatureModel::Scout {
            return base(
                Plan::Biped,
                Style::Scout,
                SKIN * 0.9,
                Vec3::new(0.24, 0.27, 0.18),
                LEATHER,
            );
        }
        let tint = Vec3::new(0.4, 0.48, 0.5);
        base(Plan::Biped, Style::Common, SKIN, tint * 0.6, LEATHER)
    }

    /// The Rogue scenario's own monsters, each from its concept sheet.
    fn rogue(
        model: CreatureModel,
        base: &dyn Fn(Plan, Style, Vec3, Vec3, Vec3) -> Look,
    ) -> Option<Look> {
        let rgb = Vec3::new;
        let look = match model {
            CreatureModel::Orc => Look {
                scale: 1.04,
                hunch: 0.08,
                stride: 0.9,
                ..base(
                    Plan::Biped,
                    Style::Orc,
                    rgb(0.52, 0.6, 0.26),
                    rgb(0.36, 0.22, 0.13),
                    rgb(0.62, 0.12, 0.12),
                )
            },
            CreatureModel::Troll => Look {
                scale: 1.14,
                hunch: 0.22,
                stride: 0.8,
                ..base(
                    Plan::Biped,
                    Style::Troll,
                    rgb(0.66, 0.56, 0.24),
                    rgb(0.36, 0.38, 0.22),
                    rgb(0.32, 0.18, 0.12),
                )
            },
            CreatureModel::Leprechaun => Look {
                scale: dungeon::SMALL_FOLK,
                stride: 1.25,
                ..base(
                    Plan::Biped,
                    Style::Leprechaun,
                    SKIN,
                    rgb(0.12, 0.38, 0.22),
                    GILT,
                )
            },
            CreatureModel::Nymph => Look {
                scale: 0.96,
                stride: 1.05,
                ..base(
                    Plan::Biped,
                    Style::Nymph,
                    SKIN,
                    rgb(0.3, 0.5, 0.18),
                    rgb(0.8, 0.66, 0.25),
                )
            },
            CreatureModel::Medusa => Look {
                eyes: Some(Accent::Amber),
                ..base(
                    Plan::Biped,
                    Style::Medusa,
                    rgb(0.62, 0.66, 0.4),
                    rgb(0.42, 0.12, 0.24),
                    rgb(0.78, 0.52, 0.24),
                )
            },
            CreatureModel::Ghost | CreatureModel::SolidGhost => base(
                Plan::Biped,
                if model == CreatureModel::Ghost {
                    Style::Ghost
                } else {
                    Style::SolidGhost
                },
                rgb(0.77, 0.71, 0.61),
                rgb(0.84, 0.82, 0.71),
                rgb(0.59, 0.73, 0.71),
            ),
            CreatureModel::Phantom => Look {
                eyes: Some(Accent::Travel),
                stride: 0.9,
                ..base(
                    Plan::Biped,
                    Style::Phantom,
                    rgb(0.66, 0.72, 0.82),
                    rgb(0.36, 0.3, 0.55),
                    rgb(0.24, 0.2, 0.36),
                )
            },
            CreatureModel::Wraith => Look {
                scale: 1.04,
                hunch: 0.1,
                eyes: Some(Accent::Teal),
                stride: 0.85,
                ..base(
                    Plan::Biped,
                    Style::Wraith,
                    rgb(0.62, 0.68, 0.76),
                    rgb(0.18, 0.2, 0.26),
                    rgb(0.18, 0.42, 0.42),
                )
            },
            CreatureModel::Bat => Look {
                scale: 0.82,
                stride: 1.4,
                ..base(
                    Plan::Bird,
                    Style::Bat,
                    rgb(0.56, 0.32, 0.18),
                    rgb(0.42, 0.2, 0.26),
                    rgb(0.86, 0.74, 0.56),
                )
            },
            CreatureModel::Kestrel => Look {
                scale: 0.8,
                stride: 1.4,
                ..base(
                    Plan::Bird,
                    Style::Kestrel,
                    rgb(0.72, 0.38, 0.18),
                    rgb(0.92, 0.8, 0.62),
                    rgb(0.52, 0.56, 0.62),
                )
            },
            CreatureModel::Griffin => Look {
                scale: 1.06,
                stride: 0.8,
                ..base(
                    Plan::Quadruped,
                    Style::Griffin,
                    rgb(0.74, 0.5, 0.24),
                    rgb(0.94, 0.88, 0.72),
                    rgb(0.12, 0.42, 0.42),
                )
            },
            CreatureModel::Dragon => Look {
                scale: 1.22,
                stride: 0.65,
                ..base(
                    Plan::Quadruped,
                    Style::Dragon,
                    rgb(0.72, 0.2, 0.12),
                    rgb(0.9, 0.74, 0.52),
                    rgb(0.5, 0.12, 0.14),
                )
            },
            CreatureModel::Jabberwock => Look {
                scale: 1.12,
                stride: 0.75,
                ..base(
                    Plan::Quadruped,
                    Style::Jabberwock,
                    rgb(0.32, 0.46, 0.26),
                    rgb(0.88, 0.78, 0.6),
                    rgb(0.9, 0.48, 0.16),
                )
            },
            CreatureModel::Aquator => Look {
                scale: 0.95,
                stride: 1.6,
                ..base(
                    Plan::Quadruped,
                    Style::Aquator,
                    rgb(0.16, 0.5, 0.52),
                    rgb(0.9, 0.84, 0.66),
                    rgb(0.9, 0.42, 0.12),
                )
            },
            CreatureModel::Xeroc => Look {
                scale: 0.92,
                stride: 1.7,
                ..base(
                    Plan::Quadruped,
                    Style::Xeroc,
                    rgb(0.46, 0.28, 0.34),
                    rgb(0.78, 0.66, 0.48),
                    rgb(0.62, 0.16, 0.2),
                )
            },
            CreatureModel::Flytrap => base(
                Plan::Rooted,
                Style::Flytrap,
                rgb(0.36, 0.58, 0.22),
                rgb(0.72, 0.18, 0.16),
                rgb(0.94, 0.88, 0.66),
            ),
            CreatureModel::Rattlesnake => Look {
                scale: 1.45,
                ..base(
                    Plan::Serpent,
                    Style::Rattlesnake,
                    rgb(0.5, 0.48, 0.24),
                    rgb(0.78, 0.64, 0.36),
                    rgb(0.88, 0.82, 0.62),
                )
            },
            _ => return None,
        };
        Some(look)
    }

    /// Whether this individual is a woman.
    pub fn woman(&self) -> bool {
        self.v.woman
    }

    /// A woman's resolved chest contour and volume, for review logs.
    pub fn bust_summary(&self) -> Option<String> {
        let bust = match self.plan {
            Plan::Biped if self.v.woman => anatomy::HumanoidBody::resolve(self).bust?,
            Plan::Centaur => anatomy::centaur_bust(self)?,
            _ => return None,
        };
        Some(format!("{:?}:{:.2}", bust.contour, bust.volume))
    }

    /// Height of the head's top, for labels.
    pub fn height(&self) -> f32 {
        let h = match (self.plan, self.style) {
            (_, Style::Bat | Style::Kestrel) => 1.9,
            (_, Style::Dragon) => 1.55,
            (_, Style::Griffin) => 1.45,
            (_, Style::Jabberwock) => 1.8,
            (_, Style::Aquator) => 0.85,
            (_, Style::Xeroc) => 0.72,
            (Plan::Arthropod, _) => {
                if dungeon::airborne(self.model) {
                    1.65
                } else {
                    0.84
                }
            }
            _ if self.model == CreatureModel::BileDemon => 1.32,
            (Plan::Biped, _) => 1.85,
            (Plan::Bird, _) => 1.75,
            (Plan::Quadruped, _) => 1.7,
            (Plan::Centaur, _) => 2.2,
            (Plan::Serpent, _) => 0.6,
            (Plan::Floater, _) => 1.6,
            (Plan::Rooted, _) => 1.3,
            (Plan::Marker, _) => 1.0,
        };
        h * self.scale
    }

    pub fn light(&self) -> Option<(Color, f32)> {
        match self.model {
            CreatureModel::Firefly => return Some((Accent::Amber.light(), 5500.)),
            CreatureModel::Unicorn => return Some((Accent::Gold.light(), 3000.)),
            _ => {}
        }
        match self.style {
            Style::Wisp => Some((Accent::Ember.light(), 30_000.0)),
            Style::Ice => Some((Accent::Travel.light(), 18_000.0)),
            Style::Caster => self.aura.map(|a| (a.light(), 6_000.0)),
            Style::Unicorn => Some((Accent::Violet.light(), 5_000.0)),
            _ => None,
        }
    }
}

/// Bold Storybook visual presence relative to dungeon cells. This is an art
/// scale, not a conversion to real-world feet or authoritative occupied cells.
pub const BODY_SCALE: f32 = 0.74;

/// The joints a rig may have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub enum J {
    Lift,
    Hips,
    Torso,
    Head,
    ArmL,
    ForeL,
    HandL,
    ArmR,
    ForeR,
    HandR,
    LegL,
    ShinL,
    LegR,
    ShinR,
    Body,
    Neck,
    Snout,
    Tail,
    FL,
    FLs,
    FR,
    FRs,
    BL,
    BLs,
    BR,
    BRs,
    Core,
    FootL,
    FootR,
    HoofFL,
    HoofFR,
    HoofBL,
    HoofBR,
    /// Wings: the arm from the shoulder, and the hand that carries the tip.
    WingL,
    WingR,
    WingTipL,
    WingTipR,
    /// A lower jaw, or a flytrap's lower lobe.
    Jaw,
    /// Paired upper fangs that fold into a closed serpent mouth.
    Fangs,
    /// Paired sockets for walking legs or flexible eye stalks.
    Crawl0,
    Crawl1,
    Crawl2,
    Crawl3,
    Crawl4,
    Crawl5,
    Crawl6,
    Crawl7,
    Knee0,
    Knee1,
    Knee2,
    Knee3,
    Knee4,
    Knee5,
    Knee6,
    Knee7,
    SecondHead,
    SecondJaw,
    MandibleL,
    MandibleR,
    FlailL,
    FlailR,
    TailTip,
    BrowL,
    BrowR,
    Lids,
    /// The Centaur's cosmetic spear pivots independently of its actual grip.
    CentaurSpear,
}
mod dungeon;
const JOINTS: usize = J::CentaurSpear as usize + 1;

/// A beast's terminal limb can support weight or remain free to grasp.
/// Joint names stay stable; recipes choose behavior independently of species.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LimbRole {
    Support,
    Grasp,
}

/// Generated body geometry, excluding held props and presentation decorations.
/// Loose deformation bounds are excluded separately by camera measurements.
#[derive(Component)]
pub(crate) struct BodySurface;

/// Default Centaur weapon decoration, hidden when a real weapon is visible.
#[derive(Component)]
pub(crate) struct AuthoredCentaurSpear;

#[derive(Component)]
pub struct Rig {
    model: CreatureModel,
    pub plan: Plan,
    pub(crate) detail: detail::Levels,
    /// Resolved anatomy; shared by mesh generation, fitting and support.
    humanoid: Option<anatomy::HumanoidBody>,
    joints: [Option<Entity>; JOINTS],
    rest: [Vec3; JOINTS],
    /// Serpent segments or floater motes, posed directly.
    segments: Vec<Entity>,
    /// Rooted glow tongues of a Wisp, sharing one cached mesh but independently posed.
    wisp_flames: Option<Box<[Entity; 3]>>,
    /// Small immutable support profiles for rigid hanging accessories.
    pendant_contacts: Option<Box<[anatomy::PendantContact; 2]>>,
    /// Continuous caster garment with an owned mesh and shared material.
    robe: Option<robe::RobeRig>,
    aprons: Vec<apron::Panel>,
    hip_garments: Vec<skirt_motion::Panel>,
    /// Current logical cloth relief, independent of mesh publication cadence.
    hip_relief: Option<skirt_motion::ReliefLegs>,
    apron_contacts: Vec<visual_contact::Part>,
    /// Instance-owned connected shoulder sheets; materials remain shared.
    cloaks: Vec<cloak::CloakRig>,
    high_back: Option<Box<cloak::high_back::Skin>>,
    /// Instance-owned loose hair fitted against the composed torso layers.
    hair: Option<hair_contact::HairRig>,
    veil: Option<geometry::veil::GroundDrape>,
    visual_contacts: Vec<visual_contact::Part>,
    /// Actual head geometry for dependent study mantle collars only. Kept apart
    /// from arm/hand support so it cannot change legacy hair or cape free edges.
    cloth_head_contacts: Vec<visual_contact::Part>,
    /// The biped has no crown covering that would obstruct a scalp scratch.
    scalp_exposed: bool,
    /// Model-authored held decorations in actual grip order. They reserve
    /// the visual gesture socket but are not disclosed equipment.
    authored_grips: [bool; 2],
    /// Resolved palm meshes that can perform open-hand gestures, in grip order.
    open_palms: [bool; 2],
    /// Distal reach of each rendered hand from its grip, including hand scale.
    palm_reach: [f32; 2],
    /// Compact surface samples for rigid joints that require ground contact.
    ground_support: Vec<anatomy::JointFloorSupport>,
    shield: Option<Entity>,
    stride: f32,
    hunch: f32,
    style: Style,
    /// Overall size, applied to whole-body offsets (lunges, falls).
    scale: f32,
    /// A four-legged beast's ankle height with its soles on the floor.
    ankle_floor: f32,
    /// Leg length relative to a horse's, scaling crouch and step height.
    legs: f32,
    /// Front left/right, rear left/right, in the support solver's slot order.
    limb_roles: [LimbRole; 4],
    /// Half the body's width, the height it lies at when fallen on its side.
    girth: f32,
    /// Hanging cloth that swings on its own as the wearer moves.
    drapes: Vec<(Entity, Drape)>,
    ghost_cloth: Vec<ghost_motion::Cloth>,
    /// Skirt layers sharing a waist pivot and fitted clearance move together.
    skirt_layers: Vec<Entity>,
}

/// How a piece of hanging cloth swings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Drape {
    /// A cloak or cape from the shoulders: it flares back as its wearer
    /// travels and trails through turns.
    Cloak,
    /// A skirt, kilt, coat tails or rags from the hips, of this length: it
    /// sways with the stride, longer cloth more slowly and less far.
    Skirt(f32),
    /// Long loose hair from the crown: it trails through turns, lifts and
    /// settles with each step and stirs at rest.
    Hair,
}

impl Rig {
    /// The supported upper-body pose can be humanoid even above a
    /// four-legged platform. Require the actual installed hand sockets.
    fn has_hand_cues(&self) -> bool {
        matches!(self.plan, Plan::Biped | Plan::Centaur)
            && GripSide::ALL
                .into_iter()
                .all(|side| self.joint(side.joint()).is_some())
    }

    /// Classify separate moving layers without reading hair state on a worker.
    pub(crate) fn drape_roots(&self) -> impl Iterator<Item = (Entity, &'static str)> + '_ {
        self.drapes
            .iter()
            .map(|&(entity, kind)| {
                (
                    entity,
                    if kind == Drape::Hair {
                        "loose_hair"
                    } else {
                        "drapes"
                    },
                )
            })
            .chain(self.cloaks.iter().map(|cloak| (cloak.entity, "drapes")))
            .chain(self.skirt_layers.iter().map(|&entity| (entity, "drapes")))
            .chain(self.hair.iter().map(|hair| (hair.entity, "loose_hair")))
    }

    /// The proportions installed by mesh generation, not a requested appearance.
    pub(crate) fn biped_body_diagnostics(&self) -> Option<&'static str> {
        self.humanoid
            .map(|body| if body.woman { "feminine" } else { "masculine" })
    }

    /// Bounded per-layer shape and CPU evidence for review captures.
    pub(crate) fn cloth_contact_diagnostics(
        &self,
        meshes: &Assets<Mesh>,
        skins: &Query<(&Mesh3d, &bevy::mesh::skinning::SkinnedMesh)>,
        joints: &Query<&GlobalTransform>,
    ) -> Vec<serde_json::Value> {
        let mut layers: Vec<_> = self
            .cloaks
            .iter()
            .filter_map(cloak::CloakRig::contact_diagnostics)
            .collect();
        if let Some(skin) = &self.high_back {
            layers.extend(skin.diagnostics(meshes, skins, joints));
        }
        layers
    }

    /// Cumulative failed solves for this rig only; cache hits are not failures.
    pub(crate) fn cloth_contact_fallbacks(&self) -> u64 {
        self.cloaks
            .iter()
            .map(cloak::CloakRig::contact_fallbacks)
            .sum::<u64>()
            + self.aprons.iter().map(apron::Panel::rejected).sum::<u64>()
    }

    /// Capture-only workload metadata; main cape and mantle share the posed
    /// support, so per-cloak counts must not be summed as allocated storage.
    pub(crate) fn cloth_contact_workloads(&self) -> Vec<[usize; 3]> {
        self.cloaks
            .iter()
            .filter_map(cloak::CloakRig::contact_workload)
            .collect()
    }

    fn map_render_references(
        &mut self,
        entity: impl Fn(Entity) -> Entity,
        mut mesh: impl FnMut(&Handle<Mesh>) -> Handle<Mesh>,
    ) {
        self.shield = self.shield.map(&entity);
        for joint in self.joints.iter_mut().flatten() {
            *joint = entity(*joint);
        }
        for segment in &mut self.segments {
            *segment = entity(*segment);
        }
        if let Some(flames) = &mut self.wisp_flames {
            for flame in flames.iter_mut() {
                *flame = entity(*flame);
            }
        }
        for (drape, _) in &mut self.drapes {
            *drape = entity(*drape);
        }
        for cloth in &mut self.ghost_cloth {
            cloth.links = cloth.links.map(&entity);
        }
        for layer in &mut self.skirt_layers {
            *layer = entity(*layer);
        }
        if let Some(robe) = &mut self.robe {
            robe.map_entities(&entity);
            robe.map_mesh(&mut mesh);
        }
        self.hip_relief = None;
        for panel in &mut self.hip_garments {
            panel.map_references(&entity, &mut mesh);
        }
        for apron in &mut self.aprons {
            apron.map_references(&entity, &mut mesh);
        }
        if let Some(skin) = &mut self.high_back {
            skin.remap(&entity);
        }
        for cloak in &mut self.cloaks {
            cloak.map_references(&entity, &mut mesh);
        }
        if let Some(veil) = &mut self.veil {
            veil.train = entity(veil.train);
        }
        if let Some(hair) = &mut self.hair {
            hair.map_references(&entity, &mut mesh);
        }
    }
    /// Re-enter a preloaded review scene without retaining prior cloth/contact caches.
    pub(crate) fn reset_presentation(&mut self) {
        if let Some(veil) = &mut self.veil {
            veil.reset_motion();
        }
        self.hip_relief = None;
        for panel in &mut self.hip_garments {
            panel.invalidate();
        }
        if let Some(hair) = &mut self.hair {
            hair.reset_presentation();
        }
        if let Some(robe) = &mut self.robe {
            robe.invalidate();
        }
        for cloak in &mut self.cloaks {
            cloak.invalidate();
        }
    }

    /// Detach in-place mesh-deforming cloth/hair solvers so a generic stand-in
    /// template can safely share read-only `Handle<Mesh>`es across multiple
    /// pending instances without mutating a shared mesh asset.
    pub(crate) fn detach_mutable_mesh_solvers(&mut self) {
        self.robe = None;
        self.hip_garments.clear();
        self.hip_relief = None;
        self.aprons.clear();
        self.cloaks.clear();
        self.hair = None;
        self.veil = None;
        self.apron_contacts.clear();
        self.visual_contacts.clear();
        self.cloth_head_contacts.clear();
    }

    /// Clone a generic stand-in rig onto newly spawned joint entities.
    /// Mutable cloth/hair solvers are intentionally omitted so multiple
    /// pending instances can share the template's read-only mesh handles.
    pub(crate) fn clone_standin(&self, entity: impl Fn(Entity) -> Entity) -> Self {
        Self {
            model: self.model,
            plan: self.plan,
            detail: default(),
            humanoid: self.humanoid,
            joints: self.joints.map(|j| j.map(&entity)),
            rest: self.rest,
            segments: self.segments.iter().copied().map(&entity).collect(),
            wisp_flames: self
                .wisp_flames
                .as_ref()
                .map(|flames| Box::new((**flames).map(&entity))),
            pendant_contacts: self.pendant_contacts.clone(),
            robe: None,
            aprons: Vec::new(),
            hip_garments: Vec::new(),
            hip_relief: None,
            apron_contacts: Vec::new(),
            cloaks: Vec::new(),
            high_back: self.high_back.clone().map(|mut skin| {
                skin.remap(&entity);
                skin
            }),
            hair: None,
            veil: None,
            visual_contacts: Vec::new(),
            cloth_head_contacts: Vec::new(),
            scalp_exposed: self.scalp_exposed,
            authored_grips: self.authored_grips,
            open_palms: self.open_palms,
            palm_reach: self.palm_reach,
            ground_support: self.ground_support.clone(),
            shield: self.shield.map(&entity),
            stride: self.stride,
            hunch: self.hunch,
            style: self.style,
            scale: self.scale,
            ankle_floor: self.ankle_floor,
            legs: self.legs,
            limb_roles: self.limb_roles,
            girth: self.girth,
            drapes: self
                .drapes
                .iter()
                .map(|(e, drape)| (entity(*e), *drape))
                .collect(),
            ghost_cloth: Vec::new(),
            skirt_layers: self.skirt_layers.iter().copied().map(&entity).collect(),
        }
    }

    /// Keep text over the resting head without inheriting breathing or gait bob.
    pub(crate) fn nameplate_offset(&self, yaw: f32) -> Vec3 {
        let forward = match self.plan {
            Plan::Centaur => self.rest[J::Torso as usize].z,
            Plan::Biped if self.hunch != 0.0 => self.rest[J::Head as usize].y * self.hunch.sin(),
            _ => return Vec3::ZERO,
        };
        let (sin, cos) = yaw.sin_cos();
        Vec3::new(sin, 0.0, cos) * (forward * self.scale)
    }

    pub fn joint(&self, j: J) -> Option<Entity> {
        self.joints[j as usize]
    }

    fn supports(&self, terminal: J) -> bool {
        let slot = match terminal {
            J::HoofFL => 0,
            J::HoofFR => 1,
            J::HoofBL => 2,
            J::HoofBR => 3,
            _ => return true,
        };
        self.limb_roles[slot] == LimbRole::Support
    }

    /// Authored bent landmarks own the knee direction; straight legacy chains
    /// retain their family's conventional fore/hind bend.
    fn support_bend(&self, shin: J, terminal: J, fallback: f32) -> f32 {
        let upper = self.rest[shin as usize];
        let target = upper + self.rest[terminal as usize];
        let direction = target.normalize_or(Vec3::NEG_Y);
        let knee = upper - direction * upper.dot(direction);
        if knee.z.abs() > 0.025 {
            knee.z.signum()
        } else {
            fallback
        }
    }
}

/// Visual release choices supported by the disclosed grip. A missing or
/// ambiguous launcher uses body language rather than a made-up equipment cue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ProjectileMotion {
    Launch(GripSide, tor_client_3d_model::ItemModel),
    Toss,
    Brace,
}

/// What a creature is doing: one motion for each kind of ability.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    /// Neutral action for an unfamiliar authored technique.
    Gesture,
    /// A fey feint, a quick reach, then a close-handed withdrawal.
    Filch,
    /// A plain swing, bite, peck or kick.
    Strike,
    /// An unarmed ghost reaches out instead of swinging an unseen weapon.
    SpectralTouch,
    /// A straight lunge with the point (Measured Cut).
    Thrust,
    /// A follow-up blow from the other side (Second and Third Strike).
    Combo(bool),
    /// A low twisting hook at a joint (Dislocating Strike).
    Hook,
    /// A shield punch that knocks the guard aside (Open the Guard).
    Bash,
    /// Driving forward with the whole body (Pressure).
    Shove,
    /// An overhead smash (Rattling Blow).
    Heavy,
    /// Studying the foe, weapon raised (Read the Rhythm).
    Focus,
    /// A spell flung at the target (Spark Lance).
    Cast(Accent),
    /// A curse woven at the target (Falter).
    Hex,
    /// A terrible cry (Fear).
    Fear,
    /// Life pulled out of the target (Drain Vitality).
    Drain,
    /// A grasping touch that burns or freezes (Freezing Touch).
    Touch(Accent),
    /// Bracing or warding oneself (Brace for Impact, Shell).
    Guard(Accent),
    /// A careful step back behind the guard (Guarded Step).
    Step,
    /// Kneeling to bind one's wounds (Bind Wounds).
    Mend,
    /// Fire or frost breathed from an open jaw (Breath Weapon).
    Breath(Accent),
    /// A confusing stare (Confusing Gaze).
    Gaze,
    /// A venomous or corroding bite.
    Bite(Accent),
    /// A physical projectile release from a disclosed source.
    Projectile(ProjectileMotion),
    /// A jump straight up on the spot: crouch, spring, flight and landing.
    Jump,
}

impl Move {
    /// Recipes use disclosed content identity; captions never choose mechanics.
    pub fn for_ability(id: &str, strike: Option<u16>) -> Move {
        Self::for_known_ability(id, strike).unwrap_or(Move::Gesture)
    }

    /// Exact presentation recipe, with no fallback for misspelled content IDs.
    pub(crate) fn for_known_ability(id: &str, strike: Option<u16>) -> Option<Move> {
        Some(match id {
            "basic_melee" if strike.is_some_and(|s| s > 0) => Move::Combo(strike.unwrap() % 2 == 1),
            "basic_melee" => Move::Strike,
            "measured_cut" => Move::Thrust,
            "dislocating_strike" => Move::Hook,
            "open_the_guard" => Move::Bash,
            "rattling_blow" => Move::Heavy,
            "read_the_rhythm" => Move::Focus,
            "spark_lance_fire" => Move::Cast(Accent::Ember),
            "spark_lance_cold" => Move::Cast(Accent::Travel),
            "falter" => Move::Hex,
            "filch_charm" | "filch_gold" => Move::Filch,
            "rogue.fear" => Move::Fear,
            "rogue.drain_vitality" => Move::Drain,
            "rogue.freezing_touch" => Move::Touch(Accent::Travel),
            "rogue.breath_weapon" => Move::Breath(Accent::Ember),
            "rogue.confusing_gaze" => Move::Gaze,
            "rogue.corrode" => Move::Touch(Accent::Amber),
            "rogue.energy_drain" => Move::Drain,
            "rogue.ambush_from_guise" => Move::Shove,
            "rogue.venomous_bite" => Move::Bite(Accent::Teal),
            "brace_for_impact" => Move::Guard(Accent::Gold),
            "shell_impact" | "shell_keen" | "shell_energy" => Move::Guard(Accent::Teal),
            "guarded_step" => Move::Step,
            "bind_wounds" => Move::Mend,
            _ => return None,
        })
    }

    pub(crate) fn for_body(self, model: CreatureModel, armed: bool) -> Self {
        if !armed
            && self == Self::Strike
            && matches!(model, CreatureModel::Ghost | CreatureModel::SolidGhost)
        {
            Self::SpectralTouch
        } else {
            self
        }
    }

    pub fn duration(self) -> f32 {
        match self {
            Move::Gesture | Move::Filch => 0.8,
            Move::Strike | Move::SpectralTouch => 0.62,
            Move::Thrust => 0.5,
            Move::Combo(_) => 0.55,
            Move::Hook => 0.65,
            Move::Bash => 0.6,
            Move::Shove => 0.65,
            Move::Heavy => 0.9,
            Move::Focus => 1.1,
            Move::Cast(_) => 0.85,
            Move::Hex => 0.9,
            Move::Fear => 0.95,
            Move::Drain => 1.15,
            Move::Touch(_) => 0.7,
            Move::Guard(_) => 1.1,
            Move::Step => 0.8,
            Move::Mend => 1.5,
            Move::Breath(_) => 1.2,
            Move::Gaze => 1.0,
            Move::Bite(_) => 0.6,
            Move::Projectile(_) => 0.72,
            Move::Jump => 1.15,
        }
    }

    /// When in the move the blow lands or the spell leaves the hand.
    pub fn impact(self) -> f32 {
        match self {
            Move::Gesture | Move::Filch => 0.4,
            Move::Strike | Move::SpectralTouch => 0.42,
            Move::Thrust => 0.38,
            Move::Combo(_) => 0.38,
            Move::Hook => 0.45,
            Move::Bash => 0.4,
            Move::Shove => 0.42,
            Move::Heavy => 0.55,
            Move::Focus => 0.5,
            Move::Cast(_) => 0.45,
            Move::Hex => 0.5,
            Move::Fear => 0.4,
            Move::Drain => 0.35,
            Move::Touch(_) => 0.45,
            Move::Guard(_) => 0.25,
            Move::Step => 0.3,
            Move::Mend => 0.6,
            Move::Breath(_) => 0.5,
            Move::Gaze => 0.5,
            Move::Bite(_) => 0.42,
            Move::Projectile(_) => 0.5,
            // The moment she leaves the ground.
            Move::Jump => JUMP_TAKEOFF,
        }
    }

    /// The simple hand/head cues leave leg choreography available to the
    /// actual rig's travel contract, rather than owning a physical step.
    fn upper_body_stride_cue(self) -> bool {
        matches!(self, Self::Gesture | Self::Focus | Self::Projectile(_))
    }

    /// Retain the incoming contact memory until the actual rig admits its
    /// stride or a jump gathers. Other cues must transfer or release it.
    fn retains_walk_at_entry(self, support: Option<StrikeEntrySupport>) -> bool {
        // A gesture can leave a biped's legs alone, but the same cue on
        // a bird or four-foot body owns a different support choreography.
        match support {
            Some(StrikeEntrySupport::Bird) => false,
            Some(StrikeEntrySupport::FourFoot) => self == Self::Jump,
            Some(StrikeEntrySupport::Biped) | None => {
                self == Self::Jump || self.upper_body_stride_cue()
            }
        }
    }

    fn uses_ground_contact_handoff(self) -> bool {
        // All these use the shared grounded action or authored beast contact
        // path. Gestures, spells, guards, jumps and projectile cues own their
        // separate support contracts and must not borrow this transfer.
        matches!(
            self,
            Move::Strike
                | Move::Thrust
                | Move::Bash
                | Move::Shove
                | Move::Heavy
                | Move::Hook
                | Move::Touch(_)
                | Move::Bite(_)
                | Move::Combo(_)
        )
    }

    /// Upper-body cues share the physical hand frame across body plans.
    /// Each cue owns only the grips permitted by its presentation.
    fn uses_hand_cue(self) -> bool {
        matches!(
            self,
            Self::Cast(_)
                | Self::Hex
                | Self::Focus
                | Self::Gesture
                | Self::Filch
                | Self::Gaze
                | Self::Drain
                | Self::Projectile(_)
        )
    }

    /// Whether the move uses an attack’s drive into its target.
    pub fn offensive(self) -> bool {
        !matches!(
            self,
            Move::Gesture
                | Move::Filch
                | Move::Guard(_)
                | Move::Step
                | Move::Focus
                | Move::Mend
                | Move::Projectile(_)
                | Move::Jump
        )
    }
}

/// When in a jump the feet leave the ground and meet it again.
const JUMP_TAKEOFF: f32 = 0.3;
const JUMP_LANDING: f32 = 0.7;

/// A jump at progress `t`: how deeply the knees bend (crouching before,
/// absorbing after), how high the body has risen, and how far the feet
/// tuck beneath it in flight.
pub(crate) fn jump_profile(t: f32) -> (f32, f32, f32) {
    let flight = ((t - JUMP_TAKEOFF) / (JUMP_LANDING - JUMP_TAKEOFF)).clamp(0.0, 1.0);
    let airborne = t > JUMP_TAKEOFF && t < JUMP_LANDING;
    let rise = if airborne {
        0.3 * 4.0 * flight * (1.0 - flight)
    } else {
        0.0
    };
    let tuck = if airborne {
        (std::f32::consts::PI * flight).sin()
    } else {
        0.0
    };
    let gather = if t < JUMP_TAKEOFF {
        // Down into the crouch, then driving up out of it.
        let k = t / JUMP_TAKEOFF;
        (std::f32::consts::PI * animation::ease(k)).sin()
    } else if t > JUMP_LANDING {
        // Ease into landing absorption, then straighten. Fractional powers
        // of k give the torso and head unbounded speed at first contact.
        let k = (t - JUMP_LANDING) / (1.0 - JUMP_LANDING);
        0.85 * (std::f32::consts::PI * animation::ease(k)).sin()
    } else {
        0.0
    };
    (gather, rise, tuck)
}

/// Renderer-only support memory. Each leg retains one ankle point and its
/// landing heading; swing and settling derive their targets from that point.
#[derive(Clone, Copy)]
struct WalkFoot {
    world: Vec3,
    yaw: f32,
    phase: f32,
    lifted: f32,
    settle_order: u8,
    settled: bool,
}

#[derive(Clone, Copy)]
struct StrikeEntryFoot {
    ankle: Vec3,
    sole: Quat,
    planted: bool,
}

/// A real grounded rig can pass its presented feet to a compatible action.
/// This is independent of the eventual ability and independent of species.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StrikeEntrySupport {
    Biped,
    Bird,
    FourFoot,
}

#[derive(Clone, Copy)]
struct StrikeEntry {
    rig: Entity,
    time: f32,
    root: Vec3,
    support: StrikeEntrySupport,
    feet: [StrikeEntryFoot; 2],
    rear_feet: Option<[StrikeEntryFoot; 2]>,
}

#[derive(Clone, Copy)]
struct StrikeEntryTransfer {
    seed: StrikeEntry,
    action: Move,
    cue_time: f32,
}

impl StrikeEntryTransfer {
    fn admit(seed: StrikeEntry, action: Move, cue_time: f32) -> Option<Self> {
        const MAX_SEED_AGE_SECS: f32 = 0.08;
        (action.uses_ground_contact_handoff()
            && (0.0..=MAX_SEED_AGE_SECS).contains(&(cue_time - seed.time)))
        .then_some(Self {
            seed,
            action,
            cue_time,
        })
    }
}

#[derive(Default)]
struct WalkContacts {
    rig: Option<Entity>,
    /// The admitted rig's actual support role, not the next action's guess.
    support: Option<StrikeEntrySupport>,
    feet: [Option<WalkFoot>; 4],
    blend: f32,
    settle: Option<f32>,
    strike_entry: Option<StrikeEntry>,
}

/// Physical gesture and effect origin are selected from the same disclosed
/// grip availability. No held item is assumed to be the source of a spell.
#[derive(Clone, Copy, PartialEq, Eq)]
enum InvocationKind {
    Cast,
    Hex,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InvocationHands {
    Lead(GripSide),
    Pair,
    Braced,
}

impl InvocationKind {
    fn hands(self, available: HandAvailability) -> InvocationHands {
        if self == Self::Hex && available.free == [true, true] {
            InvocationHands::Pair
        } else {
            available
                .lead_grip()
                .map_or(InvocationHands::Braced, InvocationHands::Lead)
        }
    }
}

/// Presentation capabilities of the fitted hands and their actual attachments.
/// Keep open-palm gestures distinct from gestures that only need a free grip.
#[derive(Clone, Copy)]
struct HandAvailability {
    free: [bool; 2],
    palms: [bool; 2],
}

impl HandAvailability {
    fn new(rig: &Rig, occupied: [bool; 2]) -> Self {
        let free = GripSide::ALL.map(|side| {
            !occupied[side.index()]
                && !rig.authored_grips[side.index()]
                && !(side == GripSide::Left && rig.shield.is_some())
        });
        Self {
            free,
            palms: GripSide::ALL.map(|side| rig.open_palms[side.index()] && free[side.index()]),
        }
    }

    fn free_grip(self, side: GripSide) -> bool {
        self.free[side.index()]
    }

    /// Prefer the authored right-side gesture, then its left counterpart.
    /// No available grip means the cue must use non-hand body language.
    fn lead_grip(self) -> Option<GripSide> {
        GripSide::ALL.into_iter().find(|&side| self.free_grip(side))
    }

    fn free_palm(self, side: GripSide) -> bool {
        self.palms[side.index()]
    }
}

/// The last live clock, speed and action that can contribute to a fall.
#[derive(Clone, Copy)]
struct DeathEntry {
    started_at: f32,
    /// Time from the cue to the likely hit, excluding corridor-facing pre-roll.
    impact_delay: f32,
    speed: f32,
    ghost_bank: f32,
    action: Option<(Move, f32)>,
}

#[derive(Component)]
pub struct Anim {
    pub yaw: f32,
    pub target_yaw: Option<f32>,
    // A movement heading can outlive a stride. Only explicit cue targets lock it.
    action_has_target: bool,
    walk: f32,
    speed: f32,
    /// Current observation and the presentation blend toward that pose.
    pub(crate) airborne: bool,
    flight: f32,
    climb: f32,
    /// Smoothed visual turn lean, used by the legless ghost rig.
    ghost_bank: f32,
    /// Signed vertical travel of the ghost's root, for the damped cloth links.
    ghost_climb: f32,
    contacts: WalkContacts,
    strike_entry: Option<StrikeEntryTransfer>,
    transition: animation::transition::Transition,
    last: Vec3,
    time: f32,
    seed: f32,
    pub action: Option<(Move, f32)>,
    /// Seconds until a hit lands (negative while waiting), then its age.
    hurt: Option<f32>,
    dodge: Option<f32>,
    // Keep the last active recoil when a second cue is scheduled mid-pose.
    previous_hurt: Option<f32>,
    previous_dodge: Option<f32>,
    /// Death progress, 0 to 1. A corpse holds 1.
    pub dead: Option<f32>,
    death_motion: DeathMotion,
    /// Last live frame used by appendages that blend into their fall.
    death_entry: Option<DeathEntry>,
    /// How far down it still is after being revived: it rises out of its
    /// death pose instead of snapping upright.
    fallen: f32,
    /// How fully the idle fidgets are in play, easing between actions.
    rest: f32,
    /// Hold the rest pose without fidgets, for portraits.
    pub quiet: bool,
    /// Skipped frames and seconds since fitting a distant idle cloak. None forces a fresh fit.
    idle_cloak_wait: Option<(u8, f32)>,
    /// Independent of cloak slots because a rig may own either or both.
    idle_hip_wait: Option<(u8, f32)>,
    /// Priority scheduling age travels with the wearer across query reorderings.
    cloak_skips: u32,
    /// Cosmetic walking expression, independent of body and outfit identity.
    pub carriage: WalkingCarriage,
    /// Play this antic from the start of the clock, for studies.
    pub antic: Option<u32>,
    trick: Option<animation::AnticFrame>,
    /// Actual attached props, in grip order (not part of the shape key).
    held_props: [bool; 2],
    /// Native weapon carriage, selected from actual equipped items.
    signature_grips: [bool; 2],
}

impl Anim {
    /// Explicit studies select a local antic without changing other actors'
    /// boredom clock or the ordinary gameplay cadence.
    fn antic_strength(&self, boredom: f32) -> f32 {
        if self.antic.is_some() {
            1.0
        } else {
            boredom
        }
    }

    fn hands(&self, rig: &Rig) -> HandAvailability {
        HandAvailability::new(rig, self.held_props)
    }

    fn free_grip(&self, rig: &Rig, side: GripSide) -> bool {
        self.hands(rig).free_grip(side)
    }

    fn both_grips_free(&self, rig: &Rig) -> bool {
        self.hands(rig).free.into_iter().all(|free| free)
    }

    fn free_palm(&self, rig: &Rig, side: GripSide) -> bool {
        self.hands(rig).free_palm(side)
    }

    /// Move the wearer's clocks and reactions to a replacement rig. The
    /// previous joint samples and garment fit belong to the outgoing rig.
    pub(crate) fn take_for_refit(&mut self) -> Self {
        let mut carried = std::mem::replace(self, Self::new(0, self.last));
        carried.idle_cloak_wait = None;
        carried.idle_hip_wait = None;
        carried.cloak_skips = 0;
        carried.transition = Default::default();
        carried.contacts = WalkContacts::default();
        carried.strike_entry = None;
        carried
    }

    pub(crate) fn set_flight(&mut self, airborne: bool, snap: bool) {
        self.airborne = airborne;
        if snap {
            self.flight = if airborne { 1. } else { 0. };
            self.climb = 0.;
        }
    }

    fn advance_flight(&mut self, elapsed: f32, dy: f32, placed: bool) {
        if placed {
            self.set_flight(self.airborne, true);
            return;
        }
        let step = elapsed / 0.22;
        self.flight = if self.airborne {
            (self.flight + step).min(1.)
        } else {
            (self.flight - step).max(0.)
        };
        let rise = (dy / elapsed.max(0.001)).clamp(-1., 1.);
        self.climb += (rise - self.climb) * (1. - (-elapsed * 14.).exp());
    }

    pub(crate) fn snap(&mut self, at: Vec3) {
        self.idle_cloak_wait = None;
        self.idle_hip_wait = None;
        self.cloak_skips = 0;
        self.trick = None;
        self.transition = Default::default();
        self.last = at;
        self.speed = 0.0;
        self.contacts = WalkContacts::default();
    }

    pub fn new(seed: u64, at: Vec3) -> Self {
        Self {
            yaw: rand(seed, 1) * TAU,
            target_yaw: None,
            action_has_target: false,
            walk: 0.0,
            speed: 0.0,
            airborne: false,
            flight: 0.,
            climb: 0.,
            ghost_bank: 0.0,
            ghost_climb: 0.0,
            contacts: WalkContacts::default(),
            strike_entry: None,
            transition: Default::default(),
            last: at,
            time: 0.0,
            seed: rand(seed, 2) * 10.0,
            action: None,
            hurt: None,
            dodge: None,
            previous_hurt: None,
            previous_dodge: None,
            dead: None,
            death_motion: DeathMotion::default(),
            death_entry: None,
            fallen: 0.0,
            rest: 1.0,
            quiet: false,
            idle_cloak_wait: None,
            idle_hip_wait: None,
            cloak_skips: 0,
            carriage: WalkingCarriage::Native,
            antic: None,
            trick: None,
            held_props: [false; 2],
            signature_grips: [false; 2],
        }
    }

    pub fn corpse(seed: u64) -> Self {
        Self {
            dead: Some(1.0),
            // A discovered body is already settled, unlike a living creature
            // entering its fall. Do not fade a living idle pose into this body.
            rest: 0.0,
            ..Self::new(seed, Vec3::ZERO)
        }
    }

    pub(crate) fn cancel_action(&mut self) {
        if self.action.take().is_some() {
            self.transition.begin(None);
        }
    }

    pub fn act(&mut self, action: Move) {
        self.act_facing(action, None);
    }

    pub(crate) fn act_facing(&mut self, action: Move, facing: Option<f32>) {
        self.action_has_target = facing.is_some();
        if facing.is_some() {
            self.target_yaw = facing;
        }
        let interrupted = self.action.is_some();
        let retain_walk = !interrupted && action.retains_walk_at_entry(self.contacts.support);
        self.strike_entry = if !interrupted {
            self.contacts
                .strike_entry
                .take()
                .and_then(|seed| StrikeEntryTransfer::admit(seed, action, self.time))
        } else {
            None
        };
        // Release existing world support through the generic displayed-pose
        // transfer when neither the new cue nor its authored handoff owns it.
        // An interrupted action already uses that same transfer.
        if interrupted
            || (!retain_walk && self.contacts.rig.is_some() && self.strike_entry.is_none())
        {
            self.transition.begin(Some(action));
        }
        // Preserve the incoming stride for upper-body cues and jump entry.
        // The pose system releases support on takeoff or for unsupported rigs.
        if !retain_walk {
            self.contacts = WalkContacts::default();
        }
        self.action = Some((action, 0.0));
    }

    /// Pick once, independently of appearance, and ignore duplicate death cues.
    /// The fall waits `after` seconds, for the blow or missile that causes it.
    pub fn die(&mut self, face_corridor: bool, after: f32) -> bool {
        if self.dead.is_some() {
            return false;
        }
        use std::hash::{BuildHasher, RandomState};
        let roll = (RandomState::new().hash_one(0_u8) % 100) as u8;
        self.start_death(DeathMotion::choose(roll), face_corridor);
        let delay = after.max(0.0);
        if let Some(entry) = &mut self.death_entry {
            entry.impact_delay = delay;
        }
        // Negative phase advances at the collapse rate for every variant.
        self.dead = self
            .dead
            .map(|wait| wait - delay / DeathMotion::Collapse.duration());
        true
    }

    /// An explicit motion for scripted playback; no RNG or facing delay.
    pub fn preview_death(&mut self, motion: DeathMotion) {
        self.start_death(motion, false);
    }

    fn start_death(&mut self, motion: DeathMotion, face_corridor: bool) {
        self.death_entry = Some(DeathEntry {
            started_at: self.time,
            impact_delay: 0.0,
            speed: self.speed,
            ghost_bank: self.ghost_bank,
            action: self.action,
        });
        // A moving body has an actual displayed stride even without an
        // action cue. Reuse the same published-pose handoff while the
        // remaining motion/support settles; a corpse created at rest
        // does not need this transfer.
        let releasing_motion = self.speed > 0.01
            || self.contacts.blend > 0.01
            || self.contacts.settle.is_some();
        self.transition.begin_death(self.action.is_some() || releasing_motion);
        self.death_motion = motion;
        self.dead = Some(if face_corridor { -0.35 } else { 0.0 });
        self.action = None;
    }

    pub fn death_linger(&self) -> f32 {
        // Enough for the corridor pre-roll and the entire performance, with
        // the old two-second minimum for ordinary deaths.
        (self.death_motion.duration() + 0.6).max(2.0)
    }

    fn death_fall(&self) -> f32 {
        self.dead
            .map_or(self.fallen, |phase| self.death_motion.fall(phase))
    }

    pub fn hit(&mut self, delay: f32) {
        if self.hurt.is_some_and(|t| t >= 0.) {
            self.previous_hurt = self.hurt;
        }
        self.hurt = Some(-delay);
    }

    pub fn miss(&mut self, delay: f32) {
        if self.dodge.is_some_and(|t| t >= 0.) {
            self.previous_dodge = self.dodge;
        }
        self.dodge = Some(-delay);
    }

    #[cfg(test)]
    pub(crate) fn dodge_pending(&self) -> bool {
        self.dodge.is_some()
    }
}

mod anatomy;
mod animation;
pub use animation::DeathMotion;
mod apron;
mod projected_contact;
#[cfg(test)]
mod art_contract_tests;
mod cloak;
#[cfg(test)]
mod cloak_tests;
pub(crate) mod corpse;
mod deformation;
mod effects;
mod geometry;
mod ghost_motion;
pub(crate) mod grounding;
mod hair_budget;
mod hair_contact;
mod outfit;
#[cfg(test)]
mod reaction_tests;
mod robe;
#[cfg(test)]
mod rogue_tests;
mod skirt_motion;
#[cfg(test)]
mod soft_tests;
#[cfg(test)]
mod strike_entry_tests;
mod visual_contact;

pub use animation::{animate, soften, Boredom, WalkingCarriage, BORED_AFTER};
pub(crate) use animation::{refresh_pose, PoseRefresh};
pub(crate) use animation::{CloakPacing, MotionProfile};

/// A living rig retained for reuse after leaving the disclosed view.
#[derive(Component)]
pub(crate) struct Parked;
pub use corpse::{snuff, spawn_corpse, Snuffed};
pub(crate) use effects::is_authoritative_missile;
pub use effects::{
    effects, public_effect, stage, stage_authoritative, Bolt, Fade, MISSILE_CELLS_PER_SECOND,
};
pub(crate) use geometry::shield::shield_mesh;
pub use geometry::spawn;
pub(crate) use geometry::{
    equipment_footwear::FootwearAppearance, equipment_gloves::GloveAppearance, insignia,
};
pub(crate) mod detail;
pub(crate) mod loading;
pub(crate) use detail::{pack_shading, rigid::joined};
pub(crate) use hair_budget::HairSolving;
pub(crate) use outfit::Equipment;
pub use outfit::Wardrobe;

/// Convert only the shared cosmetic seed to this renderer's variation stream.
/// Unknown appearance uses one neutral recipe; interaction targets never seed it.
pub fn individual(seed: Option<tor_protocol::AppearanceSeed>) -> u64 {
    seed.map_or(0, |seed| hash(&seed.to_string()))
}

/// A seed that stays the same for a creature of this name.
pub fn seed(name: &str) -> u64 {
    hash(name)
}

#[cfg(test)]
mod dressing_tests {
    use super::*;

    #[test]
    fn disclosed_body_wins_over_the_cosmetic_seed_before_the_look_is_keyed() {
        let model = CreatureModel::Human;
        let seed = (0..64).find(|&seed| Look::of(model, seed).v.woman).unwrap();
        let legacy = Look::of(model, seed);
        let female = Look::observed(model, seed, Some(AppearanceGender::Female));
        let male = Look::observed(model, seed, Some(AppearanceGender::Male));
        let neither = Look::observed(model, seed, Some(AppearanceGender::Neither));
        assert!(legacy.v.woman && female.v.woman);
        assert_eq!(Look::observed(model, seed, None).key, legacy.key);
        assert!(!male.v.woman && !neither.v.woman && !neither.v.beard);
        assert_ne!(male.key, female.key);
        assert_ne!(male.scale, female.scale);
        assert_eq!(
            (male.v.build, male.v.skin, male.v.hair),
            (female.v.build, female.v.skin, female.v.hair)
        );
    }

    #[test]
    fn ghost_optical_recipes_share_the_assigned_body_and_beard() {
        let seed = (0..64)
            .find(|&seed| !Look::of(CreatureModel::Ghost, seed).v.woman)
            .unwrap();
        for (gender, woman, beard) in [
            (AppearanceGender::Female, true, false),
            (AppearanceGender::Male, false, true),
            (AppearanceGender::Neither, false, false),
        ] {
            let thin = Look::observed(CreatureModel::Ghost, seed, Some(gender));
            let solid = Look::observed(CreatureModel::SolidGhost, seed, Some(gender));
            assert_eq!((thin.v.woman, thin.v.beard), (woman, beard));
            assert_eq!(thin.v, solid.v);
            assert_eq!(thin.hunch, solid.hunch);
            assert_ne!(thin.key, solid.key);
        }
    }

    fn wearer() -> Look {
        Look::with_choice(
            CreatureModel::Zombie,
            2,
            Some(Variant {
                woman: true,
                build: 2,
                ..default()
            }),
        )
    }

    fn assert_same_body(actual: &Look, expected: &Look) {
        assert_eq!(actual.plan, expected.plan);
        assert_eq!(actual.scale, expected.scale);
        assert_eq!(actual.style, expected.style);
        assert_eq!(actual.skin, expected.skin);
        assert_eq!(actual.cloth, expected.cloth);
        assert_eq!(actual.trim, expected.trim);
        assert_eq!(actual.eyes, expected.eyes);
        assert_eq!(actual.aura, expected.aura);
        assert_eq!(actual.hunch, expected.hunch);
        assert_eq!(actual.stride, expected.stride);
        assert_eq!(actual.v, expected.v);
    }

    #[test]
    fn selecting_the_same_outfit_is_idempotent() {
        let base = wearer();
        for wardrobe in Wardrobe::ALL {
            let once = base.clone().dressed(wardrobe);
            let twice = once.clone().dressed(wardrobe);
            assert_eq!(twice.key, once.key, "{wardrobe:?} cache identity");
            assert_eq!(twice.body_key, once.body_key, "{wardrobe:?} body identity");
            assert_eq!(twice.outfit, once.outfit, "{wardrobe:?} garments");
            assert_same_body(&twice, &base);
        }
    }

    #[test]
    fn replacing_an_outfit_matches_selecting_it_directly() {
        let base = wearer();
        for first in Wardrobe::ALL {
            for next in Wardrobe::ALL {
                let replaced = base.clone().dressed(first).dressed(next);
                let direct = base.clone().dressed(next);
                assert_eq!(
                    outfit::Outfit::worn(&replaced),
                    outfit::Outfit::worn(&direct),
                    "{first:?} -> {next:?} must replace the whole outfit"
                );
                assert_eq!(replaced.key, direct.key, "{first:?} -> {next:?} cache");
                assert_eq!(
                    replaced.body_key, direct.body_key,
                    "{first:?} -> {next:?} body identity"
                );
            }
        }
    }

    #[test]
    fn selecting_native_restores_the_original_outfit_and_identity() {
        let base = wearer();
        for wardrobe in Wardrobe::ALL {
            let restored = base.clone().dressed(wardrobe).dressed(Wardrobe::Native);
            assert!(restored.outfit.is_none(), "reset {wardrobe:?} to native");
            assert_eq!(restored.key, base.key, "restore the native cache identity");
            assert_eq!(restored.body_key, base.body_key);
            assert_eq!(outfit::Outfit::worn(&restored), outfit::Outfit::worn(&base));
            assert_same_body(&restored, &base);
        }
    }

    #[test]
    fn repeated_redressing_preserves_the_original_body_identity_and_traits() {
        let base = wearer();
        let mut look = base.clone();
        for wardrobe in [Wardrobe::Ranger, Wardrobe::Courtier, Wardrobe::Knight] {
            look = look.dressed(wardrobe);
            assert_eq!(look.body_key.as_deref(), Some(base.key.as_str()));
            assert_same_body(&look, &base);
        }
    }

    #[test]
    fn wardrobe_selections_leave_non_dressable_looks_unchanged() {
        for model in [
            CreatureModel::Guardian,
            CreatureModel::Yeti,
            CreatureModel::Bat,
        ] {
            let base = Look::of(model, 2);
            assert!(!base.dresses(), "exercise the non-dressable boundary");
            let mut look = base.clone();
            for wardrobe in Wardrobe::ALL {
                look = look.dressed(wardrobe);
                assert_eq!(look.key, base.key, "{model:?} {wardrobe:?} identity");
                assert_eq!(look.body_key, base.body_key);
                assert_eq!(look.outfit, base.outfit);
                assert_same_body(&look, &base);
            }
        }
    }
}

#[cfg(test)]
mod skirt_contact_tests;
