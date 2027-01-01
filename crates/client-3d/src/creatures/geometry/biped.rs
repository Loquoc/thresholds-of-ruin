use super::super::outfit::Pigment;
use super::*;
mod angel;
mod brutes;
mod champions;
mod fairy;
mod giant;
#[cfg(test)]
mod miner;
#[cfg(test)]
mod rangers;
mod reaper;
mod salamander;
mod static_drape;

const PLATE_KNEE_COP_RADII: Vec3 = Vec3::new(0.07, 0.07, 0.06);
const PLATE_KNEE_WING_RADII: Vec3 = Vec3::new(0.015, 0.05, 0.04);

/// A ridged knee cop. The rolled edge and face share vertices on the
/// same outline, keeping the trim clear of the plate during a deep bend.
fn heraldic_knee(surface: &mut Builder, face: Vec3, trim: Vec3) {
    let outline = [
        (0., 0.093),
        (0.055, 0.062),
        (0.074, 0.),
        (0.052, -0.063),
        (0., -0.09),
        (-0.052, -0.063),
        (-0.074, 0.),
        (-0.055, 0.062),
    ];
    let center = Vec3::Z * 0.03;
    for (&(x, y), &(u, v)) in outline.iter().zip(outline.iter().cycle().skip(1)) {
        let point = |x: f32, y: f32, s: f32, z: f32| Vec3::new(x * s, y * s, z - 0.32 * x.abs());
        let a = point(x, y, 1., 0.074);
        let b = point(u, v, 1., 0.074);
        let c = point(x, y, 0.8, 0.08);
        let d = point(u, v, 0.8, 0.08);
        let e = point(x, y, 0.86, 0.012);
        let f = point(u, v, 0.86, 0.012);
        surface.tri_out([Vec3::Z * 0.101, c, d], center, face * 1.05);
        surface.quad_out([a, b, d, c], center, trim);
        surface.quad_out([a, e, f, b], center, face * 0.84);
        surface.tri_out([e, Vec3::NEG_Z * 0.023, f], center, face * 0.7);
    }
}

/// Armor around the shin's actual local frame, not static extra skirt
/// width. The ordinary cop and wing share their emission constants; a
/// heraldic cop derives an enclosing ellipsoid from its own emitted faces.
fn skirt_knee_contact(l: &Look, body: HumanoidBody) -> skirt_motion::KneeContact {
    let limb = armor_parts::limb_finish(l);
    let scale = storybook_part(Plan::Biped, J::ShinL);
    let (center, radii) = if let Some(trim) = limb.trim.filter(|_| body.woman) {
        let mut plate = Builder::default();
        heraldic_knee(&mut plate, STEEL, insignia::rgb(trim));
        let (lo, hi) = plate.bounds();
        let center = (lo + hi) * 0.5;
        let half = (hi - lo) * 0.5;
        let stretch = plate
            .surface_triangles()
            .flatten()
            .map(|point| ((point - center) / half).length())
            .fold(1.0_f32, f32::max);
        (center, half * stretch)
    } else {
        (Vec3::new(0., 0., 0.03), PLATE_KNEE_COP_RADII)
    };
    skirt_motion::KneeContact {
        cop: (center * scale, radii * scale),
        wing: (
            Vec3::new(0.05, 0., 0.02) * scale,
            PLATE_KNEE_WING_RADII * scale,
        ),
        margin: 0.002,
    }
}

/// Everything a biped's parts are cut from: the wearer, what it wears and
/// the colour of each layer, resolved once before any part is built.
pub(super) struct Figure {
    /// The wearer's look.
    pub(super) look: Look,
    pub(super) style: Style,
    pub(super) body: HumanoidBody,
    pub(super) fem: bool,
    pub(super) build: f32,
    pub(super) shoulders: f32,
    pub(super) waist: f32,
    pub(super) arm_len: f32,
    pub(super) outfit: Outfit,
    tassets: Option<Skirt>,
    tasset_item: Option<super::outfit::BodyItem>,
    /// The same actual fitted bands support skirts and render the cuisses.
    cuisses: Vec<Lame>,
    pub(super) heraldry: Heraldry,
    uniform: tor_protocol::livery::Livery,
    /// Dressed in its kind's own outfit.
    pub(super) fitted_robe: bool,
    pub(super) boots: Option<super::outfit::Boots>,
    pub(super) shoes: Option<Shoes>,
    pub(super) boot_shape: BootShape,
    native_shaft: Option<boot_parts::NativeShaft>,
    fitted_shin: Option<equipment_footwear::FittedShin>,
    pub(super) blocky: bool,
    pub(super) furry: bool,
    pub(super) cuirass: bool,
    /// The colour of each layer.
    pub(super) tunic: Vec3,
    pub(super) pants: Vec3,
    pub(super) bare_arms: bool,
    pub(super) barefoot: bool,
    pub(super) trousered: bool,
    pub(super) boot: Vec3,
    pub(super) sleeve: Vec3,
    forearm: forearm_plan::Plan,
    pub(super) styled: Option<super::outfit::Sleeve>,
    pub(super) hand_color: Vec3,
    pub(super) trim_neck: bool,
    /// Torso shells, innermost first.
    pub(super) shell_shape: Option<crate::sdf::Sculpt>,
    pub(super) native_plate: Option<crate::sdf::Sculpt>,
    pub(super) armor_item: Option<super::outfit::BodyItem>,
    pub(super) equipped_plate: Option<crate::sdf::Sculpt>,
    pub(super) shirt_shape: Option<crate::sdf::Sculpt>,
    pub(super) shirt_support: Option<crate::sdf::Sculpt>,
    /// One resolved native strap is shared by rendering and later layers.
    baldric: std::cell::OnceCell<super::fitting::FittedBaldric>,
    /// What a belt or waistband clears.
    pub(super) waist_support: crate::sdf::Sculpt,
}

impl Figure {
    fn has_tabard(&self) -> bool {
        if self.look.wardrobe == Wardrobe::Native
            && matches!(
                self.look.model,
                CreatureModel::HornedReaper | CreatureModel::DarkAngel
            )
            && self.uniform.emblem.is_none()
            && self.uniform.primary.is_none()
        {
            return false;
        }
        self.cuirass && self.outfit.regalia.is_none() && !self.furry
    }

    fn skirt_carries_tabard(&self) -> bool {
        !self.blocky
            && self.outfit.robe.is_none()
            && self
                .outfit
                .skirt
                .is_some_and(|skirt| !skirt.sheer && skirt.length <= self.body.thigh.length)
    }

    /// A plain continuous lower garment can hang from the fitted torso belt.
    /// An explicitly belt-sewn skirt includes its retained lining layers.
    /// Natural layered or raised seams retain their independent supports.
    fn fitted_belt_skirt(&self) -> bool {
        self.outfit.belt
            && self.outfit.robe.is_none()
            && self.look.equipment.outerwear().is_none()
            && self
                .outfit
                .details
                .hip
                .is_none_or(outfit::HipDecoration::permits_tucked_skirt)
            && !self.fitted_robe
            && self.tassets.is_none()
            && self.outfit.skirt.is_some_and(|skirt| {
                !skirt.sheer
                    && match skirt.waist {
                        SkirtWaist::Belt => matches!(
                            self.outfit.outer,
                            None | Some(Outer::Shell { peplum: None, .. })
                        ),
                        SkirtWaist::Natural => {
                            self.outfit.outer.is_none()
                                && skirt.layers.iter().all(Option::is_none)
                                && !skirt.cutaway
                                && skirt.center_panel.is_none()
                        }
                        SkirtWaist::Level(_) => false,
                    }
            })
    }

    /// Hiding upper trousers is a separate, short tunic coverage rule.
    fn belted_tunic(&self) -> bool {
        self.trousered
            && self.fitted_belt_skirt()
            && self.outfit.skirt.is_some_and(|skirt| {
                skirt.leg_relief.is_none()
                    && skirt.layers.iter().all(Option::is_none)
                    && (0.18..=self.body.thigh.length).contains(&skirt.length)
            })
    }

    /// Native body foundation, including the bodice's chest support when no
    /// equipment shirt replaces it. This is not always bare anatomy.
    fn body_support(&self) -> crate::sdf::Sculpt {
        let mut skin = torso_shape(self.body, None, self.trim_neck);
        champions::sculpt(&mut skin, self);
        if let (None, Some(bust), Some(share)) = (
            self.look.equipment.shirt,
            self.body.bust,
            self.outfit.bodice.support.share(),
        ) {
            bust_underbridge(&mut skin, &bust, share, 0.0, 0.0);
        }
        skin
    }

    /// Fitted outer pieces start at the equipment shirt when present. The
    /// body's own emitted surface must still use `body_support` separately.
    fn inner_torso_support(&self) -> crate::sdf::Sculpt {
        self.shirt_shape
            .clone()
            .unwrap_or_else(|| self.body_support())
    }

    /// Identical retained support for torso wraps and their sewn tail roots.
    fn outerwear_support(&self) -> crate::sdf::Sculpt {
        let mut support = self.inner_torso_support();
        for layer in [
            self.shell_shape.as_ref(),
            self.native_plate.as_ref(),
            self.equipped_plate.as_ref(),
        ]
        .into_iter()
        .flatten()
        {
            support.union(layer.clone(), 0.0);
        }
        support
    }

    /// An authored cuirass has heraldry on both sides under the ribbon.
    fn baldric_overlay(&self) -> f32 {
        if self.native_plate.is_some() {
            EMBLEM_FIELD_OFFSET
        } else {
            0.0
        }
    }

    /// Lazily retain the fitted layer. Cached bare-outerwear actors do not
    /// refit a baldric whose mesh is already cached. Future layers can share it.
    fn baldric(&self) -> Option<&super::fitting::FittedBaldric> {
        let recipe = self.outfit.baldric?;
        Some(self.baldric.get_or_init(|| {
            let body = self.body;
            let skin = self.inner_torso_support();
            let garment = self
                .native_plate
                .as_ref()
                .or(self.shell_shape.as_ref())
                .unwrap_or(&skin);
            let mut support = torso_layer_support(&skin, garment);
            if let Some(armor) = &self.equipped_plate {
                support.union(armor.clone(), 0.0);
            }
            super::fitting::FittedBaldric::resolve_layers(
                support,
                self.shirt_shape.is_none() && self.trim_neck,
                body,
                recipe,
                self.baldric_overlay(),
            )
        }))
    }

    // Shoulder coverage on a bodice does not imply an actual strap mesh.
    fn has_cloak_harness(&self) -> bool {
        self.outfit.baldric.is_some()
            || matches!(
                self.outfit.torso_ornament,
                Some(TorsoOrnament::RivetedVest { .. } | TorsoOrnament::Harness { .. })
            )
            || matches!(self.outfit.bodice.straps, Straps::Panels { .. })
    }

    pub(super) fn bare_shoulders(&self) -> bool {
        self.bare_arms && self.look.equipment.shirt.is_none()
    }

    #[cfg(test)]
    pub(super) fn resolve(body: HumanoidBody, look: &Look) -> Self {
        Self::resolve_with_surfaces(body, look, None)
    }

    fn resolve_with_surfaces(
        body: HumanoidBody,
        look: &Look,
        surfaces: Option<crate::sdf::SurfaceCache>,
    ) -> Self {
        let mut l = look.clone();
        let style = l.style;
        if style.trailing_ghost() {
            if let Some(dye) = l.livery {
                l.cloth = dye.primary.map_or(l.cloth, insignia::rgb);
                l.trim = dye.trim.or(dye.secondary).map_or(l.trim, insignia::rgb);
            }
        }
        let fem = body.woman;
        let b = body.build;
        let (shoulders, waist) = (body.shoulders, body.waist);
        let arm_len = body.arm_length;
        // What it wears, slot by slot: its kind's own outfit unless it was
        // dressed in another. A kind's own trimmings (lacing, straps, rags,
        // charms) come only with its own outfit; another outfit brings its own.
        let composition = Composition::resolve(&l);
        let mut outfit = composition.outfit;
        let guard = insignia::uniform(&l);
        let uniform = l.livery.unwrap_or_default();
        let limb = armor_parts::limb_finish(&l);
        if l.equipment.body.is_none() {
            if let Some(skirt) = &mut outfit.skirt {
                if let Some(dye) = guard.secondary {
                    skirt.color = insignia::rgb(dye);
                }
                if let Some(field) = guard.primary.filter(|_| fem) {
                    // Cut the native skirt into open tails. Stop at the knee
                    // so the tabard and both tails share the thigh solver.
                    skirt.length = body.thigh.length;
                    skirt.fullness = 1.32;
                    skirt.cutaway = true;
                    skirt.split = 0.154 * body.profile.hips;
                    // The cutaway already opens over the thighs.
                    skirt.swing_ease = skirt_motion::FrontEase::None;
                    skirt.hem = Hem::HighLow(0.16);
                    skirt.trim = uniform.trim.map(insignia::rgb).or(skirt.trim);
                    skirt.color = insignia::rgb(field) * 0.84;
                    skirt.panel = uniform.secondary.map(|dye| (insignia::rgb(dye), 0.036));
                }
            }
        }
        if let (Arms::Plate, Some(CuffWear::Metal(_)), Some(finish)) =
            (outfit.arms, outfit.cuffs, limb.metal)
        {
            outfit.cuffs = Some(CuffWear::Metal(insignia::metal(finish) * 0.85));
        }
        let forearm = forearm_plan::Plan::resolve(&l, &outfit);
        let heraldry = outfit.trimmings.heraldry.unwrap_or(Heraldry {
            field: uniform.primary.map_or(l.cloth, insignia::rgb),
            edge: uniform.trim.map_or(GILT, insignia::rgb),
            emblem: CREAM,
            mark: l.v.pattern,
        });
        let fitted_robe = outfit.robe.is_some();
        let boots = match outfit.feet {
            Feet::Boots(boots) => Some(boots),
            Feet::Bare(_) | Feet::Shoes(_) => None,
        };
        let shoes: Option<Shoes> = match outfit.feet {
            Feet::Shoes(shoes) => Some(shoes),
            _ => None,
        };
        // Footwear is fitted to the resolved wearer.
        let boot_shape = BootShape::fitted(
            b,
            if boots.is_some_and(|boots| boots.tall) {
                -0.075
            } else {
                -0.24
            },
        );
        let fitted_shin = l.equipment.footwear().map(|kind| {
            equipment_footwear::fit_shin(
                kind,
                boot_shape,
                body.shin,
                matches!(outfit.legs, Legs::Trousers(_)),
                b,
                // The shaft and cap share a shin frame. Leave room for piping.
                composition
                    .footwear_below_knee
                    .then_some(-PLATE_KNEE_COP_RADII.y.max(PLATE_KNEE_WING_RADII.y) - 0.006),
            )
        });
        let boot_shape = fitted_shin
            .as_ref()
            .map_or(boot_shape, |fit| fit.envelope());
        let blocky = style == Style::Guardian;
        let furry = style == Style::Yeti;
        let cuirass = outfit.outer == Some(Outer::Cuirass);
        // The colour of each layer.
        let tunic = outfit.tunic;
        let pants = outfit.pants(l.skin);
        let bare_arms = outfit.arms.bare();
        let barefoot = matches!(outfit.feet, Feet::Bare(_));
        let trousered = matches!(outfit.legs, Legs::Trousers(_));
        let boot = outfit.boot(l.skin);
        let native_shaft = if boots.is_some()
            && l.equipment.footwear().is_none()
            && outfit
                .trimmings
                .boot_tops
                .is_none_or(|f| f.kind == crate::creatures::outfit::FringeKind::Fur)
            && !blocky
            && !furry
        {
            let mut support = Builder::default();
            support.surfaces = surfaces;
            if trousered {
                trouser_leg(&mut support, body.shin, b, true, pants);
            } else {
                sculpted_limb(&mut support, body.shin, pants);
            }
            Some(boot_parts::NativeShaft::fitted(boot_shape, &support, b))
        } else {
            None
        };
        let boot_shape = native_shaft
            .as_ref()
            .map_or(boot_shape, |shaft| shaft.envelope(boot_shape));
        let boot_shape = match (&native_shaft, outfit.trimmings.boot_tops) {
            (Some(shaft), Some(fringe)) => shaft.fringe_envelope(boot_shape, fringe, b),
            _ => boot_shape,
        };
        let sleeve = match (outfit.arms, limb.metal) {
            (Arms::Plate, Some(finish)) => insignia::metal(finish),
            _ => outfit.sleeve(l.skin),
        };
        let styled = match outfit.arms {
            Arms::Styled(sleeve) => Some(sleeve),
            _ => None,
        };
        let hand_color = outfit.hands.resolve(l.skin);
        // Garment neck extensions use one policy regardless of whether a
        // recipe was native or copied. Bare anatomy is never trimmed, and
        // lower authored openings still determine the visible garment edge.
        let trim_neck = true;
        let shell_shape = outfit_shell(body, &outfit, trim_neck);
        let native_plate = cuirass.then(|| {
            let mut plate = torso_garment(body, TorsoMaterial::Plate, trim_neck);
            plate
                .carve(crate::sdf::Shape::Beyond(Vec3::Y, 0.525), 0.004)
                .carve(crate::sdf::Shape::Beyond(Vec3::NEG_Y, -0.012), 0.0);
            if let Some(cut) = NecklineCut::resolve(outfit.bodice.cut, body) {
                plate.carve(cut.opening(body, 0.525, 0.008), 0.006);
            }
            plate
        });
        // Keep armor geometry unchanged: its fitted inner shirt uses the
        // existing support. Exposed shirts receive independent cloth ease.
        let shirt_shape = l.equipment.shirt.map(|shirt| {
            let mut skin = torso_shape(body, None, trim_neck);
            if native_plate.is_some() || composition.body.is_some() {
                if let (Some(bust), Some(share)) = (body.bust, outfit.bodice.support.share()) {
                    bust_underbridge(&mut skin, &bust, share, 0.0, 0.0);
                }
                skin
            } else {
                equipment_shirts::torso_envelope(
                    shirt,
                    body,
                    &skin,
                    NecklineCut::resolve(outfit.bodice.cut, body),
                )
            }
        });
        let shirt_support = shirt_shape
            .as_ref()
            .map(|shape| equipment_shirts::retained_support(body, outfit.bodice, shape));
        // Every torso armour shares one fitted shell; its recipe dresses the surface.
        let armor_item = composition.body;
        let cuisses = if outfit.legs == Legs::Plate && !blocky && !furry {
            let bands = cuisse_lames(body);
            // Native heraldic cutaway keeps its existing mail-lined opening.
            if fem && guard.primary.is_some() && armor_item.is_none() {
                bands.into_iter().skip(2).collect()
            } else {
                bands
            }
        } else {
            Vec::new()
        };
        let equipped_plate = armor_item.map(|item| {
            armor_parts::shell_for(
                item,
                body,
                native_plate.as_ref().or(shell_shape.as_ref()),
                trim_neck,
                if cuirass { EMBLEM_FIELD_OFFSET } else { 0.0 },
            )
        });
        let mut waist_support =
            torso_shape(body, cuirass.then_some(TorsoMaterial::Plate), trim_neck);
        if let Some(shirt) = &shirt_support {
            waist_support.union(shirt.clone(), 0.0);
        }
        if let Some(shell) = &shell_shape {
            waist_support.union(shell.clone(), 0.0);
        }
        if let Some(plate) = &equipped_plate {
            waist_support.union(plate.clone(), 0.0);
        }
        Self {
            baldric: std::cell::OnceCell::new(),
            look: l,
            style,
            body,
            fem,
            build: b,
            shoulders,
            waist,
            arm_len,
            outfit,
            tassets: composition.tassets,
            tasset_item: composition.tasset_item,
            cuisses,
            heraldry,
            uniform,
            fitted_robe,
            boots,
            shoes,
            boot_shape,
            native_shaft,
            fitted_shin,
            blocky,
            furry,
            cuirass,
            tunic,
            pants,
            bare_arms,
            barefoot,
            trousered,
            boot,
            sleeve,
            forearm,
            styled,
            hand_color,
            trim_neck,
            shell_shape,
            native_plate,
            armor_item,
            equipped_plate,
            shirt_shape,
            shirt_support,
            waist_support,
        }
    }
}

/// Upright figures: people, the dead, constructs and the yeti.
///
/// The body is shaped rather than stacked: a chest that narrows to the
/// waist, shoulders, a skirt over the hips, tapered limbs with knees and
/// elbows, calves, hands with thumbs, cuffed boots. Clothing is layered in
/// separate colours so a figure reads at a glance even from above.
pub(super) fn biped(kit: &mut Kit, lift: Entity, look: &Look) {
    let body = kit
        .rig
        .humanoid
        .expect("biped anatomy resolved before generation");
    let figure = Figure::resolve_with_surfaces(body, look, kit.library.surfaces.clone());
    let &Figure { body, outfit, .. } = &figure;
    kit.fit_arm_details = outfit.details.shoulder_discs.is_some();
    kit.rig.scalp_exposed = outfit.head.exposes_scalp();
    if look.model == CreatureModel::BileDemon {
        brutes::bile(kit, lift, &figure);
        return;
    }
    if look.model == CreatureModel::Salamander {
        salamander::build(kit, lift, &figure);
        return;
    }
    let trailing = look.style.trailing_ghost();
    let hips = kit.joint(J::Hips, lift, body.hips, "hips", |p| {
        if !trailing {
            hip_parts(p, &figure);
        }
    });
    // A rigid belt container follows the fitted hip frame but is not
    // part of the soft seat mesh; its contents must remain rigid.
    if let Some(accessory) = outfit.details.rear_belt.filter(|_| outfit.belt && !trailing) {
        kit.attach_fitted_joint(J::Hips, "rear-belt", |p| {
            waist_parts::rear_belt(p, body, &figure.waist_support, accessory);
        });
    }
    let detail_support = if trailing {
        ghost::train(kit, hips, body, &figure.look);
        Vec::new()
    } else {
        skirts(kit, &figure, hips)
    };
    let torso = kit.joint(J::Torso, hips, body.torso, "torso", |p| {
        torso_parts(p, &figure);
    });
    if let Some(accessory) = outfit.details.back_accessory {
        kit.attach_fitted_joint(J::Torso, "back-accessory", |p| {
            garment_details::back_accessory(p, body, &figure.outerwear_support(), accessory);
        });
    }
    let head_recipe = kit.head_recipe;
    let head = kit.joint(J::Head, torso, body.head, "head", |p| {
        head_recipe.emit(p, look, body)
    });
    expression::attach(kit, head, look, body.woman, outfit.head);
    if let Some(recipe) = outfit.veil {
        veil::spawn(
            kit,
            head,
            torso,
            body,
            recipe,
            super::super::outfit::CrownClearance::for_look(look),
        );
    }
    dungeon_parts::extras(kit, look, hips, torso);
    arms(kit, &figure, torso);
    if trailing {
        if body.woman {
            ghost::veil(kit, head, &figure.look);
        }
        loose_hair(kit, &figure, head);
        return; // No thighs, knees, shoes or hidden lower-body geometry.
    }
    if look.model != CreatureModel::Drider {
        legs(kit, &figure, hips);
        if look.model == CreatureModel::Giant && look.wardrobe == Wardrobe::Native {
            giant::attach(kit, &figure, hips);
        }
    }
    if look.model == CreatureModel::Fairy && look.wardrobe == Wardrobe::Native {
        fairy::attach(kit, &figure, hips);
    }
    reaper::attach(kit, &figure);
    if look.model == CreatureModel::DarkAngel && look.wardrobe == Wardrobe::Native {
        angel::attach(kit, &figure, hips, torso);
    }
    loose_hair(kit, &figure, head);
    garment_details::spawn(
        kit,
        outfit.details,
        body,
        hips,
        &figure.waist_support,
        detail_support,
    );
    kit.finish_leg_profiles();
    cloak(kit, &figure, torso);
}

/// Sew the border and field into a single cloth surface. Intermediate
/// rows and columns sample the skirt's belt and left/right thigh blends.
fn tabard(p: &mut Parts, figure: &Figure) {
    let hips = figure.body.profile.hips;
    let Heraldry { edge, field, .. } = figure.heraldry;
    let pointed = figure.fem
        && figure.uniform.primary.is_some()
        && figure.outfit.skirt.is_some_and(|skirt| skirt.cutaway);
    for side in [-1.0, 1.0] {
        // The cutaway already owns the back. Keep only the front tongue.
        if pointed && side < 0.0 {
            continue;
        }
        let row = |y: f32| {
            let t = (0.05 - y) / 0.4;
            let w = if pointed {
                0.112 - 0.018 * t
            } else {
                0.11 + 0.015 * t
            } * hips;
            let inner = 0.88 * w;
            [-w, -inner, -0.04, 0.0, 0.04, inner, w].map(|x: f32| {
                // Lift both final rows together to keep a continuous trim
                // width at the V, with no extra overlay or degenerate tips.
                let lift = if pointed {
                    0.064 * (x.abs() / w) * ease((t - 0.45) / 0.5)
                } else {
                    0.0
                };
                Vec3::new(x, y + lift, side * (0.205 + 0.028 * t))
            })
        };
        let mut top = row(0.05);
        for y in [0.0, -0.04, -0.08, -0.12, -0.26, -0.33, -0.35] {
            let bottom = row(y);
            for i in 0..top.len() - 1 {
                let color = if i == 0 || i + 2 == top.len() || y < -0.33 {
                    edge
                } else {
                    field
                };
                p.matte.quad_out(
                    [top[i], bottom[i], bottom[i + 1], top[i + 1]],
                    Vec3::ZERO,
                    color,
                );
            }
            top = bottom;
        }
    }
}

/// The pelvis, seat and lower garments that ride the hips.
fn hip_parts(p: &mut Parts, figure: &Figure) {
    let &Figure {
        look: ref l,
        style,
        body,
        outfit,
        fitted_robe,
        blocky,
        furry,
        ref waist_support,
        ..
    } = figure;
    if blocky {
        if l.model == CreatureModel::MagicColossus {
            brutes::girdle(p, l);
            return;
        }
        stone(
            &mut p.matte,
            Vec3::ZERO,
            Vec3::new(0.2, 0.1, 0.14),
            l.skin,
            1,
        );
        return;
    }
    // The continuous robe and waist bridge cover the pelvis. Retain
    // its support for fitting, but do not emit a second moving seat
    // that can poke through the back of the cloth.
    if body.skeletal
        && matches!(
            outfit.legs,
            Legs::Bare(Pigment::Skin(_)) | Legs::Fitted(Pigment::Skin(_))
        )
    {
        dungeon_parts::pelvis(p, l);
    } else if !(furry || fitted_robe && body.woman) {
        let seat = outfit.seat(l.skin);
        let high_cut = matches!(outfit.legs, Legs::Bare(_));
        let r = body.pelvis_radii();
        // Over bare legs the garment is cut high: each leg opening
        // rises from the crotch to the hip bone, by its share of the
        // pelvis's half-width.
        let leg_line = |x: f32| -0.075 * body.build + (x - 0.22).max(0.0).powf(1.3) * 0.24;
        let shape = pelvis_shape(body);
        let min = -r * 1.15 - Vec3::Y * 0.02;
        let max = r * 1.15 + Vec3::Y * 0.1;
        if figure.belted_tunic() {
            // The slit starts 30% down even the shortest eligible panel.
            // Keep overlap there and anchor to the waist, so extending a
            // ragged hem never changes the underlying trouser geometry.
            let seam = -0.022;
            let rear = seam - 0.035;
            shape.mesh_region(
                &mut p.matte,
                min,
                max,
                0.0085,
                &|_, _| seat,
                &|at| at.y > if at.z < 0.0 { rear } else { seam },
                false,
            );
        } else {
            shape.mesh(&mut p.matte, min, max, 0.0085, &|at, _| {
                let x = at.x.abs() / r.x;
                if high_cut && x > 0.22 && at.y < leg_line(x) {
                    l.skin
                } else {
                    seat
                }
            });
        }
        // Her seat gives as she moves, as her chest does, unless plate
        // holds it.
        if body.woman && outfit.legs != Legs::Plate && style != Style::Zombie {
            let give = if high_cut { 0.7 } else { 0.55 };
            for (center, radii) in seat_masses(body) {
                p.soft.push(crate::props::SoftRegion {
                    center,
                    radii,
                    facing: -1.0,
                    give,
                });
            }
        }
        if high_cut {
            // A sewn binding finishes each leg opening, front and back.
            for front in [true, false] {
                for side in [-1.0f32, 1.0] {
                    let at = |x: f32| (Vec2::new(side * x * r.x, leg_line(x)), 0.01);
                    fitted_ribbon(
                        &mut p.matte,
                        &pelvis_shape(body),
                        &[0.2, 0.35, 0.5, 0.62, 0.74, 0.84, 0.92].map(at),
                        front,
                        0.003,
                        outfit.bodice.edge,
                    );
                }
            }
        }
    }
    if furry {
        fur_parts::Coat {
            center: Vec3::new(0.0, -0.05, 0.0),
            radii: Vec3::new(0.24, 0.16, 0.2),
            length: 0.11,
            flow: Vec3::NEG_Y,
            color: l.cloth,
            seed: 37,
        }
        .emit(p);
        return;
    }
    if figure.has_tabard() && !figure.skirt_carries_tabard() {
        tabard(p, figure);
    }
    let belt = super::robe::belt_on(body, BELT_CENTER_Y, waist_support);
    // Caster cloth and its band already share a dedicated hip-frame rig.
    if outfit.belt && fitted_robe {
        waist_parts::belt(p, body, waist_support, outfit.details.hip);
    }
    if fitted_robe {
        garment_details::emit_belt_static(p, outfit, body, waist_support);
    }
    if let Some(worn) = outfit
        .trimmings
        .waist
        .filter(|w| fitted_robe || w.attachment() == J::Hips)
    {
        accessory_parts::waist(p, worn, body, waist_support);
    }
    if let Some(robe) = outfit.robe {
        // The knot and its surface-bound tails share the garment/belt
        // frame. Fit depth to that belt while retaining the authored knot.
        let x = 0.06;
        let front = belt.y * (1.0 - (x / belt.x).powi(2)).max(0.0).sqrt();
        p.matte.blob(
            Vec3::new(x, 0.11, front + 0.01),
            Vec3::new(0.035, 0.03, 0.02),
            1,
            0.0,
            robe.trim * 0.8,
        );
    }
    if let Some(pouch) = outfit.pouch {
        waist_parts::pouch(&mut p.satin, body, waist_support, pouch.color);
    }
}

/// The cowl gathers at the neck; only its lower edge spreads to meet the bodice.
fn neck_drape_half_width(drape: NeckDrape, neckline: Option<NecklineCut>, build: f32) -> f32 {
    const COMPACT: f32 = 0.15;
    let Some(cut) = neckline.filter(|cut| drape.meet_neckline && !cut.keyhole) else {
        return COMPACT;
    };
    // Allow for the binding at the opening. The seam meets the drape partway
    // down, so widen its hem more than the shortfall at the collar. Limit the
    // spread to a shoulder cowl; the neck aperture and depth are unchanged.
    let reach = cut.wide / build + 0.006;
    (COMPACT + 2.0 * (reach - COMPACT).max(0.0)).min(0.195)
}

const NECK_DRAPE_ORIGIN: Vec3 = Vec3::new(0.0, 0.515, -0.012);

fn neck_drape_surface(
    drape: NeckDrape,
    neckline: Option<NecklineCut>,
    build: f32,
    pattern: u64,
) -> ClothSurface {
    let half_width = neck_drape_half_width(drape, neckline, build);
    ClothSurface::new(
        SkirtCut::straight(
            Vec2::new(0.087, 0.078) * build,
            Vec2::new(half_width, 0.118) * build,
        ),
        0.045,
        8,
        -0.025,
        pattern,
    )
}

/// Hue-preserving anatomical shading for adult female chests (intermammary
/// sulcus, inframammary fold, and lateral mammary contour) using distance-to-mass
/// occlusion and luma-adaptive power-curve shading so both fair and fantastic
/// skin tones retain clean saturation without muddying.
fn bust_skin_shade(skin: Vec3, bust: Option<Bust>, at: Vec3, normal: Vec3) -> Vec3 {
    let Some(bust) = bust else {
        return skin;
    };
    let smooth = |edge0: f32, edge1: f32, x: f32| -> f32 {
        let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let strength = (0.50 + 0.45 * bust.volume).clamp(0.45, 0.98);
    let wall_z = bust.wall.ribs.0.z;
    let y_window = smooth(bust.fold - 0.035, bust.fold + 0.015, at.y)
        * smooth(bust.top + 0.018, bust.top - 0.022, at.y);

    let (cl, rl) = bust.mass(-1.0, 0.0);
    let (cr, rr) = bust.mass(1.0, 0.0);
    let d_left = ((at - cl) / rl).length();
    let d_right = ((at - cr) / rr).length();
    let d_min = d_left.min(d_right);

    // 1. Intermammary sulcus: pinch where both masses approach, plus inward slopes.
    let pinch = smooth(1.75, 0.95, d_left) * smooth(1.75, 0.95, d_right);
    let inward_slope = smooth(1.50, 0.92, d_min)
        * smooth(bust.root * 1.15, 0.0, at.x.abs())
        * smooth(-0.10, 0.40, -at.x.signum() * normal.x);
    let sulcus = pinch.max(inward_slope * 0.90)
        * y_window
        * smooth(wall_z + 0.005, wall_z + 0.045, at.z)
        * smooth(-0.2, 0.35, normal.z);

    // 2. Inframammary fold & lateral mammary contour.
    let mut inframammary = 0.0f32;
    let mut lateral_contour = 0.0f32;
    let mut highlight = 0.0f32;
    for (center, radii, side) in [(cl, rl, -1.0f32), (cr, rr, 1.0f32)] {
        let dx = at.x - center.x;
        let dy = at.y - center.y;
        let under_y = -((dy + radii.y * 0.86) / (radii.y * 0.36)).powi(2);
        let under_x = -((dx / (radii.x * 1.05)).powi(2));
        inframammary = inframammary.max(
            (under_y + under_x).exp()
                * smooth(wall_z - 0.005, wall_z + 0.04, at.z)
                * smooth(0.30, -0.30, normal.y),
        );

        let outer_x = at.x * side - (center.x.abs() + radii.x * 0.42);
        if outer_x > -0.015 {
            let side_band = (-((outer_x - radii.x * 0.28) / (radii.x * 0.42)).powi(2)).exp();
            let side_y = (-((dy / (radii.y * 0.85)).powi(2))).exp();
            lateral_contour = lateral_contour.max(
                side_band
                    * side_y
                    * smooth(wall_z - 0.02, wall_z + 0.035, at.z)
                    * smooth(-0.55, 0.25, normal.z),
            );
        }

        let apex_dist = ((dx / radii.x).powi(2) + (dy / radii.y).powi(2)).min(2.0);
        let superior_slope =
            (-apex_dist).exp() * smooth(0.05, 0.50, normal.y) * smooth(0.25, 0.70, normal.z);
        highlight = highlight.max(superior_slope);
    }

    let crease =
        (sulcus * 1.32 + inframammary * 1.05 + lateral_contour * 0.85).clamp(0.0, 1.0) * strength;
    let luma = skin.dot(Vec3::new(0.2126, 0.7152, 0.0722));
    // Fair skin needs a steeper power curve to read under AmbientLight/tonemapping;
    // mid/darker fantastic skin needs a gentler curve so channels never crush.
    let fair = smooth(0.38, 0.72, luma);
    let gamma = 1.0 + (0.85 + 1.15 * fair) * crease;
    let floor_scale = 0.50 + 0.06 * (1.0 - fair);
    let shadowed = Vec3::new(
        skin.x.max(0.001).powf(gamma),
        skin.y.max(0.001).powf(gamma),
        skin.z.max(0.001).powf(gamma),
    )
    .max(skin * floor_scale);
    let lit_boost = Vec3::splat(0.13 * highlight * strength * (1.0 - crease));
    (shadowed + lit_boost).clamp(Vec3::ZERO, Vec3::ONE)
}

#[cfg(test)]
#[test]
fn fitted_cloth_defines_both_folds_and_tapers_at_the_waist() {
    for build in 0..3 {
        let look = Look::with_choice(
            CreatureModel::Human,
            18,
            Some(Variant {
                woman: true,
                build,
                bust: 2 * build,
                bust_lean: build,
                ..default()
            }),
        );
        let bust = HumanoidBody::resolve(&look).bust.unwrap();
        for side in [-1.0, 1.0] {
            let (center, radii) = bust.mass(side, 0.0);
            let fold = center - Vec3::Y * radii.y * 0.92;
            assert!(fitted_cloth_value(&bust, center, Vec3::Z) > 1.0);
            assert!(fitted_cloth_value(&bust, fold, Vec3::Z) < 0.85);
            let waist = center.with_y(0.14);
            assert!(
                fitted_cloth_value(&bust, waist, Vec3::Z)
                    < fitted_cloth_value(&bust, waist.with_x(0.0), Vec3::Z)
            );
        }
    }
}

/// Emit the resolved torso shell itself, separate from laces and other
/// decorations. The skirt seam and test oracle consume the same source shape.
fn emit_torso_shell(p: &mut Parts, figure: &Figure) {
    let &Figure {
        body,
        build: b,
        outfit,
        ref shell_shape,
        ..
    } = figure;
    let (
        Some(shell),
        Some(Outer::Shell {
            color,
            top,
            quilted,
            underbust,
            leather,
            opening,
            sleeveless,
            ..
        }),
    ) = (shell_shape.as_ref(), outfit.outer)
    else {
        return;
    };
    let top = shell_top(body, top, underbust);
    let facing = (body.woman && opening == ShellOpening::OpenCoat).then(|| coat_opening(body));
    let yoke = body.woman
        && matches!(
            outfit.torso_ornament,
            Some(TorsoOrnament::RivetedVest { .. })
        );
    // Padded cloth is matte; leather and fine cloth keep their sheen.
    let builder = if quilted { &mut p.matte } else { &mut p.satin };
    // A plain vest can use a coarser grid. Center one column of surface
    // cells on the painted seam regardless of the wearer's build.
    let mut min = Vec3::new(-0.36, -0.03, -0.2) * b.max(1.0);
    let step = if leather && sleeveless && !quilted && !underbust && opening == ShellOpening::Closed
    {
        let spacing = 0.009;
        min.x = ((min.x / spacing).floor() - 0.5) * spacing;
        spacing
    } else {
        0.0075
    };
    shell.mesh(
        builder,
        min,
        Vec3::new(0.36, top + 0.03, 0.22) * b.max(1.0),
        step,
        &move |at, n| {
            // Seams darken the front opening and the edges.
            let seam = if at.x.abs() < 0.006 && n.z > 0.5 {
                0.7
            } else {
                1.0
            };
            // A gambeson is stitched in diamonds, each cell padded.
            let quilting = if quilted {
                let (u, v) = ((at.x + at.y) / 0.045, (at.x - at.y) / 0.045);
                let (du, dv) = (u - u.round(), v - v.round());
                if du.abs() < 0.07 || dv.abs() < 0.07 {
                    0.72
                } else {
                    1.0 - 0.12 * (du.abs() + dv.abs())
                }
            } else {
                1.0
            };
            let panel = if yoke {
                vest_yoke(color, at, b)
            } else if let Some(cutter) = facing {
                let inset = cutter.distance(at);
                color.lerp(GILT, ease((0.016 * b - inset) / 0.008))
            } else {
                color
            };
            panel
                * body
                    .bust
                    .as_ref()
                    .map_or(1.0, |bust| fitted_cloth_value(bust, at, n))
                * seam
                * quilting
                * (1.0 + 0.03 * (at.y * 57.0 + at.x * 31.0).sin())
        },
    );
}

#[cfg(test)]
pub(in crate::creatures) fn emitted_shell_triangles(look: &Look) -> Vec<[Vec3; 3]> {
    let figure = Figure::resolve(HumanoidBody::resolve(look), look);
    let mut parts = Parts::creature(None);
    emit_torso_shell(&mut parts, &figure);
    parts
        .matte
        .surface_triangles()
        .chain(parts.satin.surface_triangles())
        .collect()
}

/// The chest, bust, waist and every garment layer on the torso.
fn torso_parts(p: &mut Parts, figure: &Figure) {
    let &Figure {
        look: ref l,
        style,
        body,
        build: b,
        shoulders,
        waist,
        outfit,
        heraldry,
        fitted_robe,
        cuirass,
        tunic,
        ref shell_shape,
        ref native_plate,
        armor_item,
        ref equipped_plate,
        ref waist_support,
        ..
    } = figure;
    match style {
        Style::Guardian if l.model == CreatureModel::MagicColossus => {
            brutes::mantle(p, l);
            return;
        }
        Style::Guardian => {
            stone(
                &mut p.matte,
                Vec3::Y * 0.3,
                Vec3::new(0.27, 0.27, 0.17),
                l.skin,
                2,
            );
            stone(
                &mut p.matte,
                Vec3::new(0.0, 0.5, 0.0),
                Vec3::new(0.32, 0.1, 0.19),
                l.skin * 1.08,
                3,
            );
            stone(
                &mut p.matte,
                Vec3::new(0.0, 0.1, 0.0),
                Vec3::new(0.2, 0.08, 0.13),
                l.skin * 0.9,
                4,
            );
            p.accent = Some(Accent::Teal);
            p.glow.torus(
                Vec3::new(0.0, 0.3, 0.172),
                Vec3::Z,
                0.07,
                0.012,
                14,
                3,
                Vec3::ONE,
            );
            p.glow.cuboid(
                Vec3::new(0.0, 0.3, 0.172),
                Vec3::new(0.012, 0.06, 0.004),
                Quat::IDENTITY,
                Vec3::ONE,
            );
            return;
        }
        Style::Yeti => {
            fur_parts::Coat {
                center: Vec3::Y * 0.28,
                radii: Vec3::new(0.3, 0.34, 0.24),
                length: 0.20,
                flow: Vec3::NEG_Y,
                color: l.cloth,
                seed: 31,
            }
            .emit_shoulder_sweep(p);
            return;
        }
        _ => {}
    }
    // The torso is sculpted as one form: waist, ribcage, a chest that
    // broadens into the shoulders, and deltoids that round over the top
    // of the arms, all blended so no seam shows. Outer garments use the
    // same supports with material-specific room and chest construction.
    use crate::sdf::Sculpt;
    let (sh, w) = (shoulders * b, waist * b);
    let neckline = NecklineCut::resolve(outfit.bodice.cut, body);
    let band_cut = outfit.bodice.bikini_band.filter(|_| outfit.bodice.cover == Cover::Bikini);
    let coverage = |at| {
        if let Some(cut) = band_cut {
            bikini_band_coverage(body, cut, at)
        } else {
            bikini_cover(body, at)
        }
    };
    let body_shape = figure.body_support();
    let bare_shoulders = figure.bare_shoulders();
    let wrap = neckline.filter(|cut| cut.wrap && style == Style::Phantom && body.woman);
    let repair = match outfit.torso_ornament {
        Some(TorsoOrnament::StitchedFront { thread }) if body.woman => Some(thread),
        _ => None,
    };
    let skin_patch = |at: Vec3, normal: Vec3| {
        if style == Style::Zombie && normal.z > 0.35 {
            let tear = ((at.x - 0.055 * b) / (0.068 * b)).powi(2) + ((at.y - 0.25) / 0.105).powi(2);
            let wound = ((at.x + 0.1 * b) / (0.043 * b)).powi(2) + ((at.y - 0.38) / 0.055).powi(2);
            if tear < 1.0 + 0.12 * (at.y * 93.0).sin() {
                return Some(l.skin * 0.85);
            }
            if wound < 1.0 {
                return Some(Vec3::new(0.35, 0.12, 0.1));
            }
        }
        None
    };
    let cloth_value = |at: Vec3, normal: Vec3| {
        body.bust
            .as_ref()
            .map_or(1.0, |bust| fitted_cloth_value(bust, at, normal))
    };
    let skin_shade =
        |at: Vec3, normal: Vec3| -> Vec3 { bust_skin_shade(l.skin, body.bust, at, normal) };
    let skeletal = body.skeletal;
    if skeletal && (outfit.bodice.cover == Cover::Bare || l.equipment.shirt.is_some()) {
        dungeon_parts::ribs(p, l);
    } else if l.equipment.shirt.is_some() && (native_plate.is_some() || equipped_plate.is_some()) {
        // The historical armored shirt can coincide with skin. Retain only
        // exposed skin there, avoiding coplanar skin/cloth triangles.
        body_shape.mesh_region(
            &mut p.matte,
            Vec3::new(-0.38, -0.06, -0.21) * b.max(1.0),
            Vec3::new(0.38, 0.64, 0.24) * b.max(1.0),
            0.0085,
            &skin_shade,
            &|at| equipment_shirts::covers(body, outfit.bodice, neckline, at),
            false,
        );
    } else if l.equipment.shirt.is_some() {
        // The separate shirt owns the cut and pattern. Skin needs no
        // pigment seam, and remains complete beneath open necklines.
        body_shape.mesh(
            &mut p.matte,
            Vec3::new(-0.38, -0.06, -0.21) * b.max(1.0),
            Vec3::new(0.38, 0.64, 0.24) * b.max(1.0),
            0.0085,
            &skin_shade,
        );
    } else {
        let paint = |at: Vec3, normal: Vec3| {
            if outfit.bodice.cover == Cover::Bikini {
                // Each cup's rim is bound in a darker edge.
                return match coverage(at) {
                    Some(rim) if rim > 0.86 => outfit.bodice.edge,
                    Some(_) => tunic * Sculpt::weave(at) * cloth_value(at, normal),
                    None => skin_shade(at, normal),
                };
            }
            let bare = !bodice_covers(body, outfit.bodice, bare_shoulders, at);
            // Women's bodices plunge down the sternum, showing the upper
            // chest and the valley between.
            if neckline.is_some_and(|cut| cut.open(at)) {
                return skin_shade(at, normal);
            }
            if let Some(pigment) = skin_patch(at, normal) {
                return pigment;
            }

            if bare {
                skin_shade(at, normal)
            } else {
                let ground = if let Some(thread) = repair {
                    mended_linen(tunic, thread, at, b)
                } else if let Some(cut) = wrap {
                    tunic.lerp(outfit.bodice.edge, cut.wrap_facing(at, sh))
                } else {
                    match outfit.bodice.pattern {
                        _ if style.trailing_ghost() => {
                            ghost::linen(tunic, body, outfit.bodice.edge, at, style == Style::Ghost)
                        }
                        Pattern::Brocade { .. } => tunic,
                        pattern => pattern.paint(tunic, at),
                    }
                };
                ground * Sculpt::weave(at) * cloth_value(at, normal)
            }
        };
        let covered = |at: Vec3| {
            if outfit.bodice.cover == Cover::Bikini {
                coverage(at).is_some()
            } else {
                bodice_covers(body, outfit.bodice, bare_shoulders, at)
                    && !neckline.is_some_and(|cut| cut.open(at))
            }
        };
        let min = Vec3::new(-0.38, -0.06, -0.21) * b.max(1.0);
        let max = Vec3::new(0.38, 0.64, 0.24) * b.max(1.0);
        if skeletal {
            dungeon_parts::ribs(p, l);
            body_shape.mesh_region(&mut p.matte, min, max, 0.0085, &paint, &covered, true);
        } else {
            body_shape.mesh_partitioned(&mut p.matte, min, max, 0.0085, &paint, Some(&covered));
        }
    }
    // Keep the anatomical mesh untouched beneath a separate shirt surface.
    // This also closes the thin edge between a crop/scoop and exposed skin.
    let body_shape = if let Some(cloth) = &figure.shirt_shape {
        let covered = |at| equipment_shirts::covers(body, outfit.bodice, neckline, at);
        cloth.mesh_region(
            &mut p.matte,
            Vec3::new(-0.38, -0.06, -0.21) * b.max(1.0),
            Vec3::new(0.38, 0.64, 0.28) * b.max(1.0),
            0.0085,
            &|at, n| {
                outfit.bodice.pattern.paint(tunic, at) * Sculpt::weave(at) * cloth_value(at, n)
            },
            &covered,
            true,
        );
        cloth.clone()
    } else {
        body_shape
    };
    if let Some(shirt) = l.equipment.shirt {
        equipment_shirts::emit_dyed(
            p,
            shirt,
            body,
            &body_shape,
            equipped_plate.as_ref().or(native_plate.as_ref()),
            l.equipment.finishes.shirt,
        );
    }
    if let Pattern::Brocade { thread, motif } = outfit.bodice.pattern {
        if outfit.bodice.cover != Cover::Bikini {
            embroidery_parts::bodice(
                &mut p.matte,
                &body_shape,
                body.build,
                motif,
                thread,
                &|at, normal| {
                    bodice_covers(body, outfit.bodice, bare_shoulders, at)
                        && !neckline.is_some_and(|cut| cut.open(at))
                        && skin_patch(at, normal).is_none()
                },
            );
        }
    }
    // The free edges of cropped, strapless and one-shoulder bodices
    // are bound like any other.
    let bound = outfit.bodice.edge;
    if let Cover::Crop(hem) = outfit.bodice.cover {
        let fold = body.bust.map_or(0.27, |bust| bust.fold);
        for front in [true, false] {
            let path: Vec<(Vec2, f32)> = (0..=12)
                .map(|k| {
                    let x = (k as f32 / 12.0 - 0.5) * 0.36 * sh;
                    let z = if front { 0.1 } else { -0.1 };
                    let reach = hem.reach(x.atan2(z));
                    (
                        Vec2::new(x, fold - 0.03 - 0.04 * (1.0 - reach) + 0.004),
                        0.009,
                    )
                })
                .collect();
            fitted_ribbon(
                &mut p.matte,
                &body_shape,
                &path,
                front,
                BODICE_BINDING_CLEARANCE,
                bound,
            );
        }
    }
    match outfit.bodice.straps {
        Straps::Strapless | Straps::Sweetheart if style != Style::Ghost => {
            let dip = if outfit.bodice.straps == Straps::Sweetheart {
                0.55
            } else {
                0.1
            };
            neckline_parts::bind(p, body, &body_shape, dip, bound);
        }
        Straps::OneShoulder => {
            for front in [true, false] {
                let path: Vec<(Vec2, f32)> = (0..=12)
                    .map(|k| {
                        let x = -0.1 * sh + k as f32 / 12.0 * 0.27 * sh;
                        (Vec2::new(x, one_shoulder_top(body, x) - 0.004), 0.009)
                    })
                    .collect();
                fitted_ribbon(
                    &mut p.matte,
                    &body_shape,
                    &path,
                    front,
                    BODICE_BINDING_CLEARANCE,
                    bound,
                );
            }
        }
        Straps::Panels { width } => panel_parts::bind(p, &body_shape, body, width, bound),
        Straps::Halter | Straps::Shoulders | Straps::Strapless | Straps::Sweetheart => {}
    }
    if let (Cover::Bikini, Some(bust)) = (outfit.bodice.cover, body.bust) {
        // Halter strings rise from the top of each cup to the neck.
        for side in [-1.0f32, 1.0] {
            let (center, radii) = bust.mass(side, 0.0);
            // Bodice support is a garment property. A removable carried
            // accessory supplies its own shoulder straps.
            if band_cut.is_none()
                || outfit.bodice.straps == Straps::Halter
                || (l.model == CreatureModel::Giant && l.equipment.back.is_some())
            {
                let cup = Vec2::new(
                    center.x - side * 0.15 * radii.x,
                    center.y + radii.y * if band_cut.is_some() { 0.41 } else { 1.15 },
                );
                let neck = Vec2::new(side * 0.055 * b, 0.53);
                fitted_ribbon(
                    &mut p.matte,
                    &body_shape,
                    &[0.0, 0.33, 0.66, 1.0].map(|t| (cup.lerp(neck, t), 0.007)),
                    true,
                    0.003,
                    tunic * 0.8,
                );
            }
            if let Some(cut) = band_cut {
                // A single sweeping edge joins the shoulder straps to the sternum.
                let rim: Vec<_> = (0..=24)
                    .map(|i| {
                        let x = side * i as f32 / 24. * (center.x.abs() + radii.x * 0.91);
                        let (_, top) = bikini_band_edges(&bust, cut, x, 1.);
                        (Vec2::new(x, top - 0.004), 0.006)
                    })
                    .collect();
                fitted_ribbon(
                    &mut p.matte,
                    &body_shape,
                    &rim,
                    true,
                    0.006,
                    outfit.bodice.edge,
                );
                continue;
            }
            // A bound rim traced round the cup's own outline.
            let rim: Vec<(Vec2, f32)> = (0..=16)
                .map(|k| {
                    let a = k as f32 / 16.0 * TAU;
                    let at = Vec2::new(
                        center.x + a.cos() * radii.x * 1.12 * 0.95,
                        center.y + 0.12 * radii.y + a.sin() * radii.y * 1.28 * 0.95,
                    );
                    (at, 0.008)
                })
                .collect();
            fitted_ribbon(
                &mut p.matte,
                &body_shape,
                &rim,
                true,
                0.003,
                outfit.bodice.edge,
            );
        }
    }
    if let Some(cut) = neckline.filter(|cut| cut.keyhole) {
        let rim: Vec<(Vec2, f32)> = cut
            .keyhole_rim()
            .into_iter()
            .map(|at| (at, 0.009))
            .collect();
        fitted_ribbon(
            &mut p.matte,
            &body_shape,
            &rim,
            true,
            0.004,
            outfit.bodice.edge,
        );
    }
    if let Some(cut) = neckline.filter(|cut| {
        cut.rounded
            && l.equipment.shirt == Some(super::super::outfit::shirts::ShirtAppearance::TShirt)
    }) {
        fitted_ribbon(
            &mut p.matte,
            &body_shape,
            &equipment_shirts::scoop_binding(cut),
            true,
            0.003,
            outfit.bodice.edge,
        );
    }
    if let Some(cut) = neckline.filter(|cut| {
        style != Style::Ghost
            && !cut.keyhole
            && !(cut.rounded
                && l.equipment.shirt == Some(super::super::outfit::shirts::ShirtAppearance::TShirt))
    }) {
        // A sewn edge finishes the neckline on both sides, following
        // the chest's upper slope to the collarbones.
        let edge = outfit.bodice.edge;
        let binding = if body.woman { 0.016 } else { 0.011 };
        for side in [-1.0f32, 1.0] {
            let at = |t: f32| {
                let y = cut.bottom - 0.004 + (cut.collar - cut.bottom + 0.004) * t;
                (Vec2::new(side * cut.edge(y.max(cut.bottom)), y), binding)
            };
            let mut path: Vec<(Vec2, f32)> =
                [1.0, 0.8, 0.6, 0.4, 0.2, 0.0].into_iter().map(at).collect();
            if cut.wrap && side > 0.0 {
                // Her left panel crosses over beneath the point and
                // runs down to the tie at the right of her waist.
                for t in [0.25f32, 0.5, 0.75, 1.0] {
                    path.push((cut.crossover(sh, t), binding));
                }
            }
            fitted_ribbon(
                &mut p.matte,
                &body_shape,
                &path,
                true,
                BODICE_BINDING_CLEARANCE,
                edge,
            );
        }
    }
    if let (Some(cut), Some(cord)) = (neckline, outfit.bodice.lacing) {
        // Laces cross the lower plunge between eyelets on its edges,
        // drawn straight across the valley rather than into it.
        let rows = 4;
        let top = cut.bottom + (cut.collar - cut.bottom) * 0.55;
        let eyelet = |side: f32, k: usize| {
            let y = cut.bottom + 0.016 + (top - cut.bottom - 0.016) * k as f32 / rows as f32;
            let at = torso_surface(&body_shape, side * (cut.edge(y) + 0.007), y, true);
            at + Vec3::Z * 0.004
        };
        for k in 0..=rows {
            for side in [-1.0f32, 1.0] {
                p.metal
                    .blob(eyelet(side, k), Vec3::splat(0.0045), 0, 0.0, GILT * 0.8);
            }
        }
        for k in 0..rows {
            for side in [-1.0f32, 1.0] {
                tube(
                    &mut p.matte,
                    &[eyelet(side, k), eyelet(-side, k + 1)],
                    &[(0.0032, 0.0032), (0.0032, 0.0032)],
                    cord,
                );
            }
        }
    }
    // Her chest gives as she moves, less under structured leather and
    // not at all under plate; a fuller chest gives more.
    let support = if let Some(item) = armor_item {
        if item.flexible() {
            Support::Structured.give()
        } else {
            0.0
        }
    } else {
        match outfit.outer {
            Some(Outer::Cuirass) => 0.0,
            Some(Outer::Shell { leather: true, .. }) => Support::Structured.give(),
            _ => 1.0,
        }
        .min(outfit.bodice.support.give())
    };
    if let Some(bust) = body.bust.filter(|_| support > 0.0 && !skeletal) {
        let give = support * (0.5 + 0.6 * bust.volume);
        for side in [-1.0f32, 1.0] {
            let (center, radii) = bust.mass(side, 0.0);
            p.soft.push(crate::props::SoftRegion {
                center,
                radii,
                facing: 1.0,
                give,
            });
        }
    }
    if let Some(edge) = outfit
        .armhole_edge
        .filter(|_| bare_shoulders && outfit.bodice.straps == Straps::Shoulders)
    {
        // A sleeveless bodice ends in sewn edges where the shoulders
        // and arms are bare, front and back.
        for front in [true, false] {
            for side in [-1.0f32, 1.0] {
                let at = |y: f32| {
                    let x = armhole_edge(body, y, if front { 1.0 } else { 0.0 });
                    (Vec2::new(side * x, y), 0.011)
                };
                fitted_ribbon(
                    &mut p.matte,
                    &body_shape,
                    &[at(0.425), at(0.445), at(0.47), at(0.5)],
                    front,
                    0.004,
                    edge,
                );
            }
        }
    }
    if let Some(ornament) = outfit.torso_ornament {
        ornament_parts::emit_inner(p, ornament, body, &body_shape);
    }
    // This is the same resolved surface used by the lower seam.
    let shell = shell_shape.as_ref();
    emit_torso_shell(p, figure);
    if let (Some(shell), Some(Outer::Shell { top, underbust, .. })) = (shell, outfit.outer) {
        let top = shell_top(body, top, underbust);
        if underbust
            && !matches!(
                outfit.torso_ornament,
                Some(TorsoOrnament::LacedFront { .. })
            )
        {
            // A corset laces up its front between gilt eyelets.
            let rows = 5;
            let eyelet = |side: f32, k: usize| {
                let y = 0.07 + (top - 0.095) * k as f32 / rows as f32;
                torso_surface(shell, side * 0.022 * b, y, true) + Vec3::Z * 0.003
            };
            for k in 0..=rows {
                for side in [-1.0f32, 1.0] {
                    p.metal
                        .blob(eyelet(side, k), Vec3::splat(0.0045), 0, 0.0, GILT * 0.8);
                }
            }
            for k in 0..rows {
                for side in [-1.0f32, 1.0] {
                    tube(
                        &mut p.matte,
                        &[eyelet(side, k), eyelet(-side, k + 1)],
                        &[(0.0032, 0.0032), (0.0032, 0.0032)],
                        CREAM * 0.8,
                    );
                }
            }
        }
    }
    // Where something sits on the front (or back) of the outer garment.
    // Resolve every structural layer once. Rendering and attachments
    // use the same plate shape instead of tracing the naked body under it.
    let plate = &native_plate;
    let garment = plate.as_ref().or(shell).unwrap_or(&body_shape);
    let mut attachment_support = torso_layer_support(&body_shape, garment);
    if let Some(armor) = &equipped_plate {
        attachment_support.union(armor.clone(), 0.0);
    }
    let garment = &attachment_support;
    if cuirass && outfit.regalia.is_none() {
        // The separate gorget belongs to the articulated plate armour.
        p.matte.torus(
            Vec3::Y * 0.555,
            Vec3::Y,
            0.07,
            0.022,
            12,
            4,
            outfit.collar_edge,
        );
    } else if l.equipment.shirt.is_none()
        && !bare_shoulders
        && !matches!(outfit.bodice.cover, Cover::Bare | Cover::Bikini)
        && matches!(outfit.bodice.straps, Straps::Shoulders | Straps::Halter)
    {
        fitted_band(
            &mut p.matte,
            &body_shape,
            0.535,
            0.552,
            0.0015,
            outfit.collar_edge,
        );
    }
    // A soft cowl or scarf gathered round the neck and draped over the shoulders.
    let mut scarf_tail = None;
    if let Some(drape) = outfit.neck_drape {
        let NeckDrape { color, tail, .. } = drape;
        let open = (body.woman && neckline.is_some()) || l.equipment.wrap_robe(body.woman);
        p.set_transform(Affine3A::from_translation(NECK_DRAPE_ORIGIN));
        let collar = neck_drape_surface(drape, neckline, b, u64::from(l.v.pattern))
            .fit_sloping_contact(
                garment,
                NECK_DRAPE_ORIGIN,
                if open { OPEN_COWL_INSET } else { 0 },
            );
        if open {
            open_cowl(&mut p.matte, collar, color);
        } else {
            draped_cloth(&mut p.matte, collar, color, None);
        }
        p.set_transform(Affine3A::IDENTITY);
        if tail {
            let fitted = FittedStrap::fit(
                garment,
                &NecklineCut::scarf_path(
                    body,
                    neckline,
                    [
                        (Vec2::new(0.07 * b, 0.455), 0.027 * b),
                        (Vec2::new(0.075 * b, 0.36), 0.028 * b),
                        (Vec2::new(0.09 * b, 0.26), 0.022 * b),
                    ],
                ),
                true,
                0.014,
                StrapEdgePolicy::EndUnsupportedRows,
            );
            fitted.emit(&mut p.matte, color, true);
            scarf_tail = Some(fitted);
        }
    }

    if let Some(cuirass) = &plate {
        // One fitted cuirass follows the rib cage and waist. Cloth
        // is an open panel laid on its surface, never a second torso
        // intersecting the metal or several circular gold bands.
        let plate_color = figure.uniform.metal.map_or(STEEL, insignia::metal);
        let trim = figure.uniform.trim.map_or(GILT, insignia::rgb);
        let surface = insignia::plate(p, figure.uniform.metal);
        cuirass.mesh(
            surface,
            Vec3::new(-0.34, -0.025, -0.23) * b.max(1.0),
            Vec3::new(0.34, 0.55, 0.255) * b.max(1.0),
            0.008,
            &|at, normal| {
                // A fitted field rises into the center of the breastplate.
                // Paint the existing shell instead of layering another bodice.
                if let (Some(bust), Some(dye)) = (body.bust, figure.uniform.primary) {
                    let x = at.x.abs() / b;
                    let ridge = (0.072 - x).max(0.) * 1.45;
                    let seam = bust.fold + 0.009 + ridge + (x - 0.115).max(0.) * 0.54;
                    // Blend the binding over one mesh cell in the direction
                    // normal to the seam, including its steeper center V.
                    let distance = (at.y - seam) * if x < 0.072 { 0.57 } else { 1. };
                    if at.z > 0. && distance < 0.006 {
                        let field = insignia::rgb(dye) * 0.86;
                        let metal = plate_color * (0.92 + 0.08 * normal.z.abs());
                        return field
                            .lerp(trim, ((distance + 0.019) / 0.012).clamp(0., 1.))
                            .lerp(metal, ((distance + 0.006) / 0.012).clamp(0., 1.));
                    }
                }
                plate_color * (0.92 + 0.08 * normal.z.abs())
            },
        );
        fitted_band(surface, cuirass, 0.018, 0.034, 0.004, trim);
        if let Some(cut) = neckline {
            // Bind the actual opening, not the idealized flat V. Retain the
            // uncut support only for this edge so a ribbon cannot jump through
            // the opening to the rear of the armor.
            let mut support = torso_garment(body, TorsoMaterial::Plate, figure.trim_neck);
            support
                .carve(crate::sdf::Shape::Beyond(Vec3::Y, 0.525), 0.004)
                .carve(crate::sdf::Shape::Beyond(Vec3::NEG_Y, -0.012), 0.0);
            let [left, right] = cut.surface_rim(body, &support, 0.525, 0.008);
            // One continuous strip closes the bottom join; two separately
            // capped arms leave a slit where their tangent directions differ.
            let binding = if outfit.bodice.cut == Neckline::CUIRASS {
                0.013
            } else {
                0.019
            };
            let path: Vec<_> = left
                .into_iter()
                .rev()
                .map(|at| (at - Vec2::X * 0.006, binding))
                .chain(right.into_iter().map(|at| (at + Vec2::X * 0.006, binding)))
                .collect();
            if path.len() >= 2 {
                fitted_ribbon(surface, &support, &path, true, 0.003, trim);
            }
        }
        for front in [true, false].into_iter().filter(|_| figure.has_tabard()) {
            // Below a low-cut front the tabard rises only to a point
            // beneath the plunge.
            let top = match neckline.filter(|_| front) {
                Some(cut) if outfit.bodice.cut == Neckline::CUIRASS => cut.bottom - 0.015,
                Some(cut) => cut.bottom - 0.03,
                None => 0.512,
            };
            let rise = |y: f32| 0.035 + (y - 0.035) * (top - 0.035) / (0.512 - 0.035);
            let edge = [
                (0.035, 0.112 * w),
                (0.16, 0.143 * sh),
                (0.31, 0.166 * sh),
                (0.435, 0.149 * sh),
                (0.512, 0.075 * b),
            ];
            let cloth = [
                (0.048, 0.1 * w),
                (0.16, 0.13 * sh),
                (0.31, 0.153 * sh),
                (0.435, 0.136 * sh),
                (0.501, 0.064 * b),
            ];
            let edge = edge.map(|(y, x)| (rise(y), x));
            let cloth = cloth.map(|(y, x)| (rise(y), x));
            fitted_panel(&mut p.matte, cuirass, &edge, front, 0.009, heraldry.edge);
            fitted_panel(
                &mut p.matte,
                cuirass,
                &cloth,
                front,
                TABARD_SURFACE_OFFSET,
                heraldry.field,
            );
            if let Some(mark) = figure.uniform.emblem {
                // Fit the full silhouette inside the cut panel on both sides.
                let radius = (0.115 * b).min((top - 0.035) * 0.39);
                insignia::embroidered(
                    &mut p.matte,
                    cuirass,
                    Vec2::new(0., rise(0.277)),
                    radius,
                    insignia::Mount::Tabard { front },
                    insignia::ink(figure.uniform, heraldry.field),
                    mark,
                );
                continue;
            }
            fitted_emblem(
                &mut p.matte,
                cuirass,
                Vec2::new(0.0, rise(0.31)),
                0.075 * b * ((top - 0.035) / 0.477).sqrt(),
                front,
                heraldry.emblem,
                heraldry.field,
                heraldry.mark,
            );
        }
    }
    if let Some(worn) = outfit.trimmings.neck {
        accessory_parts::neck_collar(p, worn, body, garment, l);
    }
    let outerwear = l.equipment.outerwear().map(|kind| {
        let support = figure.outerwear_support();
        let bib = equipment_outerwear::FittedApronBib::fit(kind, body, &support);
        (kind, support, bib)
    });
    if let Some(baldric) = figure.baldric() {
        baldric.emit_layered(
            p,
            equipped_plate.as_ref(),
            outerwear.as_ref().and_then(|(_, _, bib)| bib.as_ref()),
        );
    }
    if let (Some(item), Some(armor)) = (armor_item, &equipped_plate) {
        armor_parts::emit_dyed(p, armor, body, item, l.equipment.finishes.body);
    }
    if let Some(regalia) = outfit.regalia {
        wedding_groom::torso(p, body, garment, regalia.metal, regalia.gem, figure.uniform);
        wedding_groom::collar(p, body, outfit.tunic, regalia.metal);
        wedding_groom::sword(
            p,
            body,
            crate::props::Finish(figure.uniform).leather(LEATHER * 0.65),
            regalia.metal,
            regalia.gem,
        );
    }
    if let Some(ornament) = outfit.torso_ornament {
        if let (
            CreatureModel::Drider,
            Wardrobe::Native,
            TorsoOrnament::Harness { strap, ring, .. },
        ) = (l.model, l.wardrobe, ornament)
        {
            dungeon_parts::drider_harness(p, body, garment, strap, ring);
        } else if let (
            CreatureModel::DarkAngel,
            Wardrobe::Native,
            TorsoOrnament::Harness { strap, ring, .. },
        ) = (l.model, l.wardrobe, ornament)
        {
            champions::cross_belts(p, body, garment, strap, ring);
        } else if let TorsoOrnament::RivetedVest { strap, rivets } = ornament {
            let mut shoulders = plate.as_ref().or(shell).map_or_else(
                || body_shape.clone(),
                |layer| torso_layer_transition_support(&body_shape, layer),
            );
            if let Some(armor) = &equipped_plate {
                shoulders.union(armor.clone(), 0.0);
            }
            ornament_parts::emit_riveted_vest(p, body, garment, &shoulders, strap, rivets);
        } else {
            ornament_parts::emit(
                p,
                ornament,
                body,
                garment,
                &body_shape,
                ornament_parts::Fit {
                    neckline,
                    scarf_tail: scarf_tail.as_ref(),
                    collar: ornament_parts::CollarCut::resolve(l, outfit),
                },
            );
        }
    }
    let fitted_waist = outfit
        .trimmings
        .waist
        .filter(|w| w.attachment() == J::Torso);
    if !fitted_robe
        && (outfit.belt
            || fitted_waist.is_some()
            || matches!(
                outfit.details.hip,
                Some(crate::creatures::outfit::HipDecoration::BucklePouch { .. })
            ))
    {
        // Every fitted waist piece follows the torso surface it encloses.
        // Continuous robe bands retain their dedicated hip/robe frame.
        p.set_transform(reparent_mesh_transform(
            Plan::Biped,
            J::Hips,
            J::Torso,
            body.torso,
        ));
        if outfit.belt {
            waist_parts::belt_with_finish(
                p,
                body,
                waist_support,
                outfit.details.hip,
                figure.uniform,
            );
        }
        garment_details::emit_belt_static(p, outfit, body, waist_support);
        if let Some(worn) = fitted_waist {
            accessory_parts::waist(p, worn, body, waist_support);
        }
        p.set_transform(Affine3A::IDENTITY);
    }
    if let Some((kind, support, bib)) = outerwear {
        if matches!(
            kind.recipe().cut,
            super::outfit::outerwear::OuterwearCut::Drape(_)
        ) && figure.has_cloak_harness()
        {
            equipment_outerwear::emit_cloak_harness_dyed(
                p,
                body,
                &support,
                true,
                l.equipment.finishes.back,
            );
        } else {
            equipment_outerwear::emit_torso_fitted_dyed(
                p,
                kind,
                body,
                &support,
                bib.as_ref(),
                l.equipment.finishes.back,
            );
        }
    }
    reaper::gorget(p, figure);
    if l.model == CreatureModel::Giant
        && l.wardrobe == Wardrobe::Native
        && l.equipment.body.is_none()
        && l.equipment.shirt.is_none()
        && l.equipment.back.is_none()
    {
        giant::torso_trim(p, figure);
    }
}

/// The head, face, hair and headwear.
/// Skirts, a jerkin's peplum and a fitted robe, layered over the hips.
fn skirts(kit: &mut Kit, figure: &Figure, hips: Entity) -> Vec<garment_details::PanelSupport> {
    let mut detail_support = Vec::new();
    let fit_details = matches!(
        figure.outfit.details.hip,
        Some(
            crate::creatures::outfit::HipDecoration::Loincloth { .. }
                | crate::creatures::outfit::HipDecoration::RaggedApron { .. }
        )
    );
    let &Figure {
        look: ref l,
        body,
        build: b,
        outfit,
        boots,
        shoes,
        boot_shape,
        blocky,
        furry,
        cuirass,
        trousered,
        ref shell_shape,
        ref waist_support,
        ..
    } = figure;
    // Resolve the lower layer once so the tunic emitter and outer fit share
    // its cut, folds, phase and placement.
    let armor_panel = figure.tassets.filter(|_| !blocky && !furry);
    let articulated_tasset = figure
        .tasset_item
        .is_some_and(|item| item.articulated_limbs());
    let skirt_surface = |skirt: Skirt, layer: u8, articulated: bool| {
        let flare = if cuirass {
            0.185
        } else {
            0.208 + skirt.length * 0.045
        } * skirt.fullness
            * (1.0 - 0.025 * f32::from(layer));
        let length = skirt.length;
        let cut = if figure.cuisses.is_empty() {
            skirt_cut(body, flare, length, trousered, skirt.cutaway)
        } else {
            skirt_cut_over_cuisses(
                body,
                flare,
                length,
                trousered,
                skirt.cutaway,
                &figure.cuisses,
            )
        };
        let mut surface = ClothSurface::new(
            cut,
            length,
            if articulated {
                0
            } else if length > 0.5 || skirt.fullness > 1.2 {
                12
            } else {
                8
            },
            skirt.split,
            u64::from(l.v.shade) + u64::from(layer) * 31,
        )
        .with_hem(skirt.hem);
        surface.paired = skirt.center_panel.is_some();
        if surface.paired || skirt.waist != SkirtWaist::Natural {
            let seam = (0..=64)
                .map(|k| {
                    let angle = k as f32 * TAU / 64.0;
                    let height = skirt.waist_height(angle);
                    waist_parts::point(body, waist_support, height, angle, 0.006)
                })
                .collect();
            surface.seam = Some(std::sync::Arc::new(seam));
        }
        surface
    };
    let outfit_base = u8::from(armor_panel.is_some());
    let mut skirt_stack = Vec::new();
    if let Some(skirt) = outfit.skirt.filter(|_| !blocky && !furry) {
        skirt_stack.push((
            outfit_base,
            skirt,
            skirt_surface(skirt, 0, armor_panel.is_none() && articulated_tasset),
        ));
        for (slot, layer) in skirt.layers.into_iter().enumerate() {
            if let Some(layer) = layer {
                let index = slot as u8 + 1;
                let under = layer.resolve(skirt);
                skirt_stack.push((
                    outfit_base + index,
                    under,
                    skirt_surface(under, index, false),
                ));
            }
        }
    }
    if let Some(panel) = armor_panel {
        skirt_stack.insert(0, (0, panel, skirt_surface(panel, 0, articulated_tasset)));
    }
    // The front apron has its own contact solve, but does not disown the
    // short, surrounding garment beneath it. A fully surrounding lower
    // layer still participates in the shared length/pressure decision.
    let front_apron = l.equipment.outerwear().is_some_and(|outer| {
        matches!(
            outer.recipe().cut,
            outfit::outerwear::OuterwearCut::Apron { .. }
        )
    });
    let thigh_following = outfit.robe.is_none()
        && !fit_details
        && skirt_stack
            .iter()
            .all(|(_, skirt, _)| skirt.length <= body.thigh.length)
        && (front_apron
            || l.equipment
                .outerwear()
                .and_then(equipment_outerwear::lower_length)
                .is_none_or(|length| length <= body.thigh.length));
    // A sewn seam follows its belt independently of the lower cloth's
    // length or pressure profile. An independent tasset owns that separate
    // attachment even over a long retained skirt. The inner cloth keeps
    // its authored seam instead of being sewn onto armour it replaces.
    let belted_ordinary = figure.fitted_belt_skirt();
    let belted_armor = outfit.belt
        && !figure.fitted_robe
        && figure.tasset_item.is_some()
        && (thigh_following
            || (armor_panel.is_some()
                && outfit.robe.is_none()
                && !fit_details
                && l.equipment
                    .outerwear()
                    .and_then(equipment_outerwear::lower_length)
                    .is_none()));
    let follows_belt = |layer| {
        if armor_panel.is_some() {
            belted_armor && layer == 0
        } else {
            belted_ordinary || belted_armor
        }
    };
    if belted_ordinary || belted_armor {
        // Sew the tunic to the body inside the belt. A separate shirt
        // expands the belt, but must not reshape the underlying panel.
        let inner_waist = (belted_ordinary && figure.shirt_support.is_some())
            .then(|| torso_shape(body, None, figure.trim_neck));
        let waist_support = inner_waist.as_ref().unwrap_or(waist_support);
        for (layer, _, surface) in &mut skirt_stack {
            if !follows_belt(*layer) {
                continue; // Keep the original cloth's authored waist.
            }
            let edge = (0..=64)
                .map(|k| {
                    let angle = k as f32 * TAU / 64.0;
                    let h = BELT_BOTTOM_Y + if *layer == 0 { 0.012 } else { 0.015 };
                    let at = waist_parts::point(body, waist_support, h, angle, 0.003);
                    // Keep the lining behind the leather/metal edge, not as
                    // a colored bead on the visible face of the belt.
                    at - at.with_y(0.0).normalize_or_zero() * (0.006 * f32::from(*layer))
                })
                .collect();
            surface.tuck_waist(edge);
        }
    }
    // Fix the seam first, then fit the free material to the actual pelvis.
    // A fitted waistband must not pull the clearance back through the belly.
    for (_, _, surface) in &mut skirt_stack {
        *surface = surface.clone().fit_pelvis(body);
    }
    // A paired gown's lining can graze its sculpted bare thigh at rest.
    // Resolve that fit before the shell samples the lining, not as a pose
    // displacement. Other silhouettes retain their own fit contracts.
    if matches!(outfit.legs, Legs::Bare(_))
        && body.thigh.contour.is_some()
        && skirt_stack
            .iter()
            .find(|(index, _, _)| *index == outfit_base)
            .is_some_and(|(_, skirt, _)| skirt.center_panel.is_some())
    {
        for (_, _, lining) in skirt_stack
            .iter_mut()
            .filter(|(index, _, _)| *index > outfit_base)
        {
            lining.fit_bare_thigh_sides(body);
        }
    }
    // Resolve the stack from the innermost garment outward. Each outer
    // layer clears every lower layer, including through another layer's slit.
    for outer in (0..skirt_stack.len()).rev() {
        for inner in outer + 1..skirt_stack.len() {
            let under = skirt_stack[inner].2.clone();
            let garment = skirt_stack[inner].1;
            let raised_trim =
                garment.trim.is_some() || matches!(garment.pattern, Pattern::Brocade { .. });
            skirt_stack[outer].2 = skirt_stack[outer].2.clone().fit_over(
                under,
                Affine3A::IDENTITY,
                raised_trim,
                garment.center_panel,
            );
        }
    }
    if articulated_tasset {
        if let Some((_, _, surface)) = skirt_stack.first_mut() {
            surface.span_underlayer_relief();
        }
    }
    let skirt_layer = skirt_stack
        .first()
        .map(|(_, skirt, surface)| (*skirt, surface.clone()));
    let skirt_scale = storybook_part(Plan::Biped, J::Hips);
    // Sample the same resolved, fitted surfaces that are actually emitted,
    // including underlayers exposed below a split or a shorter outer hem.
    let mut lower_support = Vec::new();
    for (_, skirt, surface) in &skirt_stack {
        let trim = if skirt.trim.is_some() || matches!(skirt.pattern, Pattern::Brocade { .. }) {
            0.008
        } else {
            0.0
        };
        surface.visit_outer_samples(skirt.center_panel, 1, |point, _| {
            let mut point = point * skirt_scale;
            point.z += trim;
            lower_support.push(point);
        });
    }
    if let Some(robe) = outfit.robe {
        lower_support.extend(super::robe::neutral_outer_envelope(robe.fold_seed, body));
    }
    let mut overlays = Vec::new();
    let mut retained_surfaces = Vec::new();
    if let Some(outerwear) = l.equipment.outerwear() {
        if let Some(length) = equipment_outerwear::lower_length(outerwear) {
            let belt = super::robe::belt_on(body, BELT_CENTER_Y, waist_support);
            let build = |p: &mut Parts| {
                equipment_outerwear::emit_lower_dyed(
                    p,
                    outerwear,
                    body,
                    Vec2::new(belt.x * skirt_scale.x, belt.y * skirt_scale.z),
                    &lower_support,
                    &figure.outerwear_support(),
                    l.equipment.finishes.back,
                )
            };
            // Only a rigid lower layer can render directly from the cache.
            let model = if thigh_following || outfit.robe.is_some() || front_apron {
                kit.private_garment("equipment-lower", build)
            } else {
                kit.part("equipment-lower", build)
            };
            let entity = kit
                .commands
                .spawn((Transform::IDENTITY, Visibility::default()))
                .id();
            kit.commands.entity(entity).with_children(|p| {
                for part in &model.parts {
                    p.spawn((
                        Mesh3d(part.mesh.clone()),
                        MeshMaterial3d(part.material.clone()),
                        Transform::IDENTITY,
                        bevy::camera::primitives::Aabb {
                            center: bevy::math::Vec3A::new(0.0, -0.4, 0.0),
                            half_extents: bevy::math::Vec3A::splat(2.0 * body.build.max(1.0)),
                        },
                        crate::picking::LooseBounds,
                    ));
                }
            });
            kit.commands.entity(hips).add_child(entity);
            if thigh_following && !front_apron {
                for part in &model.parts {
                    kit.rig
                        .hip_garments
                        .push(super::super::skirt_motion::Panel::new(
                            entity,
                            part.mesh.clone(),
                            Vec3::ONE,
                            kit.meshes,
                        ));
                }
            }
            if front_apron {
                for part in &model.parts {
                    kit.rig.aprons.push(super::super::apron::Panel::new(
                        entity,
                        part.mesh.clone(),
                        kit.meshes,
                    ));
                }
            }
            kit.rig.drapes.push((entity, Drape::Skirt(length)));
            overlays.extend(model.parts.iter().map(|part| (entity, part.mesh.clone())));
            // Retained skirt surfaces and their outer apron must use exactly
            // the same stride/turn rotation, not different length responses.
            kit.rig.skirt_layers.push(entity);
        }
    }
    // Independent overlapping layers, including a tasset over a retained
    // long skirt, must yield together. The static fit already gives the
    // outer layer clearance; a divergent pressure profile would undo it.
    let shared_relief = outfit.skirt.and_then(|skirt| skirt.leg_relief);
    // Resolve armor contact once for the entire fitted stack. A short
    // overlying tasset must not opt out of the long skirt's deformation.
    let knee_contact = (outfit.legs == Legs::Plate
        && skirt_stack
            .iter()
            .any(|(_, skirt, _)| skirt.length > body.thigh.length))
    .then(|| skirt_knee_contact(l, body));
    // Long relief layers need a composed shin profile when footwear can
    // extend beyond the simple anatomical leg motion. Collect it once from
    // the actual rendered limb, not a parallel native/equipment recipe.
    let shin_mesh_contact = (figure.boots.is_some() || l.equipment.footwear().is_some())
        && skirt_stack
            .iter()
            .any(|(_, skirt, _)| skirt.length > body.thigh.length);
    let upper_thigh_contact = trousered && armor_panel.is_none() && skirt_stack.len() == 1;
    for (index, skirt, surface) in skirt_stack {
        let name = if index == 0 {
            "skirt".to_owned()
        } else {
            format!("skirt{index}")
        };
        let mut triangles = Vec::new();
        if outfit.robe.is_some() {
            let trim = if skirt.trim.is_some() || matches!(skirt.pattern, Pattern::Brocade { .. }) {
                0.008
            } else {
                0.0
            };
            let point = |row: usize, col: usize| {
                let p = surface.mesh_point(
                    row as f32 / surface.rows() as f32,
                    col as f32 * TAU / 64.0,
                    false,
                ) * skirt_scale;
                p + Vec3::new(p.x, 0.0, p.z).normalize_or_zero() * trim
            };
            for row in 0..surface.rows() {
                for col in 0..64 {
                    let [a, b, c, d] = [
                        point(row, col),
                        point(row, col + 1),
                        point(row + 1, col),
                        point(row + 1, col + 1),
                    ];
                    triangles.extend([[a, b, d], [a, d, c]]);
                }
            }
        }
        if fit_details {
            detail_support.push(garment_details::PanelSupport::Skirt {
                surface: surface.clone(),
                skirt: Box::new(skirt),
                scale: skirt_scale,
            });
        }
        let build = |p: &mut Parts| {
            let b = if skirt.sheer {
                &mut p.sheer
            } else if index == 0 && articulated_tasset {
                insignia::plate(p, armor_parts::limb_finish(l).metal)
            } else {
                &mut p.matte
            };
            skirt_cloth(b, surface, skirt);
            if index == outfit_base && figure.has_tabard() && figure.skirt_carries_tabard() {
                tabard(p, figure);
            }
        };
        let leg_relief = if index == outfit_base
            && kit.rig.style == Style::Wraith
            && matches!(
                outfit.details.hip,
                Some(outfit::HipDecoration::TornHem { .. })
            ) {
            Some(skirt_motion::LegRelief::SHROUD)
        } else if outfit.robe.is_none()
            && l.equipment.outerwear().is_none_or(|outer| {
                // A front apron is fitted over the displayed inner skirt;
                // a fully surrounding lower layer still owns the contact.
                matches!(
                    outer.recipe().cut,
                    outfit::outerwear::OuterwearCut::Apron { .. }
                ) || equipment_outerwear::lower_length(outer).is_none()
            })
        {
            shared_relief.or(skirt.leg_relief)
        } else {
            None
        };
        let fit = if let Some(mut relief) = leg_relief {
            if let Some(contact) = knee_contact {
                relief = relief.with_knee_contact(contact);
            }
            Some(
                skirt_motion::PanelFit::relief(relief, follows_belt(index))
                    .with_shin_mesh_contact(shin_mesh_contact)
                    .with_thigh_mesh_contact(true),
            )
        } else if thigh_following {
            Some(
                skirt_motion::PanelFit::thigh(follows_belt(index), skirt.swing_ease)
                    .with_thigh_mesh_contact(
                        upper_thigh_contact
                            && !skirt.sheer
                            && !skirt.cutaway
                            && skirt.swing_ease == skirt_motion::FrontEase::None,
                    ),
            )
        } else if follows_belt(index) {
            Some(skirt_motion::PanelFit::belt_drape())
        } else {
            None
        };
        let entity = if let Some(fit) = fit {
            kit.hip_garment(
                hips,
                Drape::Skirt(skirt.length),
                &name,
                skirt_scale,
                fit,
                build,
            )
        } else {
            kit.drape_scaled(
                hips,
                Transform::IDENTITY,
                Drape::Skirt(skirt.length),
                &name,
                skirt_scale,
                build,
            )
        };
        retained_surfaces.push((entity, triangles));
        kit.rig.skirt_layers.push(entity);
    }
    // A jerkin's free region: below the belt its leather is no longer
    // supported by the body and hangs as a short flared peplum over the tunic.
    if let Some(Outer::Shell {
        peplum: Some(peplum),
        ..
    }) = outfit.outer
    {
        let (top, offset) = shell_waist(
            shell_shape.as_ref().expect("peplum has a supporting shell"),
            body,
            0.075,
        );
        let bottom = Vec2::new(0.215 * b * body.hips_width, 0.162 * b);
        // The fitted seam and the free hip/hem have different supports.
        // Starting the hip at the narrow waist would make lower-layer fitting
        // enlarge an already sufficient hem by the same excessive factor.
        let cut = SkirtCut {
            waist: top,
            hip: bottom,
            hip_at: 0.5,
            hem: bottom,
            cutaway: peplum.cutaway,
        };
        let mut surface =
            ClothSurface::new(cut, peplum.length, 6, peplum.split, u64::from(l.v.pattern));
        let support = shell_shape.as_ref().expect("peplum has a supporting shell");
        let scale = storybook_part(Plan::Biped, J::Torso);
        surface.seam = Some(std::sync::Arc::new(
            (0..=64)
                .map(|k| {
                    waist_parts::point(body, support, 0.075, k as f32 * TAU / 64.0, 0.003) * scale
                        - offset
                })
                .collect(),
        ));
        if let Some((under_skirt, under)) = skirt_layer {
            surface = surface.fit_over(
                under,
                Affine3A::from_scale_rotation_translation(skirt_scale, Quat::IDENTITY, -offset),
                under_skirt.trim.is_some(),
                under_skirt.center_panel,
            );
        }
        if fit_details {
            detail_support.push(garment_details::PanelSupport::Peplum {
                surface: surface.clone(),
                color: peplum.color,
                trim: peplum.trim,
                offset,
            });
        }
        kit.drape(
            hips,
            Transform::from_translation(offset),
            Drape::Skirt(peplum.length),
            "peplum",
            |p| draped_cloth(&mut p.satin, surface, peplum.color, peplum.trim),
        );
    }
    if let Some(robe) = outfit.robe {
        let sashes = [(0.05f32, 0.32f32), (0.085, 0.26)].map(|(dx, end)| super::robe::SashTail {
            path: [
                Vec2::new(dx, 0.10),
                Vec2::new(dx + 0.01, -0.04),
                Vec2::new(dx + 0.015, 0.06 - end),
            ],
            radii: [
                Vec2::new(0.022, 0.006),
                Vec2::new(0.024, 0.006),
                Vec2::new(0.026, 0.006),
            ],
            color: robe.trim * 0.8,
        });
        kit.rig.robe = Some(super::robe::spawn(
            kit.commands,
            kit.library,
            kit.meshes,
            hips,
            robe,
            body,
            boot_shape,
            if (boots.is_some() || shoes.is_some()) && !blocky && !furry {
                BootLast {
                    build: b,
                    heeled: boots.is_some_and(|boots| boots.heel)
                        || shoes.is_some_and(|shoes| shoes.heel),
                }
                .contacts()
            } else {
                body.feet
            },
            &sashes,
        ));
        if let Some(rig) = &mut kit.rig.robe {
            if l.equipment.outerwear() == Some(outfit::outerwear::OuterwearAppearance::Robe) {
                let seam = equipment_outerwear::robe_waist_seam(body, waist_support)
                    .into_iter()
                    .map(|p| p * storybook_part(Plan::Biped, J::Torso))
                    .collect();
                rig.attach_waist(seam, body.torso, kit.meshes);
            }
            for (entity, triangles) in retained_surfaces {
                rig.retain_surface(entity, triangles);
            }
            for (entity, mesh) in overlays {
                rig.attach_overlay(entity, mesh, kit.meshes);
            }
            rig.refresh_layers(kit.meshes);
        }
    }
    detail_support
}

/// Share local geometry within one appearance when a recipe has no handed
/// features. Each joint still owns its transform, bones and contact path.
fn limb_key(part: &str, side: f32, sided: bool) -> String {
    let suffix = if !sided {
        ""
    } else if side > 0.0 {
        "l"
    } else {
        "r"
    };
    format!("{part}{suffix}")
}

/// The exact local inputs to the two organic upper arm emitters. Shoulder
/// placement, torso shape and the rest of the outfit belong to the wearer.
#[derive(Clone, Copy)]
struct UpperArmSurface {
    side: f32,
    build: f32,
    length: f32,
    muscle: f32,
    bare: bool,
    color: Vec3,
}

impl UpperArmSurface {
    fn emit(self, mesh: &mut Builder) {
        let Self {
            side,
            build,
            length,
            muscle,
            bare,
            color,
        } = self;
        if bare {
            organic_upper_arm(mesh, side, build, length, muscle, true, color);
        } else {
            organic_upper_sleeve(mesh, side, build, length, muscle, color);
        }
    }

    fn source(self) -> JointSource {
        let finish = if self.bare { "bare" } else { "sleeve" };
        let side = if self.side > 0.0 { "l" } else { "r" };
        let shape = [self.build, self.length, self.muscle].map(f32::to_bits);
        let pigment = self.color.to_array().map(f32::to_bits);
        let key = format!("creature/upper-arm/{finish}/{side}/{shape:x?}/{pigment:x?}");
        // Skin tones multiply the number of distinct meshes. Keep the
        // worker's limited preferred space for common uniform sleeves.
        if self.bare {
            JointSource::Ordinary(key)
        } else {
            JointSource::Frequent(key)
        }
    }
}

/// Both arms, from the shoulder to the hand, with their sleeves and armour.
fn arms(kit: &mut Kit, figure: &Figure, torso: Entity) {
    let &Figure {
        look: ref l,
        style,
        body,
        build: b,
        arm_len,
        outfit,
        blocky,
        furry,
        bare_arms,
        sleeve,
        forearm,
        styled,
        hand_color,
        armor_item,
        ..
    } = figure;
    let metal = outfit.arms == Arms::Plate;
    let plate_hand = matches!(outfit.hands, Handwear::Plate(_));
    let hand_finish = l.livery.and_then(|dye| dye.metal).filter(|_| plate_hand);
    // The wrap owns the upper sleeve. Use the fitted cloth surface
    // directly, avoiding a second shell over hidden puffs and pauldrons.
    let wrap = l.equipment.wrap_robe(body.woman);
    let outer_sleeve = l.equipment.outerwear().filter(|kind| kind.has_sleeves());
    let light_cap = armor_item.and_then(armor_parts::shoulder_finish);
    let plate = (metal && !wrap).then(|| {
        let trim = armor_parts::limb_finish(l).trim;
        let finish = PauldronFinish {
            face: sleeve,
            rim: trim.map_or(GILT, insignia::rgb),
            ..PauldronFinish::STEEL
        };
        (finish, body.woman && trim.is_some())
    });
    let skeletal = body.skeletal;
    let bone_upper = skeletal && bare_arms && !wrap;
    let share_upper = !bone_upper
        && !kit.ghost
        && !style.trailing_ghost()
        && !blocky
        && !furry
        && (metal || light_cap.is_none())
        && styled.is_none()
        && outfit.details.shoulder_sleeve.is_none()
        && outfit.trimmings.shoulders.is_none()
        && outfit.trimmings.armlets.is_none()
        && outfit.trimmings.peaks.is_none()
        && outfit.regalia.is_none()
        && outer_sleeve.is_none();
    for (side, arm, fore, hand) in [
        (1.0f32, J::ArmL, J::ForeL, J::HandL),
        (-1.0, J::ArmR, J::ForeR, J::HandR),
    ] {
        let tag = if side > 0.0 { "l" } else { "r" };
        let shoulder = body.shoulder(side);
        let surface = UpperArmSurface {
            side,
            build: b,
            length: arm_len,
            muscle: body.profile.muscle,
            bare: !wrap && (metal || bare_arms),
            color: if wrap {
                outfit::outerwear::OuterwearAppearance::Robe
                    .recipe_dyed(l.equipment.finishes.back)
                    .cloth
            } else {
                sleeve
            },
        };
        let build = |p: &mut Parts| {
            if wrap {
                surface.emit(&mut p.matte);
                return;
            }
            if blocky {
                StoneFinish::for_model(l.model).emit_on(
                    p,
                    Vec3::Y * -0.16,
                    Vec3::new(0.085, 0.17, 0.085),
                    sleeve,
                    8,
                    metal,
                );
                return;
            }
            let m = if metal { &mut p.metal } else { &mut p.matte };
            if furry {
                fur_parts::Coat::hanging_limb(
                    body.elbow().length(),
                    Vec2::splat(0.1 * b),
                    0.10 * arm_len,
                    sleeve,
                    29 + side as u64,
                )
                .emit(p);
            } else if bone_upper {
                dungeon_parts::bone(p, body.elbow(), 0.028, false, l.skin);
            } else {
                surface.emit(m);
            }

            if style.trailing_ghost() {
                ghost::sleeve(p, body, side, l);
            }
            if let (false, Some(mut finish)) = (metal, light_cap) {
                // Lighter armours cap the shoulder over the sleeve, as on the sheets.
                if let Some(dye) = l.equipment.finishes.body {
                    finish.face = if finish.leather {
                        dye.leather.map_or(finish.face, insignia::rgb)
                    } else {
                        dye.metal.map_or(finish.face, insignia::metal)
                    };
                    finish.rim = dye.trim.map_or(finish.rim, insignia::rgb);
                }
                biped_pauldron(p, side, body, finish);
            }
            if let Some((finish, crested)) = plate {
                fitted_pauldron(p, side, body, finish, crested);
                // Rerebrace lames below the pauldron, each tucked under the last.
                plate_lames(&mut p.metal, &rerebrace_lames(body), sleeve);
            }
            if let Some(fringe) = outfit.trimmings.shoulders {
                fringe_parts::shoulder(
                    p,
                    fringe,
                    Vec3::new(side * 0.015, 0.025, 0.0),
                    Vec2::new(0.105, 0.095) * b,
                    b,
                );
            }
            if let Some(styled) = styled {
                if let Some(shirt) = l.equipment.shirt.filter(|_| styled.cut == SleeveCut::Short) {
                    equipment_shirts::emit_short_sleeve_dyed(
                        p,
                        shirt,
                        body,
                        side,
                        arm_len,
                        l.equipment.finishes.shirt,
                    );
                } else if styled.cut == SleeveCut::Bishop {
                    bishop_sleeve::upper(
                        p,
                        body,
                        side,
                        styled.color,
                        styled.flare.unwrap_or(styled.color),
                    );
                } else {
                    styled_sleeve_top(
                        p,
                        styled,
                        side,
                        b,
                        arm_len,
                        body.profile.muscle,
                        outfit.bodice.edge,
                    );
                }
            }
            if let Some(regalia) = outfit.regalia {
                wedding_groom::epaulette(p, side, b, arm_len, body.profile.muscle, regalia.metal);
            }
            if let Some(color) = outfit.trimmings.armlets {
                accessory_parts::armlet(p, color, b, arm_len);
            }
            if let Some(color) = outfit.trimmings.peaks {
                accessory_parts::peak(p, color, side, b);
            }
            if let Some(sleeve) = outfit.details.shoulder_sleeve {
                match sleeve {
                    outfit::ShoulderSleeve::LeafCap { leaf, trim } => {
                        foliage_parts::shoulder_cap(p, side, b, arm_len, leaf, trim);
                    }
                    outfit::ShoulderSleeve::Drape { sleeve, trim } => {
                        arm_drape::emit(p, sleeve, side, b, arm_len, body.profile.muscle, trim);
                    }
                }
            }
            if let Some(outerwear) = outer_sleeve {
                equipment_outerwear::emit_robe_sleeve_dyed(
                    p,
                    outerwear,
                    0.31 * arm_len,
                    b,
                    true,
                    l.equipment.finishes.back,
                );
            }
        };
        let upper = if share_upper || (wrap && !kit.ghost) {
            let source = if let Some((finish, crested)) = plate {
                let shape = [b, arm_len, body.profile.muscle].map(f32::to_bits);
                let face = finish.face.to_array().map(f32::to_bits);
                let rim = finish.rim.to_array().map(f32::to_bits);
                JointSource::Frequent(format!(
                    "creature/plate/{shape:x?}/{face:x?}/{rim:x?}/{crested}/arm{tag}"
                ))
            } else {
                surface.source()
            };
            kit.shared_joint(arm, torso, shoulder, source, build)
        } else {
            kit.joint(arm, torso, shoulder, &format!("arm{tag}"), build)
        };
        let fore_key = limb_key(
            "fore",
            side,
            forearm.is_sided() || styled.is_some_and(|s| s.cut == SleeveCut::Bishop),
        );
        let build_forearm = |p: &mut Parts| {
            forearm.emit(p, body, side);
            if let Some(sleeve) = styled.filter(|s| s.cut == SleeveCut::Bishop) {
                bishop_sleeve::lower(
                    p,
                    body,
                    side,
                    sleeve.color,
                    sleeve.flare.unwrap_or(sleeve.color),
                );
            }
            if let Some(regalia) = outfit.regalia {
                let support = forearm_sleeve_form(b, arm_len, body.profile.muscle);
                wedding_groom::bracer(p, &support, b, arm_len, regalia.metal);
            }
        };
        let lower = if kit.ghost
            || furry
            || blocky
            || outfit.regalia.is_some()
            || styled.is_some_and(|s| s.cut == SleeveCut::Bishop)
        {
            kit.joint(fore, upper, body.elbow(), &fore_key, build_forearm)
        } else {
            kit.shared_joint(
                fore,
                upper,
                body.elbow(),
                forearm.source(body, &fore_key),
                build_forearm,
            )
        };
        if l.model == CreatureModel::MagicColossus {
            kit.attach(lower, Transform::IDENTITY, "runic-bracer", |p| {
                dungeon_parts::runic_guard(p, l, 0.295, 0.148);
                for digit in 0..4 {
                    carved_stone(
                        &mut p.stone,
                        Vec3::new((digit as f32 - 1.5) * 0.056, -0.364, 0.098),
                        Vec3::new(0.026, 0.057, 0.034),
                        l.skin,
                        45 + digit,
                    );
                }
            });
        }
        if skeletal && matches!(outfit.hands, Handwear::Bare(_)) {
            let grip = kit.joint(hand, lower, body.hand, &format!("digits{side}"), |p| {
                dungeon_parts::digits(p, side, hand_color);
            });
            if side > 0.0 {
                super::shield::mount(kit, grip, side, l);
            }
            continue;
        }
        let grip = kit
            .commands
            .spawn((
                Transform::from_translation(body.hand).with_scale(Vec3::splat(body.grip_scale())),
                Visibility::default(),
            ))
            .id();
        kit.commands.entity(lower).add_child(grip);
        kit.rig.joints[hand as usize] = Some(grip);
        kit.rig.rest[hand as usize] = body.hand;
        if !blocky {
            // Keep the socket stable; the visible glove still uses the
            // standard hand mesh scale, independently of its held object.
            let palm_at = Transform::from_scale(Vec3::splat(
                super::super::anatomy::HAND_SCALE / body.grip_scale(),
            ));
            let part = if side > 0.0 { "handl" } else { "handr" };
            // Resolve the palm for the actual visual grip. Animation uses
            // the same capability rather than guessing from the creature style.
            let clawed = matches!(
                style,
                Style::Zombie
                    | Style::Vampire
                    | Style::Troll
                    | Style::Medusa
                    | Style::Phantom
                    | Style::Wraith
            );
            let grip_side = if side > 0.0 {
                GripSide::Left
            } else {
                GripSide::Right
            };
            let open_palm = kit.rig.open_palms[grip_side.index()];
            let relaxed = grip_side == GripSide::Left && open_palm;
            let build = |p: &mut Parts| {
                if let Some(gloves) = l.equipment.hands {
                    equipment_gloves::emit_hand(
                        p,
                        (gloves, l.equipment.finishes.hands),
                        Vec3::Y * (0.01 * arm_len),
                        side,
                        b,
                        relaxed,
                        clawed,
                    );
                } else {
                    let surface = if plate_hand {
                        insignia::plate(p, hand_finish)
                    } else {
                        &mut p.matte
                    };
                    let at = Vec3::Y * (0.01 * arm_len);
                    if open_palm {
                        open_hand_surface(surface, at, side, b, hand_color, clawed);
                    } else {
                        fist_surface(surface, at, side, b, hand_color);
                    }
                }
                if furry && l.equipment.hands.is_none() {
                    // Resolve all roots against the finished bare hand before adding
                    // any claws, so one claw cannot become another's support.
                    let roots: Vec<_> = (0..3)
                        .filter_map(|k| {
                            let spread = if relaxed { 0.021 * 1.4 } else { 0.019 };
                            let x = -side * if relaxed { 0.018 } else { 0.012 } * b;
                            let z = (1.5 - k as f32) * spread * b;
                            p.matte
                                .outer_surface(Vec3::new(x, 0.01 * arm_len, z), Vec3::NEG_Y)
                        })
                        .map(|at| at + Vec3::Y * (0.004 * b))
                        .collect();
                    exposed_claws(p, roots, Vec3::new(0.0, -0.035, 0.012) * b, 0.008 * b);
                }
            };
            if kit.ghost || furry || style.trailing_ghost() {
                kit.attach(grip, palm_at, part, build);
            } else {
                // Only the palm shape, fitted glove and pigments enter the mesh.
                // Shield paint, wrist placement and the rest of the outfit stay local.
                let shape = [b, arm_len].map(f32::to_bits);
                let claws = relaxed && clawed;
                let finish = if let Some(kind) = l.equipment.hands {
                    let dye = l.equipment.finishes.hands.unwrap_or_default();
                    let color = kind.dyed_color(Some(dye)).to_array().map(f32::to_bits);
                    format!("{kind:?}/{color:x?}/{:?}/{:?}", dye.trim, dye.primary)
                } else {
                    format!(
                        "{:x?}/{plate_hand}/{hand_finish:?}",
                        hand_color.to_array().map(f32::to_bits)
                    )
                };
                let key = format!("creature/palm/{shape:x?}/{relaxed}/{claws}/{finish}/{part}");
                let model = kit.shared_model(JointSource::Ordinary(key), build);
                kit.attach_model(grip, palm_at, part, model);
            }
        }
        if side > 0. {
            super::shield::mount(kit, grip, side, l);
        }
    }
}

/// Both legs, from the thigh to the foot, with their garments and footwear.
fn legs(kit: &mut Kit, figure: &Figure, hips: Entity) {
    let &Figure {
        look: ref l,
        style,
        body,
        build: b,
        outfit,
        boots,
        shoes,
        boot_shape,
        blocky,
        furry,
        pants,
        barefoot,
        trousered,
        boot,
        ..
    } = figure;
    let boot_material = boots.map_or(BootMaterial::Soft, |boot| boot.material);
    let boot_finish = l
        .livery
        .and_then(|dye| dye.metal)
        .filter(|_| boot_material == BootMaterial::Plate);
    let bare_bones = body.skeletal
        && matches!(
            outfit.legs,
            Legs::Bare(Pigment::Skin(_)) | Legs::Fitted(Pigment::Skin(_))
        );
    // Only plain cloth has no side-specific geometry or special material.
    // For organic bipeds these are all the inputs to HumanoidBody's thigh
    // (including its optional muscle contour), the fabric ease and the dye.
    let trousers =
        (trousered && !kit.ghost && !blocky && !furry && outfit.trimmings.garter.is_none()).then(
            || {
                let cut = [b, body.profile.muscle].map(f32::to_bits);
                let pigment = pants.to_array().map(f32::to_bits);
                format!("creature/trousers/{}/{cut:x?}/{pigment:x?}", body.woman)
            },
        );
    for (side, leg, shin, foot) in [
        (1.0f32, J::LegL, J::ShinL, J::FootL),
        (-1.0, J::LegR, J::ShinR, J::FootR),
    ] {
        let build = |p: &mut Parts| {
            if blocky {
                if l.model == CreatureModel::MagicColossus {
                    dungeon_parts::runic_guard(p, l, 0.40, 0.103);
                    return;
                }
                stone(
                    &mut p.matte,
                    Vec3::Y * -0.22,
                    Vec3::new(0.095, 0.22, 0.095),
                    pants,
                    11,
                );
                return;
            }
            if furry {
                fur_parts::Coat::hanging_limb(
                    body.knee().length(),
                    Vec2::splat(0.12 * b),
                    0.13,
                    pants,
                    47 + side as u64,
                )
                .emit(p);
            } else if outfit.legs == Legs::Plate {
                // Cuisses over the mail: overlapping lames down to the knee cop.
                sculpted_limb(&mut p.matte, body.thigh, pants);
                // The cutaway covers the top two rings. Leave their mail
                // lining in place so the upper plate can't pierce the skirt.
                let limb = armor_parts::limb_finish(l);
                plate_lames(
                    insignia::plate(p, limb.metal),
                    &figure.cuisses,
                    limb.metal.map_or(STEEL, insignia::metal),
                );
            } else if bare_bones {
                dungeon_parts::bone(p, body.knee(), 0.036, false, pants);
            } else if trousered {
                // Trousers ease over the thigh, which stays fullest above the middle.
                trouser_leg(&mut p.matte, body.thigh, b, false, pants);
            } else {
                // Hip to knee: the thigh is fullest above the middle.
                sculpted_limb(&mut p.matte, body.thigh, pants);
            }
            if let Some(garter) = outfit.trimmings.garter.filter(|_| side > 0.0 && !blocky) {
                accessory_parts::garter(p, garter, b);
            }
        };
        let root = body.leg_root(side);
        let thigh = if let Some(key) = &trousers {
            kit.shared_joint(leg, hips, root, JointSource::Frequent(key.clone()), build)
        } else {
            let key = limb_key("leg", side, furry || outfit.trimmings.garter.is_some());
            kit.joint(leg, hips, root, &key, build)
        };
        let shin_key = limb_key(
            "shin",
            side,
            furry
                || outfit.legs == Legs::Plate
                || l.equipment.footwear().is_some()
                || boots.is_some_and(|boot| boot.buckles),
        );
        let lower_leg = kit.joint(shin, thigh, body.knee(), &shin_key, |p| {
            if l.model == CreatureModel::MagicColossus {
                dungeon_parts::runic_guard(p, l, 0.40, 0.112);
                return;
            }
            if blocky {
                stone(
                    &mut p.matte,
                    Vec3::Y * -0.2,
                    Vec3::new(0.088, 0.2, 0.088),
                    pants * 0.92,
                    12,
                );
                return;
            }
            if outfit.legs == Legs::Plate {
                // A knee cop with a wing.
                let limb = armor_parts::limb_finish(l);
                let face = limb.metal.map_or(STEEL, insignia::metal);
                let surface = insignia::plate(p, limb.metal);
                if let Some(trim) = limb.trim.filter(|_| body.woman) {
                    heraldic_knee(surface, face, insignia::rgb(trim));
                } else {
                    surface.blob(
                        Vec3::new(0.0, 0.0, 0.03),
                        PLATE_KNEE_COP_RADII,
                        2,
                        0.0,
                        face * 1.05,
                    );
                }
                surface.blob(
                    Vec3::new(side * 0.05, 0.0, 0.02),
                    PLATE_KNEE_WING_RADII,
                    2,
                    0.0,
                    face,
                );
            }
            // Knee, calf, boot with a turned-down cuff, foot and toe.
            if furry {
                fur_parts::Coat::hanging_limb(
                    body.ankle().length(),
                    Vec2::new(0.08 * b, 0.085 * b),
                    0.11,
                    pants,
                    53 + side as u64,
                )
                .emit(p);
            } else if bare_bones {
                dungeon_parts::bone(p, body.ankle(), 0.021, true, pants);
            } else if trousered {
                // Cloth gathers below the knee before the boot.
                trouser_leg(&mut p.matte, body.shin, b, true, pants);
            } else {
                // Knee to ankle, the calf full at the back.
                sculpted_limb(&mut p.matte, body.shin, pants);
            }
            if let Some(kind) = l.equipment.footwear() {
                let fit = figure
                    .fitted_shin
                    .as_ref()
                    .expect("equipped footwear has one resolved fit");
                equipment_footwear::emit_fitted_shaft(
                    p,
                    fit,
                    side,
                    boot,
                    kind.colors(l.equipment.finishes.feet).1,
                );
                return;
            }
            let boot_top = boot_shape.top;
            if boots.is_some() {
                if let Some(fringe) = outfit.trimmings.boot_tops {
                    if let Some(shaft) = &figure.native_shaft {
                        shaft.fringe(p, fringe, b);
                    } else {
                        fringe_parts::rim(
                            p,
                            fringe,
                            Vec3::Y * boot_top,
                            Vec2::splat(boot_shape.radius_top + 0.008 * b),
                            b,
                        );
                    }
                }
            }
            // Bare legs end in the foot itself, not in a shaft round the
            // ankle, unless boots are pulled on over them.
            if let Some(shaft) = &figure.native_shaft {
                shaft.emit(
                    boot_parts::material_surface(p, boot_material, boot_finish),
                    boot,
                );
            } else if boots.is_some() && !furry {
                // Only boots own shafts. Bare feet and low shoes never acquire
                // one merely because fitted skin, trousers or armor cover a calf.
                boot_parts::material_surface(p, boot_material, boot_finish).prism(
                    Vec3::Y * boot_top,
                    Vec3::Y * boot_shape.bottom,
                    boot_shape.radius_top,
                    boot_shape.radius_bottom,
                    8,
                    boot,
                    0.0,
                );
            }
            if let Some(shoes) = shoes {
                // Resolve every band against the actual calf/retained leg armor
                // before emission, so bands cannot support themselves. The lowest
                // station clears the shoe upper in its ankle frame. Keep the count,
                // top extent and material, adapting spacing to the available calf.
                let bands = shoes.band_count();
                let low = body.ankle().y
                    + boot_parts::shoe_upper_top(BootLast {
                        build: b,
                        heeled: shoes.heel,
                    })
                    + 0.014;
                let top = (boot_shape.bottom + 0.012 + 0.05 * (bands - 1) as f32).max(low);
                let fitted: Vec<_> = (0..bands)
                    .filter_map(|k| {
                        radial_parts::RoundedBandProfile {
                            height: low + (top - low) * k as f32 / (bands - 1).max(1) as f32,
                            half_height: 0.006,
                            clearance: 0.002,
                            radial_half: 0.006,
                            sides: 16,
                            sections: 4,
                        }
                        .resolve_layers(p, shoes.color, None)
                    })
                    .collect();
                for band in fitted {
                    for triangle in band.surface_triangles() {
                        p.satin.tri(triangle, shoes.color);
                    }
                }
            }
            if let Some(binding) = outfit
                .trimmings
                .calf_bindings
                .filter(|_| barefoot && !furry && outfit.legs != Legs::Plate)
            {
                accessory_parts::calf_bindings(p, binding);
            } else if boots.is_some_and(|boots| boots.cuffed) {
                let (radius, thickness) = (boot_shape.cuff_radius, boot_shape.cuff_thickness);
                if let Some(shaft) = &figure.native_shaft {
                    shaft.band(
                        boot_parts::material_surface(p, boot_material, boot_finish),
                        boot_top,
                        thickness,
                        boot * 1.15,
                    );
                } else {
                    boot_parts::material_surface(p, boot_material, boot_finish).torus(
                        Vec3::Y * boot_top,
                        Vec3::Y,
                        radius,
                        thickness,
                        12,
                        3,
                        boot * 1.15,
                    );
                }
            }
            if boots.is_some_and(|boots| boots.buckles) {
                for y in [-0.3f32, -0.37] {
                    if let Some(shaft) = &figure.native_shaft {
                        shaft.buckled_band(p, y, side, boot * 0.6);
                    } else {
                        p.satin
                            .torus(Vec3::Y * y, Vec3::Y, 0.068 * b, 0.009, 12, 3, boot * 0.6);
                        p.metal.cuboid(
                            Vec3::new(side * 0.06 * b, y, 0.02),
                            Vec3::new(0.008, 0.014, 0.014),
                            Quat::IDENTITY,
                            Vec3::new(0.74, 0.5, 0.26),
                        );
                    }
                }
            }
        });
        // A boot below the ankle is independent of its fitted shaft, knee
        // and wearer. Keep sandals with exposed toes on the anatomical path.
        let footwear = l
            .equipment
            .footwear()
            .map(|kind| (kind, kind.colors(l.equipment.finishes.feet).1));
        let regalia_foot = reaper::boots(figure).then(|| reaper::Finish::of(figure));
        let build = |p: &mut Parts| {
            if let Some(finish) = regalia_foot {
                reaper::foot(p, finish, b);
                return;
            }
            if body.skeletal && matches!(outfit.feet, Feet::Bare(Pigment::Skin(_))) {
                dungeon_parts::toes(p, boot);
                return;
            }
            p.set_transform(Affine3A::from_translation(Vec3::Y * 0.4));
            if blocky {
                if l.model == CreatureModel::MagicColossus {
                    for i in 0..3 {
                        carved_stone(
                            &mut p.stone,
                            Vec3::new((i as f32 - 1.) * 0.076, -0.428, 0.188),
                            Vec3::new(0.036, 0.042, 0.062),
                            l.skin,
                            64 + i,
                        );
                    }
                }
                // The same stone foot, now articulated at the ankle
                // so its broad sole can stay level during support.
                StoneFinish::for_model(l.model).emit(
                    p,
                    Vec3::new(0.0, -0.43, 0.05),
                    Vec3::new(0.105, 0.045, 0.16),
                    boot,
                    13,
                );
                return;
            }
            if let Some((kind, trim)) = footwear {
                p.set_transform(Affine3A::IDENTITY);
                equipment_footwear::emit_foot(
                    p,
                    kind,
                    BootLast {
                        build: b,
                        heeled: kind.heeled(),
                    },
                    boot,
                    trim,
                );
            } else if let Some(shoes) = shoes.filter(|_| !furry) {
                p.set_transform(Affine3A::IDENTITY);
                let upper = if shoes.sandal { l.skin } else { shoes.color };
                boot_parts::emit_shoe(
                    p,
                    BootLast {
                        build: b,
                        heeled: shoes.heel,
                    },
                    upper,
                    shoes.color,
                );
                if shoes.sandal && style == Style::Troll {
                    // Sandals expose toes. Mount their claws on the emitted
                    // upper, in its actual ankle frame, not the bare-foot frame.
                    fitted_toe_claws(
                        p,
                        Vec3::new(0.0, -0.057, 0.0),
                        0.035 * b,
                        0.004,
                        Vec3::new(0.0, -0.004, 0.025),
                        0.008,
                    );
                }
            } else if let Some(boots) = boots.filter(|_| !furry) {
                p.set_transform(Affine3A::IDENTITY);
                boot_parts::emit_with_material(
                    p,
                    BootLast {
                        build: b,
                        heeled: boots.heel,
                    },
                    boot,
                    boot_material,
                    boot_finish,
                );
            } else {
                if furry {
                    // Fur retains its existing exposed paw volumes and colour.
                    for (i, (center, radii)) in body.feet.into_iter().enumerate() {
                        p.satin.blob(
                            center - Vec3::Y * 0.4,
                            radii,
                            (2 - i) as u64,
                            0.0,
                            if i == 2 { boot * 0.55 } else { boot },
                        );
                    }
                } else {
                    // One skin surface instead of separate overlapping instep,
                    // toe and dark sole meshes. The same anatomy still supplies
                    // the foot envelope to the rig and surrounding garments.
                    fitted_bare_foot(&mut p.satin, body, boot);
                }
                if furry || style == Style::Troll {
                    fitted_toe_claws(
                        p,
                        Vec3::new(0.0, body.feet[1].0.y - 0.4, 0.0),
                        0.035 * b,
                        0.004 * b,
                        Vec3::new(0.0, -0.02, 0.05) * b,
                        0.012 * b,
                    );
                }
            }
        };
        if !kit.ghost
            && !blocky
            && !furry
            && (regalia_foot.is_some()
                || footwear.is_some()
                || (shoes.is_none() && boots.is_some()))
        {
            let shape = b.to_bits();
            let color = boot.to_array().map(f32::to_bits);
            // The cache identity belongs to the resolved foot construction,
            // not merely its underlying boot pigment. Species regalia uses
            // different geometry and independent metal/trim finishes.
            let cut = if let Some(finish) = regalia_foot {
                format!(
                    "regalia/{:x?}/{:x?}",
                    finish.plate.to_array().map(f32::to_bits),
                    finish.trim.to_array().map(f32::to_bits),
                )
            } else if let Some((kind, trim)) = footwear {
                format!("{kind:?}/{:x?}", trim.to_array().map(f32::to_bits))
            } else {
                format!(
                    "native/{}/{boot_material:?}/{boot_finish:?}",
                    boots.is_some_and(|boot| boot.heel)
                )
            };
            let key = format!("creature/boot/{shape:x}/{color:x?}/{cut}/foot");
            kit.shared_joint(
                foot,
                lower_leg,
                body.ankle(),
                JointSource::Frequent(key),
                build,
            );
        } else {
            kit.joint(foot, lower_leg, body.ankle(), "foot", build);
        }
    }
    rogue::biped_features(kit, l);
}

/// A closed, smoothly shaded foot loft through the anatomical contact volumes.
///
/// Use bounded axial sections instead of stacking independent skin primitives.
/// This keeps the authored ankle/sole/toe envelope and builds a single small
/// mesh without sampling a volumetric field.
fn fitted_bare_foot(builder: &mut Builder, body: HumanoidBody, color: Vec3) {
    const ROWS: usize = 20;
    const SIDES: usize = 16;
    let low = body
        .feet
        .iter()
        .map(|(center, radii)| *center - *radii)
        .reduce(Vec3::min)
        .unwrap();
    let high = body
        .feet
        .iter()
        .map(|(center, radii)| *center + *radii)
        .reduce(Vec3::max)
        .unwrap();
    let rear = body
        .feet
        .iter()
        .min_by(|(a, ar), (b, br)| (a.z - ar.z).total_cmp(&(b.z - br.z)))
        .unwrap()
        .0;
    let front = body
        .feet
        .iter()
        .max_by(|(a, ar), (b, br)| (a.z + ar.z).total_cmp(&(b.z + br.z)))
        .unwrap()
        .0;
    // Each section follows the actual authored ellipsoids. The three adjacent
    // samples soften transitions where the instep, forefoot and sole overlap.
    let section = |i: usize| {
        if i == 0 {
            return Vec3::new(0.0, rear.y, rear.y);
        }
        if i == ROWS {
            return Vec3::new(0.0, front.y, front.y);
        }
        let t = 0.5 - 0.5 * (PI * i as f32 / ROWS as f32).cos();
        let z = low.z.lerp(high.z, t);
        let mut radius = 0.0f32;
        let mut bottom = f32::INFINITY;
        let mut top = f32::NEG_INFINITY;
        for (center, radii) in body.feet {
            let u = (z - center.z) / radii.z;
            if u.abs() > 1.0 {
                continue;
            }
            let scale = (1.0 - u * u).max(0.0).sqrt();
            radius = radius.max(radii.x * scale);
            bottom = bottom.min(center.y - radii.y * scale);
            top = top.max(center.y + radii.y * scale);
        }
        Vec3::new(radius, bottom, top)
    };
    let sections: [Vec3; ROWS + 1] = std::array::from_fn(section);
    let rings: [[Vec3; SIDES]; ROWS + 1] = std::array::from_fn(|i| {
        let profile = if i == 0 || i == ROWS {
            sections[i]
        } else {
            (sections[i - 1] + sections[i] * 6.0 + sections[i + 1]) / 8.0
        };
        let t = 0.5 - 0.5 * (PI * i as f32 / ROWS as f32).cos();
        let z = low.z.lerp(high.z, t);
        std::array::from_fn(|j| {
            let (sin, cos) = (j as f32 * TAU / SIDES as f32).sin_cos();
            let y = 0.5 * (profile.z + profile.y + (profile.z - profile.y) * sin);
            Vec3::new(profile.x * cos, y - 0.4, z)
        })
    });
    let normal = |i: usize, j: usize| {
        if i == 0 {
            return Vec3::NEG_Z;
        }
        if i == ROWS {
            return Vec3::Z;
        }
        let around = rings[i][(j + 1) % SIDES] - rings[i][(j + SIDES - 1) % SIDES];
        let span = rings[i + 1][j] - rings[i - 1][j];
        around.cross(span).normalize_or_zero()
    };
    let paint = |at: Vec3| {
        color
            * (0.86
                + 0.14
                    * surface::pigment_edge(
                        at.y + 0.4 - low.y,
                        0.018 * body.build,
                        0.012 * body.build,
                    ))
    };
    let mut emit = |ids: [(usize, usize); 3]| {
        let points = ids.map(|(i, j)| rings[i][j]);
        builder.tri_smooth(points, ids.map(|(i, j)| normal(i, j)), points.map(paint));
    };
    for j in 0..SIDES {
        let k = (j + 1) % SIDES;
        emit([(0, 0), (1, k), (1, j)]);
        for i in 1..ROWS - 1 {
            emit([(i, j), (i, k), (i + 1, k)]);
            emit([(i, j), (i + 1, k), (i + 1, j)]);
        }
        emit([(ROWS - 1, j), (ROWS - 1, k), (ROWS, 0)]);
    }
}

/// Fit the three toe lanes to their finished foot, in its owner's recipe frame.
/// Resolve every root first so one claw never becomes another claw's support.
/// Bare feet and sandals retain their own seat, spread and claw dimensions.
fn fitted_toe_claws(p: &mut Parts, seat: Vec3, spread: f32, inset: f32, tip: Vec3, radius: f32) {
    let roots: Vec<_> = [-1.0, 0.0, 1.0]
        .into_iter()
        .filter_map(|lane| {
            p.satin
                .outer_surface(seat + Vec3::X * (lane * spread), Vec3::Z)
        })
        .map(|at| at - Vec3::Z * inset)
        .collect();
    exposed_claws(p, roots, tip, radius);
}

/// One anatomical claw recipe follows the exposed hand or foot owning its roots.
/// Covered extremities do not call this; each owner supplies its actual local frame.
fn exposed_claws(p: &mut Parts, roots: impl IntoIterator<Item = Vec3>, tip: Vec3, radius: f32) {
    for at in roots {
        p.matte.prism(at, at + tip, radius, 0.0, 4, BONE, 0.0);
    }
}

/// Long loose hair hung from the crown so it can swing on its own.
fn loose_hair(kit: &mut Kit, figure: &Figure, head: Entity) {
    let &Figure {
        look: ref l,
        body,
        fem,
        outfit,
        trim_neck,
        ref shell_shape,
        ref native_plate,
        ref equipped_plate,
        ..
    } = figure;
    // Moving locks share the head's sculpt frame and keep pinned roots.
    if kit.loose_hair {
        let size = if fem { 1.1 } else { 1.14 };
        let face = Affine3A::from_translation(Vec3::Y * 0.08)
            * Affine3A::from_scale(Vec3::splat(size))
            * Affine3A::from_translation(Vec3::Y * -0.08);
        let proportion = storybook_part(Plan::Biped, J::Head);
        let strands = loose_strands(l);
        let models: Vec<_> = strands
            .iter()
            .enumerate()
            .map(|(index, strand)| {
                kit.part(&format!("hair/{index}"), |p| {
                    p.set_transform(Affine3A::from_translation(-CROWN) * face);
                    hanging_lock(p, l, strand);
                })
            })
            .collect();
        let mut support = torso_shape(body, None, trim_neck);
        champions::sculpt(&mut support, figure);
        if let Some(shirt) = &figure.shirt_support {
            support.union(shirt.clone(), 0.0);
        } else if let (Some(bust), Some(share)) = (body.bust, outfit.bodice.support.share()) {
            bust_underbridge(&mut support, &bust, share, 0.0, 0.0);
        }
        for layer in [shell_shape, native_plate, equipped_plate]
            .into_iter()
            .flatten()
        {
            support.union(layer.clone(), 0.0);
        }
        if matches!(
            outfit.torso_ornament,
            Some(TorsoOrnament::HighCollar { .. })
        ) && ornament_parts::CollarCut::resolve(l, outfit)
            == ornament_parts::CollarCut::NapeClear
        {
            support.union(ornament_parts::high_collar_support(body), 0.0);
        }
        let hair_frame = Affine3A::from_translation(-CROWN) * face;
        let curves: Vec<super::deformation::ControlCurve> = strands
            .into_iter()
            .map(|strand| {
                let points = hanging_controls(l, &strand)
                    .into_iter()
                    .map(|(at, radius)| (hair_frame.transform_point3(at), radius * size))
                    .collect();
                super::deformation::ControlCurve {
                    points,
                    attached: strand.attached,
                    support_side: strand.support_side,
                }
            })
            .collect();
        let contacts = super::visual_contact::posed(&kit.rig.visual_contacts, |joint| {
            Some(Affine3A::from_translation(kit.rig.rest[joint as usize]))
        });
        let hair = super::hair_contact::spawn(
            kit.commands,
            kit.meshes,
            head,
            Transform::from_translation(CROWN * proportion),
            proportion,
            &models,
            support,
            Affine3A::from_translation(body.head),
            &curves,
            contacts,
        );
        kit.rig.drapes.push((hair.entity, Drape::Hair));
        kit.rig.hair = Some(hair);
    }
}

/// A worn cloak, fitted to the wearer's shoulders and torso layers.
fn cloak(kit: &mut Kit, figure: &Figure, torso: Entity) {
    let &Figure {
        body,
        outfit,
        ref equipped_plate,
        ..
    } = figure;
    if let Some(cloak) = outfit.cloak {
        let dorsal_gap = super::cloak::DorsalGap::from_rig(&kit.rig);
        let study = figure
            .look
            .equipment
            .outerwear()
            .map(|appearance| appearance.recipe_dyed(figure.look.equipment.finishes.back));
        let cut = study.and_then(|recipe| match recipe.cut {
            super::outfit::outerwear::OuterwearCut::Drape(cut) => Some(cut),
            _ => None,
        });
        if let (Some(style), Some(pattern)) = (figure.look.equipment.outerwear(), cut) {
            if !kit.study_hand_contacts {
                let panel = super::cloak::high_back::Panel::new(
                    body,
                    style,
                    pattern,
                    figure.outerwear_support(),
                    matches!(outfit.head, super::outfit::Headwear::Hood { .. }),
                    dorsal_gap,
                );
                let skin = panel.spawn(
                    kit.commands,
                    kit.library,
                    kit.meshes,
                    torso,
                    kit.ghost,
                    figure.look.equipment.finishes.back,
                );
                kit.rig.drapes.push((skin.pivot, Drape::Cloak));
                kit.rig.high_back = Some(Box::new(skin));
                return;
            }
        }
        let neutral_contacts = if cut.is_some() {
            super::visual_contact::posed(&kit.rig.visual_contacts, |joint| {
                Some(Affine3A::from_scale_rotation_translation(
                    if matches!(joint, J::HandL | J::HandR) {
                        Vec3::splat(body.grip_scale())
                    } else {
                        Vec3::ONE
                    },
                    Quat::IDENTITY,
                    kit.rig.rest[joint as usize],
                ))
            })
        } else {
            Vec::new()
        };
        let neutral_surface = cut.map(|_| {
            std::sync::Arc::new(super::cloak::ContactSurface::new(
                super::visual_contact::posed_triangles(&kit.rig.visual_contacts, |joint| {
                    Some(Affine3A::from_scale_rotation_translation(
                        if matches!(joint, J::HandL | J::HandR) {
                            Vec3::splat(body.grip_scale())
                        } else {
                            Vec3::ONE
                        },
                        Quat::IDENTITY,
                        kit.rig.rest[joint as usize],
                    ))
                }),
            ))
        });
        let neutral_head_surface = cut
            .filter(|cut| cut.shoulder_layer && !kit.rig.cloth_head_contacts.is_empty())
            .map(|_| {
                std::sync::Arc::new(super::cloak::ContactSurface::new(
                    super::visual_contact::posed_triangles(&kit.rig.cloth_head_contacts, |joint| {
                        Some(Affine3A::from_translation(kit.rig.rest[joint as usize]))
                    }),
                ))
            });
        let fitted = |cut: Option<super::outfit::outerwear::DrapeCut>, extra: f32| {
            let mut recipe = super::cloak::Recipe::new_with_dorsal_gap(
                body,
                cloak.exterior,
                cloak.lining,
                cloak.ragged,
                dorsal_gap.filter(|_| cut.is_none()),
            );
            recipe.length = cloak.length;
            recipe.embroidery = cloak.embroidery;
            if let Some(study) = study {
                recipe.satin = study.satin;
                recipe.embroidery = study.embroidered.then_some(study.trim);
            }
            if let Some(cut) = cut {
                recipe.set_cut(cut);
                // An open shoulder wrap reaches the front and sides too, so
                // every retained torso shell participates in fitting.
                if let Some(shell) = &figure.shell_shape {
                    recipe.reserve_body_layer(shell);
                }
                if let Some(plate) = &figure.native_plate {
                    recipe.reserve_body_layer(plate);
                }
            } else if let Some(plate) = &figure.native_plate {
                // A decorative cuirass is a real retained shell too. Its
                // free sheet can be fitted once, keeping the skinned fast path.
                recipe.reserve_static_body_layer(plate);
            }
            if let Some(shirt) = &figure.shirt_support {
                recipe.reserve_body_layer(shirt);
            }
            if let Some(armor) = equipped_plate {
                recipe.reserve_body_layer(armor);
            }
            if outfit.baldric.is_some() {
                recipe.reserve_back_layer(baldric_cloak_reservation(figure.baldric_overlay()));
            }
            if extra > 0.0 {
                recipe.reserve_back_layer(extra);
            }
            if cut.is_some() {
                recipe.set_contacts(neutral_contacts.clone());
                if let Some(surface) = &neutral_surface {
                    recipe.set_contact_surface(surface.clone());
                }
            }
            recipe
        };
        let main = kit.cloak(torso, fitted(cut, 0.0));
        if let Some(cut) = cut.filter(|cut| cut.shoulder_layer) {
            let mantle = super::outfit::outerwear::DrapeCut {
                length: 0.30,
                fullness: 1.60,
                shoulder_layer: false,
                ..cut
            };
            // The exact posed inner-cloak surface supplies layer spacing.
            // Inflating the whole torso again also enlarges its neck capsule
            // and duplicates that clearance at the collar attachment.
            let mut mantle = fitted(Some(mantle), 0.0);
            mantle.layer_over(main);
            if let Some(surface) = &neutral_head_surface {
                mantle.set_head_surface(surface.clone());
            }
            kit.cloak(torso, mantle);
        }
    }
}

#[cfg(test)]
#[path = "bilateral_tests.rs"]
mod bilateral_tests;

#[cfg(test)]
mod retained_layer_tests {
    use super::*;

    #[test]
    fn skeletal_torso_support_encloses_the_emitted_bones() {
        let mut failures = Vec::new();
        for woman in [false, true] {
            for build in 0..=2 {
                let look = Look::with_choice(
                    CreatureModel::Skeleton,
                    42,
                    Some(Variant {
                        woman,
                        build,
                        ..default()
                    }),
                );
                let body = HumanoidBody::resolve(&look);
                let figure = Figure::resolve(body, &look);
                let support = figure.body_support();
                let mut parts = Parts::creature(None);
                dungeon_parts::ribs(&mut parts, &look);
                let points: Vec<_> = parts.matte.surface_triangles().flatten().collect();
                assert!(!points.is_empty());
                let mut outside = 0;
                let mut beyond = 0.0f32;
                for point in points {
                    let distance = support.distance(point);
                    if distance > 0.002 {
                        outside += 1;
                        beyond = beyond.max(distance);
                    }
                }
                if outside != 0 {
                    failures.push((woman, build, outside, beyond));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "actual bones outside torso fit: {failures:?}"
        );
    }

    #[test]
    fn plate_hand_material_preserves_palm_and_finger_geometry() {
        for open in [false, true] {
            for side in [-1.0, 1.0] {
                let mut soft = Parts::default();
                let mut plate = Parts::default();
                if open {
                    open_hand(&mut soft, Vec3::ZERO, side, 1.0, STEEL, false);
                    open_hand_surface(&mut plate.metal, Vec3::ZERO, side, 1.0, STEEL, false);
                } else {
                    fist(&mut soft, Vec3::ZERO, side, 1.0, STEEL);
                    fist_surface(&mut plate.metal, Vec3::ZERO, side, 1.0, STEEL);
                }
                assert!(soft
                    .matte
                    .surface_triangles()
                    .eq(plate.metal.surface_triangles()));
                assert!(plate.matte.is_empty() && soft.metal.is_empty());
            }
        }
    }

    #[test]
    fn plate_hand_material_is_owned_by_handwear_and_survives_warm_swaps() {
        use crate::surface::SurfaceRecipe;
        use tor_protocol::livery::{Livery, Metal, Rgb};
        for (model, wardrobe) in [
            (CreatureModel::Sentinel, Wardrobe::Native),
            (CreatureModel::Human, Wardrobe::Knight),
        ] {
            let mut materials = Assets::<StandardMaterial>::default();
            let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
            let mut meshes = Assets::<Mesh>::default();
            let mut world = World::new();
            world.init_resource::<bevy::transform::StaticTransformOptimizations>();
            for woman in [false, true] {
                for build in 0..3 {
                    let base = Look::preview_adjusted(model, 42, |body| {
                        body.woman = woman;
                        body.build = build;
                    })
                    .dressed(wardrobe);
                    let leather = Rgb::hex(0x804026);
                    let mut draw = |look: &Look, expected: SurfaceRecipe, stale: SurfaceRecipe| {
                        let parent = world.spawn(Transform::default()).id();
                        let mut queue = bevy::ecs::world::CommandQueue::default();
                        let rig = super::super::spawn(
                            &mut Commands::new(&mut queue, &world),
                            &mut library,
                            &mut meshes,
                            parent,
                            look,
                        );
                        queue.apply(&mut world);
                        let handle = |recipe| {
                            library
                                .materials
                                .model_surfaces()
                                .into_iter()
                                .find(|(_, candidate)| *candidate == recipe)
                                .unwrap()
                                .0
                                .clone()
                        };
                        let expected = handle(expected);
                        let stale = handle(stale);
                        let mut handles = Vec::new();
                        for joint in [J::HandL, J::HandR] {
                            let pieces = super::super::test_support::joint_meshes(
                                &world,
                                &rig,
                                &meshes,
                                rig.joint(joint).unwrap(),
                            );
                            assert!(
                                pieces.iter().any(|piece| world
                                    .get::<MeshMaterial3d<StandardMaterial>>(piece.entity)
                                    .unwrap()
                                    .0
                                    == expected),
                                "{joint:?} for {model:?}, {woman}, {build}"
                            );
                            assert!(
                                !pieces.iter().any(|piece| world
                                    .get::<MeshMaterial3d<StandardMaterial>>(piece.entity)
                                    .unwrap()
                                    .0
                                    == stale),
                                "stale material at {joint:?}"
                            );
                            handles.extend(
                                pieces
                                    .iter()
                                    .map(|p| world.get::<Mesh3d>(p.entity).unwrap().0.id()),
                            );
                        }
                        handles.sort();
                        handles
                    };
                    let with_metal = |metal| {
                        base.clone().liveried(Some(Livery {
                            metal: Some(metal),
                            leather: Some(leather),
                            ..default()
                        }))
                    };
                    let steel = with_metal(Metal::PolishedSteel);
                    let bronze = with_metal(Metal::Bronze);
                    let figure = Figure::resolve(HumanoidBody::resolve(&bronze), &bronze);
                    assert_eq!(
                        figure.outfit.hands,
                        Handwear::Plate(insignia::metal(Metal::Bronze))
                    );
                    let a = draw(&steel, SurfaceRecipe::POLISHED_STEEL, SurfaceRecipe::GOLD);
                    let b = draw(&bronze, SurfaceRecipe::GOLD, SurfaceRecipe::POLISHED_STEEL);
                    assert_ne!(a, b);
                    let mut gear = Equipment::default();
                    gear.select("riding-gloves").unwrap();
                    let equipped = bronze.clone().equipped(gear);
                    let figure = Figure::resolve(HumanoidBody::resolve(&equipped), &equipped);
                    assert!(matches!(figure.outfit.hands, Handwear::Soft(_)));
                    assert_eq!(figure.outfit.arms, Arms::Plate);
                    draw(&equipped, SurfaceRecipe::WOOL, SurfaceRecipe::GOLD);
                    assert_eq!(
                        a,
                        draw(&steel, SurfaceRecipe::POLISHED_STEEL, SurfaceRecipe::GOLD)
                    );
                    // The hand-slot's own material, not surrounding plate, selects the dye.
                    let mut soft = bronze.clone();
                    let mut outfit = Outfit::from_wardrobe(wardrobe, &base);
                    outfit.hands = Handwear::Soft(STEEL);
                    soft.outfit = Some(outfit);
                    assert_eq!(
                        Figure::resolve(HumanoidBody::resolve(&soft), &soft)
                            .outfit
                            .hands,
                        Handwear::Soft(insignia::rgb(leather))
                    );
                }
            }
        }
    }

    #[test]
    fn medusa_bronze_bracers_and_boots_own_metal_finish_independent_of_trim_and_leather() {
        use crate::surface::SurfaceRecipe;
        use tor_protocol::livery::{Livery, Metal, Rgb};
        let finish = Livery {
            metal: Some(Metal::PolishedSteel),
            trim: Some(Rgb::hex(0xe68aba)),
            leather: Some(Rgb::hex(0x38633d)),
            ..default()
        };
        let trim = insignia::rgb(finish.trim.unwrap());
        let metal = insignia::metal(finish.metal.unwrap());
        let native = insignia::metal(Metal::Bronze);
        let mut materials = Assets::<StandardMaterial>::default();
        let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
        let mut meshes = Assets::<Mesh>::default();
        let mut world = World::new();
        world.init_resource::<bevy::transform::StaticTransformOptimizations>();
        for build in 0..3 {
            let look = Look::preview_adjusted(CreatureModel::Medusa, 7, |v| {
                v.woman = true;
                v.build = build;
            });
            let figure = Figure::resolve(HumanoidBody::resolve(&look), &look);
            assert_eq!(figure.outfit.cuffs, Some(CuffWear::Metal(native)));
            assert_eq!(figure.boots.unwrap().material, BootMaterial::Plate);
            assert_eq!(figure.boot, native);
            let dyed = look.clone().liveried(Some(finish));
            let figure = Figure::resolve(HumanoidBody::resolve(&dyed), &dyed);
            assert_eq!(figure.outfit.cuffs, Some(CuffWear::Metal(metal)));
            assert_eq!(figure.boot, metal);
            assert_eq!(figure.outfit.details.shoulder_discs, Some(trim));
            assert_eq!(figure.outfit.skirt.unwrap().trim, Some(trim));
            let mut gear = Equipment::default();
            gear.select("riding-gloves").unwrap();
            gear.select("riding-boots").unwrap();
            let independent_leather = Rgb::hex(0x804026);
            let leather = Livery {
                leather: Some(independent_leather),
                ..default()
            };
            gear.finishes.feet = Some(leather);
            gear.finishes.hands = Some(leather);
            let equipped = dyed.clone().equipped(gear);
            let figure = Figure::resolve(HumanoidBody::resolve(&equipped), &equipped);
            assert_eq!(figure.boots.unwrap().material, BootMaterial::Soft);
            assert_eq!(figure.boot, insignia::rgb(independent_leather));
            assert_eq!(
                figure.outfit.hands,
                Handwear::Soft(insignia::rgb(independent_leather))
            );
            // Warm the native, dyed and equipped parts in a single asset
            // library. Material selection must survive removal and reuse.
            let mut draw = |look: &Look, polished: bool, soft_boots: bool| {
                let parent = world.spawn(Transform::default()).id();
                let mut queue = bevy::ecs::world::CommandQueue::default();
                let rig = super::super::spawn(
                    &mut Commands::new(&mut queue, &world),
                    &mut library,
                    &mut meshes,
                    parent,
                    look,
                );
                queue.apply(&mut world);
                let steel = library
                    .materials
                    .model_surfaces()
                    .into_iter()
                    .find(|(_, candidate)| *candidate == SurfaceRecipe::POLISHED_STEEL)
                    .unwrap()
                    .0
                    .clone();
                let native_metal = library.materials.metal();
                let mut handles = Vec::new();
                for joint in [J::ForeL, J::ForeR, J::FootL, J::FootR] {
                    let foot = matches!(joint, J::FootL | J::FootR);
                    let pieces = super::super::test_support::joint_meshes(
                        &world,
                        &rig,
                        &meshes,
                        rig.joint(joint).unwrap(),
                    );
                    let expected = if foot && soft_boots {
                        library.materials.satin()
                    } else if polished {
                        steel.clone()
                    } else {
                        native_metal.clone()
                    };
                    assert!(
                        pieces.iter().any(|piece| world
                            .get::<MeshMaterial3d<StandardMaterial>>(piece.entity)
                            .unwrap()
                            .0
                            == expected),
                        "material owner at {joint:?}, build={build}"
                    );
                    if foot && soft_boots {
                        assert!(!pieces.iter().any(|piece| world
                            .get::<MeshMaterial3d<StandardMaterial>>(piece.entity)
                            .unwrap()
                            .0
                            == steel));
                    }
                    handles.extend(
                        pieces
                            .iter()
                            .map(|piece| world.get::<Mesh3d>(piece.entity).unwrap().0.id()),
                    );
                }
                handles.sort();
                handles
            };
            let first = draw(&look, false, false);
            assert_ne!(first, draw(&dyed, true, false));
            draw(&equipped, true, true);
            assert_eq!(first, draw(&look, false, false));
        }
    }

    #[test]
    fn plate_boot_material_is_owned_by_footwear_not_leg_armor_or_pigment() {
        use crate::creatures::rogue_tests::spawn_one;
        use tor_protocol::livery::{Livery, Metal, Rgb};

        let finish = Livery {
            metal: Some(Metal::Bronze),
            leather: Some(Rgb::hex(0x804026)),
            ..default()
        };
        for (model, wardrobe) in [
            (CreatureModel::Sentinel, Wardrobe::Native),
            (CreatureModel::Human, Wardrobe::Knight),
        ] {
            for woman in [false, true] {
                for build in 0..3 {
                    let look = Look::preview_adjusted(model, 42, |body| {
                        body.woman = woman;
                        body.build = build;
                    })
                    .dressed(wardrobe)
                    .liveried(Some(finish));
                    let figure = Figure::resolve(HumanoidBody::resolve(&look), &look);
                    assert_eq!(figure.boots.unwrap().material, BootMaterial::Plate);
                    assert_eq!(figure.boot, insignia::metal(Metal::Bronze));
                    let (world, rig, library, meshes) = spawn_one(&look);
                    for joint in [J::FootL, J::FootR] {
                        let pieces = super::super::test_support::joint_meshes(
                            &world,
                            &rig,
                            &meshes,
                            rig.joint(joint).unwrap(),
                        );
                        assert!(
                            pieces.iter().any(|piece| world
                                .get::<MeshMaterial3d<StandardMaterial>>(piece.entity)
                                .unwrap()
                                .0
                                == *library.materials.gold()),
                            "authored bronze boot upper"
                        );
                        assert!(
                            !pieces.iter().any(|piece| world
                                .get::<MeshMaterial3d<StandardMaterial>>(piece.entity)
                                .unwrap()
                                .0
                                == library.materials.satin()),
                            "plate upper is not satin leather"
                        );
                    }
                    let pieces = super::super::test_support::joint_meshes(
                        &world,
                        &rig,
                        &meshes,
                        rig.joint(J::ShinL).unwrap(),
                    );
                    assert!(
                        pieces.iter().any(|piece| {
                            world
                                .get::<MeshMaterial3d<StandardMaterial>>(piece.entity)
                                .unwrap()
                                .0
                                == *library.materials.gold()
                                && piece
                                    .mesh
                                    .attribute(Mesh::ATTRIBUTE_POSITION)
                                    .unwrap()
                                    .as_float3()
                                    .unwrap()
                                    .iter()
                                    .any(|p| p[1] < -0.30)
                        }),
                        "plate shaft owns metal below the knee cop"
                    );
                    let mut equipment = Equipment::default();
                    equipment.select("riding-boots").unwrap();
                    let equipped = look.clone().equipped(equipment);
                    let figure = Figure::resolve(HumanoidBody::resolve(&equipped), &equipped);
                    assert_eq!(figure.outfit.legs, Legs::Plate);
                    assert_eq!(figure.boots.unwrap().material, BootMaterial::Soft);
                    let (world, rig, library, meshes) = spawn_one(&equipped);
                    let pieces = super::super::test_support::joint_meshes(
                        &world,
                        &rig,
                        &meshes,
                        rig.joint(J::FootL).unwrap(),
                    );
                    assert!(
                        pieces.iter().any(|piece| world
                            .get::<MeshMaterial3d<StandardMaterial>>(piece.entity)
                            .unwrap()
                            .0
                            == library.materials.satin()),
                        "equipped soft boot replaces native upper"
                    );
                    // A soft footwear recipe with the same original pigment
                    // remains soft even under plate leggings.
                    let mut soft = look.clone();
                    let mut outfit = Outfit::from_wardrobe(wardrobe, &look);
                    let Feet::Boots(ref mut boots) = outfit.feet else {
                        panic!("booted knight")
                    };
                    boots.material = BootMaterial::Soft;
                    soft.outfit = Some(outfit);
                    let figure = Figure::resolve(HumanoidBody::resolve(&soft), &soft);
                    assert_eq!(figure.boot, insignia::rgb(finish.leather.unwrap()));
                }
            }
        }
    }

    #[test]
    fn native_armored_foot_recipe_remains_independent_of_warm_armor_and_robe_swaps() {
        use tor_protocol::livery::{Livery, Metal, Rgb};

        for model in [CreatureModel::DarkAngel, CreatureModel::HornedReaper] {
            for (woman, build) in [(true, 0), (false, 2)] {
                let mut materials = Assets::<StandardMaterial>::default();
                let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
                let mut meshes = Assets::<Mesh>::default();
                let mut world = World::new();
                world.init_resource::<bevy::transform::StaticTransformOptimizations>();
                let base = Look::preview_adjusted(model, 42, |body| {
                    body.woman = woman;
                    body.build = build;
                });
                let mut draw = |look: &Look| {
                    let parent = world.spawn(Transform::default()).id();
                    let mut queue = bevy::ecs::world::CommandQueue::default();
                    let rig = super::super::spawn(
                        &mut Commands::new(&mut queue, &world),
                        &mut library,
                        &mut meshes,
                        parent,
                        look,
                    );
                    queue.apply(&mut world);
                    let mut feet = Vec::new();
                    let mut shin_vertices = 0;
                    for (foot, shin) in [(J::FootL, J::ShinL), (J::FootR, J::ShinR)] {
                        let mut handles: Vec<_> = super::super::test_support::joint_meshes(
                            &world, &rig, &meshes, rig.joint(foot).unwrap(),
                        )
                        .iter()
                        .map(|piece| world.get::<Mesh3d>(piece.entity).unwrap().0.id())
                        .collect();
                        handles.sort();
                        feet.push(handles);
                        shin_vertices += super::super::test_support::joint_meshes(
                            &world, &rig, &meshes, rig.joint(shin).unwrap(),
                        )
                        .iter()
                        .map(|piece| piece.mesh.count_vertices())
                        .sum::<usize>();
                    }
                    (feet, shin_vertices)
                };
                let (native, native_shin) = draw(&base);
                let mut equipment = Equipment::default();
                equipment.select("plate-mail").unwrap();
                let (plate, _) = draw(&base.clone().equipped(equipment));
                assert_eq!(native, plate, "{model:?}: body armor does not own feet");
                // Same underlying foot recipe and pigment, but ordinary
                // feet must not retrieve the species' armored sabaton.
                let mut generic = base.clone().dressed(Wardrobe::Commoner);
                let native_figure = Figure::resolve(HumanoidBody::resolve(&base), &base);
                generic.outfit = Some(native_figure.outfit);
                let generic_figure = Figure::resolve(HumanoidBody::resolve(&generic), &generic);
                assert_eq!(native_figure.boot, generic_figure.boot);
                assert_eq!(native_figure.boots, generic_figure.boots);
                assert_eq!(native_figure.shoes, generic_figure.shoes);
                assert!(reaper::boots(&native_figure));
                assert!(!reaper::boots(&generic_figure));
                let (ordinary, _) = draw(&generic);
                assert_ne!(native, ordinary, "{model:?}: distinct geometry must own a distinct key");
                assert_eq!(draw(&base).0, native);
                assert_eq!(draw(&generic).0, ordinary);
                let mut equipment = Equipment::default();
                equipment.select("plate-mail").unwrap();
                equipment.select("riding-boots").unwrap();
                let (equipped, _) = draw(&base.clone().equipped(equipment));
                assert_ne!(native, equipped, "{model:?}: actual footwear replaces native sabaton");
                let mut equipment = Equipment::default();
                equipment.select("robe").unwrap();
                let (robe, robe_shin) = draw(&base.clone().equipped(equipment));
                assert_eq!(native, robe, "{model:?}: robe preserves independent foot");
                assert!(robe_shin < native_shin, "{model:?}: decorative greave yields to robe");
                let (restored, restored_shin) = draw(&base);
                assert_eq!((native.clone(), native_shin), (restored, restored_shin));
                let recolored = base.clone().liveried(Some(Livery {
                    metal: Some(Metal::PolishedSteel),
                    trim: Some(Rgb::hex(0x1664a8)),
                    ..default()
                }));
                let (dyed, _) = draw(&recolored);
                assert_ne!(native, dyed, "{model:?}: changed regalia finish owns a new foot mesh");
                assert_eq!(draw(&base).0, native);
            }
        }
    }

    #[test]
    fn plate_boot_material_survives_metal_only_changes_in_a_warm_cache() {
        use crate::surface::SurfaceRecipe;
        use tor_protocol::livery::{Livery, Metal, Rgb};

        let mut materials = Assets::<StandardMaterial>::default();
        let mut library = PropLibrary::new(crate::props::PropMaterials::new(&mut materials));
        let mut meshes = Assets::<Mesh>::default();
        let mut world = World::new();
        world.init_resource::<bevy::transform::StaticTransformOptimizations>();
        let base = Look::preview_adjusted(CreatureModel::Sentinel, 42, |body| {
            body.woman = true;
            body.build = 1;
        });
        let mut draw = |finish: Metal, recipe: SurfaceRecipe, other: SurfaceRecipe| {
            let look = base.clone().liveried(Some(Livery {
                metal: Some(finish),
                leather: Some(Rgb::hex(0x804026)),
                ..default()
            }));
            let parent = world.spawn(Transform::default()).id();
            let mut queue = bevy::ecs::world::CommandQueue::default();
            let rig = super::super::spawn(
                &mut Commands::new(&mut queue, &world),
                &mut library,
                &mut meshes,
                parent,
                &look,
            );
            queue.apply(&mut world);
            let handle = |recipe| {
                library
                    .materials
                    .model_surfaces()
                    .into_iter()
                    .find(|(_, candidate)| *candidate == recipe)
                    .unwrap()
                    .0
                    .clone()
            };
            let expected = handle(recipe);
            let stale = handle(other);
            for joint in [J::FootL, J::FootR, J::ShinL, J::ShinR] {
                let pieces = super::super::test_support::joint_meshes(
                    &world,
                    &rig,
                    &meshes,
                    rig.joint(joint).unwrap(),
                );
                let bounds_required = matches!(joint, J::ShinL | J::ShinR);
                assert!(
                    pieces.iter().any(|piece| {
                        world
                            .get::<MeshMaterial3d<StandardMaterial>>(piece.entity)
                            .unwrap()
                            .0
                            == expected
                            && (!bounds_required
                                || piece
                                    .mesh
                                    .attribute(Mesh::ATTRIBUTE_POSITION)
                                    .unwrap()
                                    .as_float3()
                                    .unwrap()
                                    .iter()
                                    .any(|p| p[1] < -0.30))
                    }),
                    "{joint:?} must have the current plate finish"
                );
                assert!(
                    !pieces.iter().any(|piece| {
                        world
                            .get::<MeshMaterial3d<StandardMaterial>>(piece.entity)
                            .unwrap()
                            .0
                            == stale
                    }),
                    "{joint:?} retained a previous plate finish"
                );
            }
            let mut foot_handles: Vec<_> = super::super::test_support::joint_meshes(
                &world,
                &rig,
                &meshes,
                rig.joint(J::FootL).unwrap(),
            )
            .iter()
            .map(|piece| world.get::<Mesh3d>(piece.entity).unwrap().0.id())
            .collect();
            foot_handles.sort();
            foot_handles
        };
        let steel = draw(
            Metal::PolishedSteel,
            SurfaceRecipe::POLISHED_STEEL,
            SurfaceRecipe::GOLD,
        );
        let bronze = draw(
            Metal::Bronze,
            SurfaceRecipe::GOLD,
            SurfaceRecipe::POLISHED_STEEL,
        );
        assert_ne!(steel, bronze);
        assert_eq!(
            steel,
            draw(
                Metal::PolishedSteel,
                SurfaceRecipe::POLISHED_STEEL,
                SurfaceRecipe::GOLD
            )
        );
    }

    #[test]
    fn female_livery_knee_has_a_closed_faceted_edge_and_uses_trim_in_its_cache_key() {
        use tor_protocol::livery::Livery;
        let mut parts = Parts::default();
        heraldic_knee(&mut parts.metal, STEEL, GILT);
        let mut edges = std::collections::HashMap::new();
        for [a, b, c] in parts.metal.surface_triangles() {
            assert!((b - a).cross(c - a).length_squared() > 1e-10);
            for (x, y) in [(a, b), (b, c), (c, a)] {
                let mut pair = [
                    x.to_array().map(f32::to_bits),
                    y.to_array().map(f32::to_bits),
                ];
                pair.sort();
                *edges.entry(pair).or_insert(0) += 1;
            }
        }
        assert_eq!(edges.len(), 72);
        assert!(edges.values().all(|n| *n == 2));
        let first = Livery::CRIMSON;
        let next = Livery {
            trim: Livery::ROYAL.trim,
            ..first
        };
        assert_ne!(
            insignia::for_part(first, "shinl"),
            insignia::for_part(next, "shinl")
        );
        assert_eq!(
            insignia::for_part(first, "legl"),
            insignia::for_part(next, "legl")
        );
    }

    #[test]
    fn female_livery_sews_the_pointed_tabard_and_split_tails_to_one_skirt() {
        use crate::creatures::rogue_tests::{points_under, spawn_one};
        use tor_protocol::livery::Livery;
        let guard = Look::preview_adjusted(CreatureModel::Sentinel, 42, |body| body.woman = true);
        let fit = |look: &Look| Figure::resolve(HumanoidBody::resolve(look), look);
        let plain = fit(&guard).outfit.skirt.unwrap();
        let only_mark = guard.clone().liveried(Some(Livery {
            emblem: Livery::ROYAL.emblem,
            ..default()
        }));
        assert_eq!(fit(&only_mark).outfit.skirt.unwrap(), plain);

        let look = guard.liveried(Some(Livery::CRIMSON));
        let figure = fit(&look);
        let skirt = figure.outfit.skirt.unwrap();
        assert!(skirt.cutaway && skirt.split > 0.1 && skirt.length > plain.length);
        assert!(figure.skirt_carries_tabard());
        let (world, rig, _, meshes) = spawn_one(&look);
        assert_eq!(rig.skirt_layers.len(), 1);
        let points = points_under(&world, &meshes, rig.skirt_layers[0]);
        let scale = storybook_part(Plan::Biped, J::Hips);
        let tip = Vec3::new(0., -0.35, 0.233) * scale;
        assert!(points.iter().any(|p| p.distance(tip) < 0.001));
        assert!(points.iter().any(|p| p.z < 0.0 && p.y < -0.42 * scale.y));
        for side in [-1., 1.] {
            let corner = Vec3::new(side * 0.094 * figure.body.profile.hips, -0.286, 0.233) * scale;
            assert!(points.iter().any(|p| p.distance(corner) < 0.001));
        }
    }

    #[test]
    fn sentinel_tabard_hem_shares_the_skirt_on_both_sides() {
        use crate::creatures::rogue_tests::{points_under, spawn_one};
        for woman in [false, true] {
            let look =
                Look::preview_adjusted(CreatureModel::Sentinel, 42, |body| body.woman = woman);
            let (world, rig, _, meshes) = spawn_one(&look);
            let points = points_under(&world, &meshes, rig.skirt_layers[0]);
            for side in [-1.0, 1.0] {
                assert!(points
                    .iter()
                    .any(|p| p.y < -0.31 * storybook_part(Plan::Biped, J::Hips).y
                        && p.z * side > 0.1));
            }
        }
    }

    #[test]
    fn tassets_and_tunics_stay_seated_in_the_belt_through_motion() {
        use crate::creatures::rogue_tests::{animate_look, points_under};
        use crate::creatures::Wardrobe;
        for (armor, wardrobe, action, woman) in [
            ("ring-mail", Wardrobe::Adventurer, Move::Heavy, true),
            ("leather", Wardrobe::Adventurer, Move::Heavy, true),
            ("", Wardrobe::Commoner, Move::Jump, true),
            ("", Wardrobe::Commoner, Move::Jump, false),
        ] {
            let mut look = Look::preview_adjusted(CreatureModel::Human, 42, |body| {
                body.woman = woman;
                body.hair = 1;
            })
            .dressed(wardrobe);
            if !armor.is_empty() {
                look.equipment.select(armor).unwrap();
            }
            let body = HumanoidBody::resolve(&look);
            let figure = Figure::resolve(body, &look);
            let scale = storybook_part(Plan::Biped, J::Hips);
            let (mut app, root) = animate_look(look, 6, |_| Vec3::ZERO);
            let (panel, torso) = {
                let rig = app.world().get::<Rig>(root).unwrap();
                (rig.skirt_layers[0], rig.joint(J::Torso).unwrap())
            };
            let sample = |app: &App| {
                let world = app.world();
                let at = world.get::<Transform>(panel).unwrap().compute_affine();
                let torso_frame = world.get::<Transform>(torso).unwrap().compute_affine();
                let points = points_under(world, world.resource::<Assets<Mesh>>(), panel);
                (
                    points
                        .into_iter()
                        .map(|v| at.transform_point3(v))
                        .collect::<Vec<_>>(),
                    torso_frame,
                )
            };
            let (neutral, _) = sample(&app);
            // The belt is curved in the posed frame. Find the actual upper
            // edge in several front sectors, not the global rear/side apex.
            let sectors: Vec<_> = (-2..=2)
                .map(|sector| {
                    neutral
                        .iter()
                        .enumerate()
                        .filter(|(_, p)| (p.x.atan2(p.z) - sector as f32 * 0.24).abs() < 0.115)
                        .max_by(|(_, a), (_, b)| a.y.total_cmp(&b.y))
                        .map(|(i, _)| i)
                        .expect("actual emitted front waist edge in each sector")
                })
                .collect();
            for phase in [None, Some(0.57)] {
                if let Some(phase) = phase {
                    app.world_mut().get_mut::<Anim>(root).unwrap().action = Some((action, phase));
                    app.update();
                }
                let (points, torso_frame) = sample(&app);
                let mut seated = 0;
                for &i in &sectors {
                    let v =
                        (torso_frame.inverse().transform_point3(points[i]) + body.torso) / scale;
                    let angle = v.x.atan2(v.z);
                    let radius = waist_parts::point(body, &figure.waist_support, v.y, angle, 0.007)
                        .xz()
                        .length();
                    if (BELT_BOTTOM_Y + 0.002..BELT_TOP_Y - 0.002).contains(&v.y)
                        && ((radius - 0.018)..(radius + 0.001)).contains(&v.xz().length())
                    {
                        seated += 1;
                    }
                }
                assert!(seated == sectors.len(),
                    "{wardrobe:?} {armor} upper mesh is detached from its actual fitted belt at {phase:?}: {seated}/{} points seat", sectors.len());
            }
        }
    }

    #[test]
    fn native_fairy_layered_skirt_remains_sewn_into_belt_during_flight() {
        use crate::creatures::rogue_tests::{animate_look, points_under};
        let mut misses = Vec::new();
        for woman in [true, false] {
            for build in 0..3 {
                let look = Look::preview_adjusted(CreatureModel::Fairy, 42, |body| {
                    body.woman = woman;
                    body.build = build;
                });
                let body = HumanoidBody::resolve(&look);
                let figure = Figure::resolve(body, &look);
                assert!(figure.fitted_belt_skirt());
                assert!(
                    !figure.belted_tunic(),
                    "layered skirt retains its seat coverage"
                );
                let scale = storybook_part(Plan::Biped, J::Hips);
                let (mut app, root) = animate_look(look.clone(), 6, |_| Vec3::ZERO);
                let (layers, torso) = {
                    let rig = app.world().get::<Rig>(root).unwrap();
                    (rig.skirt_layers.clone(), rig.joint(J::Torso).unwrap())
                };
                assert_eq!(layers.len(), 2, "native leaf skirt and lining");
                let sample = |app: &App, panel: Entity| {
                    let world = app.world();
                    let to_hips = world.get::<Transform>(panel).unwrap().compute_affine();
                    let to_torso = world
                        .get::<Transform>(torso)
                        .unwrap()
                        .compute_affine()
                        .inverse();
                    points_under(world, world.resource::<Assets<Mesh>>(), panel)
                        .into_iter()
                        .map(|v| {
                            (to_torso.transform_point3(to_hips.transform_point3(v)) + body.torso)
                                / scale
                        })
                        .collect::<Vec<_>>()
                };
                // Use the actual emitted upper rows, on all sides, not the
                // nominal waist radius or a proxy for the moving garment.
                let sectors: Vec<Vec<usize>> = layers
                    .iter()
                    .map(|&panel| {
                        let neutral = sample(&app, panel);
                        (0..8)
                            .map(|i| {
                                let angle = i as f32 * TAU / 8.0;
                                let out = Vec3::new(angle.sin(), 0., angle.cos());
                                neutral
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, v)| {
                                        v.with_y(0.).normalize_or_zero().dot(out) > 0.991
                                    })
                                    .max_by(|(_, a), (_, b)| a.y.total_cmp(&b.y))
                                    .map(|(i, _)| i)
                                    .expect("upper seam sector")
                            })
                            .collect()
                    })
                    .collect();
                for (phase, airborne) in [("rest", false), ("flight", true), ("land", false)] {
                    {
                        let mut anim = app.world_mut().get_mut::<Anim>(root).unwrap();
                        anim.set_flight(airborne, false);
                    }
                    for frame in 0..12 {
                        app.world_mut()
                            .get_mut::<Transform>(root)
                            .unwrap()
                            .translation =
                            Vec3::new(frame as f32 * 0.015, if airborne { 0.25 } else { 0. }, 0.);
                        app.update();
                    }
                    for (layer, &panel) in layers.iter().enumerate() {
                        let points = sample(&app, panel);
                        let retained = sectors[layer]
                            .iter()
                            .filter(|&&i| {
                                let v = points[i];
                                let edge = waist_parts::point(
                                    body,
                                    &figure.waist_support,
                                    v.y,
                                    v.x.atan2(v.z),
                                    0.007,
                                )
                                .xz()
                                .length();
                                (BELT_BOTTOM_Y + 0.001..BELT_TOP_Y - 0.001).contains(&v.y)
                                    && (edge - 0.024..edge + 0.002).contains(&v.xz().length())
                            })
                            .count();
                        if retained != 8 {
                            misses.push((woman, build, phase, layer, retained));
                        }
                    }
                }
            }
        }
        assert!(
            misses.is_empty(),
            "layer seams outside fitted belt: {misses:?}"
        );
    }

    #[test]
    fn native_commoner_wrap_support_preserves_both_tail_panels() {
        for woman in [false, true] {
            for build in 0..3 {
                for plate in [false, true] {
                    let mut look = Look::with_choice(
                        CreatureModel::Human,
                        22,
                        Some(Variant {
                            woman,
                            build,
                            hair: 0,
                            bust_lean: 1,
                            ..default()
                        }),
                    )
                    .dressed(crate::creatures::Wardrobe::Commoner);
                    if plate {
                        look.equipment.select("plate-mail").unwrap();
                    }
                    look.equipment.select("mummy-wrapping").unwrap();
                    let body = HumanoidBody::resolve(&look);
                    let figure = Figure::resolve(body, &look);
                    let support = figure.outerwear_support();
                    let scale = storybook_part(Plan::Biped, J::Torso);
                    let mut upper = Parts::default();
                    upper.set_transform(Affine3A::from_scale_rotation_translation(
                        scale,
                        Quat::IDENTITY,
                        body.torso,
                    ));
                    equipment_outerwear::emit_torso(
                        &mut upper,
                        crate::creatures::outfit::outerwear::OuterwearAppearance::MummyWrapping,
                        body,
                        &support,
                    );
                    upper.set_transform(Affine3A::IDENTITY);
                    let mut lower = Parts::default();
                    equipment_outerwear::emit_lower(
                        &mut lower,
                        crate::creatures::outfit::outerwear::OuterwearAppearance::MummyWrapping,
                        body,
                        Vec2::splat(0.2),
                        &[],
                        &support,
                    );
                    assert_eq!(
                        lower.matte.surface_triangles().count(),
                        2 * 29 * 20 * 4,
                        "native default tail lost: woman={woman} build={build} plate={plate}"
                    );
                    for tri in lower.matte.surface_triangles() {
                        assert!((tri[1]-tri[0]).cross(tri[2]-tri[0]).length() > 1e-10,
                            "root fitting must not collapse adjacent columns: woman={woman} build={build} plate={plate}");
                    }
                    for center in [-0.10, 0.075] {
                        let x = center * body.build;
                        let root_y = body.torso.y
                            + (0.086 - 0.075 * (x / scale.x) / (0.23 * body.build)) * scale.y;
                        let contacts = (0..=15)
                            .filter(|row| {
                                let ray = Vec3::new(x, root_y - *row as f32 * 0.001, 0.0);
                                match (
                                    upper.matte.outer_surface(ray, Vec3::Z),
                                    lower.matte.outer_surface(ray, Vec3::Z),
                                ) {
                                    (Some(a), Some(b)) => (a.z - b.z).abs() <= 0.004,
                                    _ => false,
                                }
                            })
                            .count();
                        assert!(contacts >= 5,
                            "native tail must contact actual emitted wraps: woman={woman} build={build} plate={plate} center={center} contacts={contacts}");
                    }
                    assert!(
                        (lower.matte.bounds().0.y - (0.045 - 0.39 - 0.025)).abs() < 0.0001,
                        "native fitted root must retain the authored hem"
                    );
                }
            }
        }
    }

    #[test]
    fn cloak_reuses_visible_harnesses_and_keeps_straps_on_plain_bodices() {
        for model in [CreatureModel::Troll, CreatureModel::Hobgoblin] {
            let mut look = Look::of(model, 17);
            look.equipment.select("opera-cloak").unwrap();
            let mut figure = Figure::resolve(HumanoidBody::resolve(&look), &look);
            assert!(figure.has_cloak_harness(), "{model:?}");
            figure.outfit.baldric = None;
            figure.outfit.torso_ornament = None;
            figure.outfit.bodice.straps = Straps::Shoulders;
            assert!(!figure.has_cloak_harness());
        }
    }

    #[test]
    fn production_apron_support_excludes_experimental_layers() {
        for woman in [false, true] {
            let mut look = Look::with_choice(
                CreatureModel::Human,
                17,
                Some(Variant { woman, ..default() }),
            );
            let body = HumanoidBody::resolve(&look);
            let bare = Figure::resolve(body, &look).outerwear_support();
            look.equipment.select("apron").unwrap();
            let figure = Figure::resolve(body, &look);
            assert!(figure.baldric.get().is_none());
            let torso = figure.outerwear_support();
            let lower = figure.outerwear_support();
            assert!(
                figure.baldric.get().is_none(),
                "unchanged apron support must not force native refitting"
            );
            for y in [0.1, 0.26, 0.4, 0.5] {
                for x in [-0.2, -0.1, 0.0, 0.1, 0.2] {
                    for z in [-0.2, 0.0, 0.2] {
                        let p = Vec3::new(x, y, z);
                        assert_eq!(bare.distance(p), torso.distance(p));
                        assert_eq!(bare.distance(p), lower.distance(p));
                    }
                }
            }
            let retained = figure.baldric().unwrap() as *const _;
            assert_eq!(retained, figure.baldric().unwrap() as *const _);
        }
    }

    #[test]
    fn equipped_shirt_remains_under_retained_baldric() {
        for woman in [false, true] {
            for shirt in outfit::shirts::ShirtAppearance::ALL {
                let mut look = Look::with_choice(
                    CreatureModel::Human,
                    7,
                    Some(Variant { woman, ..default() }),
                );
                // Isolate a supported composition with no armor hiding the shirt.
                let mut outfit = Outfit::base(&look);
                outfit.baldric = Outfit::native(&look).baldric;
                look.outfit = Some(outfit);
                look.equipment.shirt = Some(shirt);
                let body = HumanoidBody::resolve(&look);
                let figure = Figure::resolve(body, &look);
                let cloth = figure.shirt_shape.as_ref().expect("equipped shirt fixture");
                let native = figure
                    .native_plate
                    .as_ref()
                    .or(figure.shell_shape.as_ref())
                    .unwrap_or(cloth);
                let mut expected_support = torso_layer_support(cloth, native);
                if let Some(armor) = &figure.equipped_plate {
                    expected_support.union(armor.clone(), 0.0);
                }
                let expected = super::super::fitting::FittedBaldric::resolve(
                    &expected_support,
                    body,
                    figure.outfit.baldric.expect("native human baldric"),
                    if figure.native_plate.is_some() {
                        EMBLEM_FIELD_OFFSET
                    } else {
                        0.0
                    },
                );
                let actual = figure.baldric().expect("resolved native baldric");
                let mut bare_look = look.clone();
                bare_look.equipment.shirt = None;
                let bare = Figure::resolve(body, &bare_look);
                let origin = Vec3::new(0.0, 0.26, 0.0);
                let covered = super::super::fitting::surface_ray_hit(
                    &actual.support,
                    origin,
                    Vec3::Z,
                    0.0,
                    0.5,
                )
                .unwrap();
                let uncovered = super::super::fitting::surface_ray_hit(
                    &bare.baldric().unwrap().support,
                    origin,
                    Vec3::Z,
                    0.0,
                    0.5,
                )
                .unwrap();
                assert!(
                    covered.z > uncovered.z + 0.001,
                    "fixture must expose missing shirt support"
                );
                for x in [-0.02, 0.0, 0.02] {
                    let p = Vec3::new(x, 0.26, 0.17);
                    assert!(
                        (actual.support.distance(p) - expected.support.distance(p)).abs() < 1e-6,
                        "resolved attachment must preserve equipped shirt support"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "necklace_layers_tests.rs"]
mod necklace_layers_tests;

#[cfg(test)]
#[path = "torso_foundation_tests.rs"]
mod torso_foundation_tests;

#[cfg(test)]
#[path = "stitch_attachment_tests.rs"]
mod stitch_attachment_tests;

#[cfg(test)]
#[path = "native_hardware_tests.rs"]
mod native_hardware_tests;

#[cfg(test)]
#[test]
fn apron_hides_the_bib_covered_baldric_buckle_but_preserves_the_ribbon() {
    for (build, bust) in [(1, 3), (2, 2)] {
        let look = Look::with_choice(
            CreatureModel::Human,
            7,
            Some(Variant {
                woman: true,
                build,
                figure: 1,
                bust,
                ..default()
            }),
        )
        .dressed(crate::creatures::Wardrobe::Rogue);

        let render = |apron: bool, buckle: bool| {
            let mut look = look.clone();
            if apron {
                look.equipment.select("apron").unwrap();
            }
            look.outfit
                .as_mut()
                .unwrap()
                .baldric
                .as_mut()
                .unwrap()
                .buckle = buckle;
            let body = HumanoidBody::resolve(&look);
            let mut parts = Parts::default();
            torso_parts(&mut parts, &Figure::resolve(body, &look));
            (
                parts.metal.surface_triangles().collect::<Vec<_>>(),
                parts.satin.surface_triangles().collect::<Vec<_>>(),
            )
        };
        let (bare_metal, bare_ribbon) = render(false, true);
        let (bare_without_buckle, _) = render(false, false);
        assert!(bare_metal.len() > bare_without_buckle.len());
        let (apron_metal, apron_ribbon) = render(true, true);
        let (apron_without_buckle, expected_ribbon) = render(true, false);
        assert_eq!(apron_ribbon, expected_ribbon);
        assert_eq!(apron_ribbon, bare_ribbon);
        assert_eq!(
            apron_metal.len(),
            apron_without_buckle.len(),
            "isolated buckle shows through the apron bib"
        );
    }
}

#[cfg(test)]
#[test]
fn fitted_neck_drapes_clear_their_actual_wearer_support() {
    let mut contacts = 0;
    for model in [
        CreatureModel::Orc,
        CreatureModel::Scout,
        CreatureModel::RedMage,
        CreatureModel::Human,
    ] {
        for (woman, build) in [(true, 0), (true, 1), (true, 2), (false, 1)] {
            let look = Look::with_choice(
                model,
                match model {
                    CreatureModel::Orc => 42,
                    CreatureModel::RedMage => 22,
                    _ => 18,
                },
                Some(Variant {
                    woman,
                    build,
                    bust: 3,
                    ..default()
                }),
            );
            let figure = Figure::resolve(HumanoidBody::resolve(&look), &look);
            let body = figure.body;
            let neckline = NecklineCut::resolve(figure.outfit.bodice.cut, body);
            let drape = figure.outfit.neck_drape.unwrap();
            let open = woman && neckline.is_some();
            let inset = if open { OPEN_COWL_INSET } else { 0 };
            let support = figure.outerwear_support();
            let original =
                neck_drape_surface(drape, neckline, body.build, u64::from(look.v.pattern));
            let fitted = neck_drape_surface(drape, neckline, body.build, u64::from(look.v.pattern))
                .fit_sloping_contact(&support, NECK_DRAPE_ORIGIN, inset);
            let mut before = f32::INFINITY;
            let mut after = f32::INFINITY;
            let mut max_lift = 0.0f32;
            for row in 0..=original.rows() {
                for col in inset..=64 - inset {
                    let t = row as f32 / original.rows() as f32;
                    let a = col as f32 * TAU / 64.0;
                    let p = original.point(t, a, true);
                    let q = fitted.point(t, a, true);
                    before = before.min(support.distance(p + NECK_DRAPE_ORIGIN));
                    after = after.min(support.distance(q + NECK_DRAPE_ORIGIN));
                    assert!(q.y >= p.y, "the collar never sinks farther into its wearer");
                    let radial = p.with_y(0.0).normalize_or_zero();
                    assert!(
                        (q - p).with_y(0.0).cross(radial).length() < 1e-5,
                        "a fit preserves the open collar angle"
                    );
                    let original_thickness = original.point(t, a, false) - p;
                    let fitted_thickness = fitted.point(t, a, false) - q;
                    assert!(
                        original_thickness.distance(fitted_thickness) < 1e-6,
                        "the two sides of the cloth share the displacement"
                    );
                    max_lift = max_lift.max(p.distance(q));
                }
            }
            eprintln!(
                "{model:?} woman={woman} build={build}: {before:.4} -> {after:.4}; max lift {max_lift:.4}"
            );
            if before < -0.002 {
                contacts += 1;
            }
            assert!(
                after >= -0.002,
                "retained collar penetration {model:?} {woman} {build}: {before} -> {after}"
            );
            assert!(max_lift <= 0.065, "the drape must not balloon: {max_lift}");
            // The rendered triangle chords must clear the support as well
            // as their fitted vertices, including the exposed edge caps.
            let mut emitted = Builder::default();
            if open {
                open_cowl(&mut emitted, fitted, Vec3::ONE);
            } else {
                draped_cloth(&mut emitted, fitted, Vec3::ONE, None);
            }
            let mut min_face = f32::INFINITY;
            for [a, b, c] in emitted.surface_triangles() {
                for p in [
                    (a + b + c) / 3.0,
                    (a + b) * 0.5,
                    (a + c) * 0.5,
                    (b + c) * 0.5,
                ] {
                    min_face = min_face.min(support.distance(p + NECK_DRAPE_ORIGIN));
                }
            }
            eprintln!("emitted drape face clearance {model:?} {woman} {build}: {min_face}");
            assert!(
                min_face >= -0.002,
                "emitted collar chords must clear the support: {min_face}"
            );
        }
    }
    assert!(
        contacts > 0,
        "exercise actual authored collar intersections"
    );
}

#[cfg(test)]
#[test]
fn neck_drapes_frame_the_open_throat_across_builds() {
    for model in [
        CreatureModel::Scout,
        CreatureModel::Mage,
        CreatureModel::Human,
    ] {
        for build in 0..3 {
            let look = Look::with_choice(
                model,
                18,
                Some(Variant {
                    woman: true,
                    build,
                    hair: 2,
                    ..default()
                }),
            );
            let mut figure = Figure::resolve(HumanoidBody::resolve(&look), &look);
            let mut dressed = Parts::default();
            torso_parts(&mut dressed, &figure);
            figure.outfit.neck_drape.take().unwrap();
            let mut bare = Parts::default();
            torso_parts(&mut bare, &figure);
            for x in [-0.025, 0.0, 0.025] {
                let from = Vec3::new(x, 0.49, 0.3);
                assert_eq!(
                    dressed.matte.inner_surface(from, -Vec3::Z),
                    bare.matte.inner_surface(from, -Vec3::Z),
                    "{model:?} build {build} x {x}"
                );
            }
        }
    }
}

#[cfg(test)]
#[test]
fn native_caster_cowl_joins_the_open_neckline_without_closing_it() {
    let look = Look::with_choice(
        CreatureModel::RedMage,
        22,
        Some(Variant {
            woman: true,
            build: 2,
            hair: 2,
            figure: 1,
            bust: 3,
            ..default()
        }),
    );
    let mut figure = Figure::resolve(HumanoidBody::resolve(&look), &look);
    let mut dressed = Parts::default();
    torso_parts(&mut dressed, &figure);
    figure.outfit.neck_drape = None;
    let mut without_cowl = Parts::default();
    torso_parts(&mut without_cowl, &figure);

    // Torso-local rays through the inner shoulder notches in the front
    // review, mirrored across the sternum. Compare emitted surfaces, not a
    // pixel color or a fit formula. The cowl must sit ahead of the old hit.
    for side in [-1.0, 1.0] {
        let origin = Vec3::new(0.11369 * side, 0.53944, 0.15);
        let direction = Vec3::new(0.00471 * side, -0.01309, -0.05);
        let hit = without_cowl.matte.inner_surface(origin, direction).unwrap();
        let covered = dressed.matte.inner_surface(origin, direction).unwrap();
        assert!(
            covered.z > hit.z + 0.002,
            "uncapped shoulder at {hit:?}; first hit {covered:?}"
        );
    }

    let chest = Vec3::new(0.0, 0.44, 0.28);
    assert_eq!(
        dressed.matte.inner_surface(chest, -Vec3::Z),
        without_cowl.matte.inner_surface(chest, -Vec3::Z),
        "the V below the cowl is still open"
    );
}

#[cfg(test)]
#[test]
fn native_caster_cowl_fit_preserves_compact_geometry_on_other_outfits() {
    for (woman, build, equipment) in [
        (true, 0, None),
        (false, 2, None),
        (true, 2, Some("hooded-cloak")),
    ] {
        let mut look = Look::with_choice(
            CreatureModel::RedMage,
            22,
            Some(Variant {
                woman,
                build,
                figure: if build == 0 { 0 } else { 1 },
                ..default()
            }),
        );
        if let Some(item) = equipment {
            look.equipment.select(item).unwrap();
        }
        let mut figure = Figure::resolve(HumanoidBody::resolve(&look), &look);
        let mut resolved = Parts::default();
        torso_parts(&mut resolved, &figure);
        let drape = figure.outfit.neck_drape.as_mut().unwrap();
        assert_eq!(drape.meet_neckline, equipment.is_none());
        drape.meet_neckline = false;
        let mut compact = Parts::default();
        torso_parts(&mut compact, &figure);
        resolved.matte.assert_same_recipe(&compact.matte);
    }
}

#[cfg(test)]
#[test]
fn bust_skin_shade_preserves_neutral_and_fantastic_hues() {
    let look = Look::with_choice(
        CreatureModel::Human,
        2,
        Some(Variant {
            woman: true,
            build: 1,
            ..default()
        }),
    );
    let body = HumanoidBody::resolve(&look);
    let bust = body.bust.expect("woman has bust");
    let (cl, rl) = bust.mass(-1.0, 0.0);

    let fair = Vec3::new(0.84, 0.66, 0.54);
    let orc_green = Vec3::new(0.45, 0.55, 0.18);
    let frost_blue = Vec3::new(0.18, 0.45, 0.82);

    // Without a bust, skin is untouched.
    assert_eq!(
        bust_skin_shade(fair, None, Vec3::new(0.0, cl.y, cl.z + rl.z), Vec3::Z),
        fair
    );
    // Above the bust top (upper neckline), skin is untouched.
    assert_eq!(
        bust_skin_shade(
            fair,
            Some(bust),
            Vec3::new(0.0, bust.top + 0.03, bust.wall.ribs.0.z + 0.06),
            Vec3::Z
        ),
        fair
    );

    let sulcus_pt = Vec3::new(0.0, cl.y, cl.z + rl.z * 0.4);
    let fold_pt = Vec3::new(cl.x, cl.y - rl.y * 0.86, cl.z + rl.z * 0.5);
    let luma = |c: Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722));

    for skin in [fair, orc_green, frost_blue] {
        let sulcus = bust_skin_shade(skin, Some(bust), sulcus_pt, Vec3::Z);
        let fold = bust_skin_shade(
            skin,
            Some(bust),
            fold_pt,
            Vec3::new(0.0, -0.6, 0.8).normalize(),
        );
        assert!(luma(sulcus) < luma(skin), "sulcus must darken {skin:?}");
        assert!(
            luma(fold) < luma(skin),
            "inframammary fold must darken {skin:?}"
        );
        assert!(sulcus.min_element() > 0.0 && fold.min_element() > 0.0);
    }

    // Fantastic hues remain dominant in shadow.
    let green_sulcus = bust_skin_shade(orc_green, Some(bust), sulcus_pt, Vec3::Z);
    assert!(green_sulcus.y > green_sulcus.x && green_sulcus.y > green_sulcus.z);
    let blue_sulcus = bust_skin_shade(frost_blue, Some(bust), sulcus_pt, Vec3::Z);
    assert!(blue_sulcus.z > blue_sulcus.y && blue_sulcus.z > blue_sulcus.x);
}
