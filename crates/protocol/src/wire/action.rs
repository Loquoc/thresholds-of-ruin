//! Player actions, commands and ability aiming.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    North,
    East,
    South,
    West,
    NorthEast,
    SouthEast,
    SouthWest,
    NorthWest,
    Up,
    Down,
}

/// Permitted public input mode, not the hidden device effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceActivation {
    Direction,
    SelfTarget,
    DirectionOrSelf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeviceAim {
    Direction {
        direction: Direction,
    },
    Cell {
        #[serde(deserialize_with = "read_cell_offset")]
        offset: [i32; 3],
    },
    SelfTarget {},
}
impl<'de> Deserialize<'de> for DeviceAim {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        enum Fields {
            Direction {
                #[serde(deserialize_with = "read_direction_token")]
                direction: Direction,
            },
            Cell {
                #[serde(deserialize_with = "read_cell_offset")]
                offset: [i32; 3],
            },
            SelfTarget {},
        }
        Ok(match crate::bounded::named_map(d)? {
            Fields::Direction { direction } => Self::Direction { direction },
            Fields::SelfTarget {} => Self::SelfTarget {},
            Fields::Cell { offset } => Self::Cell { offset },
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Escape {
        hold: HoldTarget,
    },
    ChooseIntellectExpertise {
        basis: Box<crate::AdvancementBasis>,
        choice: crate::IntellectExpertiseOperation,
    },
    ChooseGrowthSource {
        basis: Box<crate::AdvancementBasis>,
        source: crate::GrowthSource,
    },
    Purchase {
        basis: Box<crate::AdvancementBasis>,
        purchase: crate::PurchaseOperation,
    },
    Respec {
        basis: Box<crate::AdvancementBasis>,
        replacement: crate::ReplacementOperation,
        supplies: crate::SupplySelection,
    },
    UseAbility {
        id: String,
        invocation: AbilityInvocation,
        supplies: crate::SupplySelection,
    },
    Equip {
        item: ItemTarget,
        slot: u16,
    },
    Unequip {
        item: ItemTarget,
    },
    Drink {
        item: ItemTarget,
    },
    Eat {
        item: ItemTarget,
    },
    Read {
        item: ItemTarget,
    },
    Ignite {
        item: ItemTarget,
    },
    Extinguish {
        item: ItemTarget,
    },
    Zap {
        item: ItemTarget,
        aim: DeviceAim,
    },
    Identify {
        choice: IntentionId,
        item: Option<ItemTarget>,
    },
    ExamineTrap {
        trap: TrapTarget,
    },
    SetDoor {
        door: DoorTarget,
        open: bool,
    },
    Move {
        direction: Direction,
    },
    Take {
        item: ItemTarget,
        #[serde(default, with = "crate::integers::optional_unsigned")]
        quantity: Option<u64>,
    },
    Drop {
        item: ItemTarget,
        #[serde(default, with = "crate::integers::optional_unsigned")]
        quantity: Option<u64>,
    },
    TakeBatch {
        selection: crate::ItemTransferSelection,
    },
    DropBatch {
        selection: crate::ItemTransferSelection,
    },
    Wait,
    /// Return to the home plane, when the actor's stay away offers it.
    ReturnPlane,
}
impl<'de> Deserialize<'de> for Action {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
        enum Fields {
            Escape {
                hold: HoldTarget,
            },
            ChooseIntellectExpertise {
                basis: Box<crate::AdvancementBasis>,
                choice: crate::IntellectExpertiseOperation,
            },
            ChooseGrowthSource {
                basis: Box<crate::AdvancementBasis>,
                source: crate::GrowthSource,
            },
            Purchase {
                basis: Box<crate::AdvancementBasis>,
                purchase: crate::PurchaseOperation,
            },
            Respec {
                basis: Box<crate::AdvancementBasis>,
                replacement: crate::ReplacementOperation,
                supplies: crate::SupplySelection,
            },
            UseAbility {
                id: String,
                invocation: AbilityInvocation,
                supplies: crate::SupplySelection,
            },
            Equip {
                item: ItemTarget,
                slot: u16,
            },
            Unequip {
                item: ItemTarget,
            },
            Drink {
                item: ItemTarget,
            },
            Eat {
                item: ItemTarget,
            },
            Read {
                item: ItemTarget,
            },
            Ignite {
                item: ItemTarget,
            },
            Extinguish {
                item: ItemTarget,
            },
            Zap {
                item: ItemTarget,
                aim: DeviceAim,
            },
            Identify {
                choice: IntentionId,
                #[serde(deserialize_with = "required_nullable")]
                item: Option<ItemTarget>,
            },
            ExamineTrap {
                trap: TrapTarget,
            },
            SetDoor {
                door: DoorTarget,
                open: bool,
            },
            Move {
                direction: Direction,
            },
            Take {
                item: ItemTarget,
                #[serde(default, with = "crate::integers::optional_unsigned")]
                quantity: Option<u64>,
            },
            Drop {
                item: ItemTarget,
                #[serde(default, with = "crate::integers::optional_unsigned")]
                quantity: Option<u64>,
            },
            TakeBatch {
                selection: crate::ItemTransferSelection,
            },
            DropBatch {
                selection: crate::ItemTransferSelection,
            },
            Wait,
            ReturnPlane,
        }
        Ok(match crate::bounded::named_map(d)? {
            Fields::Escape { hold } => Self::Escape { hold },
            Fields::ChooseIntellectExpertise { basis, choice } => {
                Self::ChooseIntellectExpertise { basis, choice }
            }
            Fields::ChooseGrowthSource { basis, source } => {
                Self::ChooseGrowthSource { basis, source }
            }
            Fields::Purchase { basis, purchase } => Self::Purchase { basis, purchase },
            Fields::Respec {
                basis,
                replacement,
                supplies,
            } => {
                if !crate::advancement::valid_respec_selection(&supplies) {
                    return Err(serde::de::Error::custom(
                        "respec needs one ordinal-zero ration source",
                    ));
                }
                Self::Respec {
                    basis,
                    replacement,
                    supplies,
                }
            }
            Fields::UseAbility {
                id,
                invocation,
                supplies,
            } => Self::UseAbility {
                id,
                invocation,
                supplies,
            },
            Fields::Equip { item, slot } => Self::Equip { item, slot },
            Fields::Unequip { item } => Self::Unequip { item },
            Fields::Drink { item } => Self::Drink { item },
            Fields::Eat { item } => Self::Eat { item },
            Fields::Read { item } => Self::Read { item },
            Fields::Ignite { item } => Self::Ignite { item },
            Fields::Extinguish { item } => Self::Extinguish { item },
            Fields::Zap { item, aim } => Self::Zap { item, aim },
            Fields::Identify { choice, item } => Self::Identify { choice, item },
            Fields::ExamineTrap { trap } => Self::ExamineTrap { trap },
            Fields::SetDoor { door, open } => Self::SetDoor { door, open },
            Fields::Move { direction } => Self::Move { direction },
            Fields::Take { item, quantity } => Self::Take { item, quantity },
            Fields::Drop { item, quantity } => Self::Drop { item, quantity },
            Fields::TakeBatch { selection } => Self::TakeBatch { selection },
            Fields::DropBatch { selection } => Self::DropBatch { selection },
            Fields::Wait => Self::Wait,
            Fields::ReturnPlane => Self::ReturnPlane,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AbilityOutcome {
    Applied,
    Unaffected,
    Miss,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    /// Permanently end the current Rogue run; completion waits for durable storage.
    ConfirmRogueQuit {},
    #[serde(deserialize_with = "crate::projectile_choices::read_command")]
    ProjectileChoices {
        #[serde(with = "crate::integers::unsigned")]
        expected_revision: u64,
        query: crate::ProjectileChoiceQuery,
    },
    #[serde(deserialize_with = "crate::weapon_preview::read_command")]
    PreviewAbilityWeapon {
        #[serde(with = "crate::integers::unsigned")]
        expected_revision: u64,
        ability: String,
        invocation: crate::AbilityInvocation,
        supplies: crate::SupplySelection,
    },
    #[serde(deserialize_with = "crate::advancement::read_query_command")]
    Advancement {
        #[serde(with = "crate::integers::unsigned")]
        expected_revision: u64,
        query: crate::AdvancementQuery,
    },
    /// Private read-only authored source detail; authority is checked by the host.
    InspectStrikeSource {
        #[serde(with = "crate::integers::unsigned")]
        expected_revision: u64,
        actor: ActorId,
        #[serde(with = "crate::integers::unsigned")]
        target_revision: u64,
        source: crate::StrikeSourceSelector,
        #[serde(deserialize_with = "required_option")]
        cursor: Option<crate::StrikePageCursor>,
    },
    ResumeIntention {
        intention: IntentionId,
    },
    CancelIntention {
        intention: IntentionId,
        #[serde(deserialize_with = "required_option")]
        step: Option<Direction>,
    },
    RenamePlace {
        #[serde(with = "crate::integers::unsigned")]
        expected_revision: u64,
        key: String,
        name: String,
    },
    Travel {
        #[serde(with = "crate::integers::unsigned")]
        expected_revision: u64,
        destination: String,
    },
    Wizard {
        #[serde(with = "crate::integers::unsigned")]
        expected_revision: u64,
        operation: String,
    },
    Act {
        action: Action,
    },
    Annotate {
        anchor: Anchor,
        text: String,
        #[serde(default)]
        source: ClientSource,
        #[serde(default)]
        audience: Audience,
        #[serde(default)]
        category: AnnotationCategory,
    },
}

/// Disclosed physical category; independent of true identity and item effects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemClass {
    #[default]
    Misc,
    Weapon,
    Armor,
    Potion,
    Food,
    Corpse,
    Tool,
    Amulet,
    Ring,
    Scroll,
    Spellbook,
    Wand,
    Coin,
    Gem,
}
impl ItemClass {
    /// Public category hierarchy; never derived from a hidden true identity.
    pub fn identity_family(self) -> crate::ItemIdentity {
        let key = match self {
            Self::Misc => "item.misc",
            Self::Weapon => "item.weapon",
            Self::Armor => "item.armor",
            Self::Potion => "item.potion",
            Self::Food => "item.food",
            Self::Corpse => "item.corpse",
            Self::Tool => "item.tool",
            Self::Amulet => "item.amulet",
            Self::Ring => "item.ring",
            Self::Scroll => "item.scroll",
            Self::Spellbook => "item.spellbook",
            Self::Wand => "item.wand",
            Self::Coin => "item.coin",
            Self::Gem => "item.gem",
        };
        key.parse().expect("static public item category")
    }
    pub fn unknown_identity(self) -> crate::ItemIdentity {
        if self == Self::Misc {
            return "item.unknown".parse().expect("static generic sentinel");
        }
        format!("{}.unknown", self.identity_family())
            .parse()
            .expect("static public item sentinel")
    }
}

/// Explicit ability operands. Physical projectile delivery is its sole weapon selector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AbilityInvocation {
    pub aim: AbilityAim,
    pub weapon: WeaponSelection,
}
impl AbilityInvocation {
    pub fn actor_target(target: ActorTarget) -> Self {
        Self {
            aim: AbilityAim::ActorTarget { target },
            weapon: WeaponSelection::Default,
        }
    }
    pub fn self_step(direction: Direction) -> Self {
        Self {
            aim: AbilityAim::SelfStep { direction },
            weapon: WeaponSelection::Default,
        }
    }
    pub fn directional_projectile(
        direction: Direction,
        delivery: crate::ProjectileDeliverySelection,
    ) -> Self {
        Self {
            aim: AbilityAim::DirectionalProjectile {
                direction,
                delivery,
            },
            weapon: WeaponSelection::Default,
        }
    }
    pub fn cell_ray(offset: [i32; 3]) -> Self {
        Self {
            aim: AbilityAim::CellRay { offset },
            weapon: WeaponSelection::Default,
        }
    }
    pub fn cell_projectile(offset: [i32; 3], delivery: crate::ProjectileDeliverySelection) -> Self {
        Self {
            aim: AbilityAim::CellProjectile { offset, delivery },
            weapon: WeaponSelection::Default,
        }
    }
    pub fn directional_ray(direction: Direction) -> Self {
        Self {
            aim: AbilityAim::DirectionalRay { direction },
            weapon: WeaponSelection::Default,
        }
    }
}
impl From<ActorTarget> for AbilityInvocation {
    fn from(target: ActorTarget) -> Self {
        Self::actor_target(target)
    }
}
impl<'de> Deserialize<'de> for AbilityInvocation {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Fields {
            aim: AbilityAim,
            weapon: WeaponSelection,
        }
        let Fields { aim, weapon } = crate::bounded::named_map(deserializer)?;
        if matches!(
            aim,
            AbilityAim::DirectionalProjectile { .. } | AbilityAim::CellProjectile { .. }
        ) && weapon != WeaponSelection::Default
        {
            return Err(serde::de::Error::custom(
                "projectile delivery is the sole weapon selector",
            ));
        }
        Ok(Self { aim, weapon })
    }
}
/// Exact equipped identity and socket, resolved only in the owner's disclosure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WeaponSelection {
    Default,
    Equipped { item: ItemTarget, socket: u16 },
}
impl<'de> Deserialize<'de> for WeaponSelection {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        enum Fields {
            Default {},
            Equipped { item: ItemTarget, socket: u16 },
        }
        Ok(match crate::bounded::named_map(deserializer)? {
            Fields::Default {} => Self::Default,
            Fields::Equipped { item, socket } => {
                if usize::from(socket) >= MAX_EQUIPMENT_SLOTS {
                    return Err(serde::de::Error::custom(
                        "invalid equipped weapon selection",
                    ));
                }
                Self::Equipped { item, socket }
            }
        })
    }
}
/// Selected public aim; the backend resolves movement and ray collision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AbilityAim {
    ActorTarget {
        target: ActorTarget,
    },
    SelfStep {
        direction: Direction,
    },
    CellRay {
        #[serde(deserialize_with = "read_cell_offset")]
        offset: [i32; 3],
    },
    CellProjectile {
        #[serde(deserialize_with = "read_cell_offset")]
        offset: [i32; 3],
        delivery: crate::ProjectileDeliverySelection,
    },
    DirectionalRay {
        direction: Direction,
    },
    DirectionalProjectile {
        direction: Direction,
        delivery: crate::ProjectileDeliverySelection,
    },
}
impl<'de> Deserialize<'de> for AbilityAim {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Unit-enum deserialization alone also accepts an externally tagged
        // object. Selected directions are the documented string token only.
        fn direction_token<'de, D: serde::Deserializer<'de>>(
            deserializer: D,
        ) -> Result<Direction, D::Error> {
            let token = String::deserialize(deserializer)?;
            Direction::deserialize(serde::de::value::StringDeserializer::<D::Error>::new(token))
        }
        #[derive(Deserialize)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        enum Fields {
            ActorTarget {
                target: ActorTarget,
            },
            SelfStep {
                #[serde(deserialize_with = "direction_token")]
                direction: Direction,
            },
            CellRay {
                #[serde(deserialize_with = "read_cell_offset")]
                offset: [i32; 3],
            },
            CellProjectile {
                #[serde(deserialize_with = "read_cell_offset")]
                offset: [i32; 3],
                delivery: crate::ProjectileDeliverySelection,
            },
            DirectionalRay {
                #[serde(deserialize_with = "direction_token")]
                direction: Direction,
            },
            DirectionalProjectile {
                #[serde(deserialize_with = "direction_token")]
                direction: Direction,
                delivery: crate::ProjectileDeliverySelection,
            },
        }
        Ok(match crate::bounded::named_map(deserializer)? {
            Fields::ActorTarget { target } => Self::ActorTarget { target },
            Fields::SelfStep { direction } => Self::SelfStep { direction },
            Fields::DirectionalRay { direction } => Self::DirectionalRay { direction },
            Fields::CellRay { offset } => Self::CellRay { offset },
            Fields::CellProjectile { offset, delivery } => {
                Self::CellProjectile { offset, delivery }
            }
            Fields::DirectionalProjectile {
                direction,
                delivery,
            } => Self::DirectionalProjectile {
                direction,
                delivery,
            },
        })
    }
}

pub(crate) fn read_cell_offset<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<[i32; 3], D::Error> {
    let offset = <[i32; 3] as Deserialize>::deserialize(d)?;
    if offset == [0, 0, 0] {
        return Err(serde::de::Error::custom(
            "cell aim must have a nonzero offset",
        ));
    }
    Ok(offset)
}
