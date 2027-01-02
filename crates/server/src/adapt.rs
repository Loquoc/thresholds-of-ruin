mod outcomes;
pub(crate) mod perceived;
pub(crate) use outcomes::outcome_observation_keyed;

use tor_protocol as p;
use tor_simulation as s;
use tor_world as w;

pub fn location(position: crate::journal::Position) -> w::Location {
    w::Location {
        region: w::RegionId(position.region),
        position: w::Position {
            x: position.x,
            y: position.y,
            z: position.z,
        },
    }
}

pub fn position(location: w::Location) -> crate::journal::Position {
    crate::journal::Position {
        region: location.region.0,
        x: location.position.x,
        y: location.position.y,
        z: location.position.z,
    }
}

use crate::actions as a;

pub fn requested_direction(direction: p::Direction) -> a::Direction {
    match direction {
        p::Direction::North => a::Direction::North,
        p::Direction::East => a::Direction::East,
        p::Direction::South => a::Direction::South,
        p::Direction::West => a::Direction::West,
        p::Direction::NorthEast => a::Direction::NorthEast,
        p::Direction::SouthEast => a::Direction::SouthEast,
        p::Direction::SouthWest => a::Direction::SouthWest,
        p::Direction::NorthWest => a::Direction::NorthWest,
        p::Direction::Up => a::Direction::Up,
        p::Direction::Down => a::Direction::Down,
    }
}

pub fn wire_direction(direction: a::Direction) -> p::Direction {
    match direction {
        a::Direction::North => p::Direction::North,
        a::Direction::East => p::Direction::East,
        a::Direction::South => p::Direction::South,
        a::Direction::West => p::Direction::West,
        a::Direction::NorthEast => p::Direction::NorthEast,
        a::Direction::SouthEast => p::Direction::SouthEast,
        a::Direction::SouthWest => p::Direction::SouthWest,
        a::Direction::NorthWest => p::Direction::NorthWest,
        a::Direction::Up => p::Direction::Up,
        a::Direction::Down => p::Direction::Down,
    }
}

pub fn simulation_direction(direction: a::Direction) -> w::Direction {
    match direction {
        a::Direction::North => w::Direction::North,
        a::Direction::East => w::Direction::East,
        a::Direction::South => w::Direction::South,
        a::Direction::West => w::Direction::West,
        a::Direction::NorthEast => w::Direction::NorthEast,
        a::Direction::SouthEast => w::Direction::SouthEast,
        a::Direction::SouthWest => w::Direction::SouthWest,
        a::Direction::NorthWest => w::Direction::NorthWest,
        a::Direction::Up => w::Direction::Up,
        a::Direction::Down => w::Direction::Down,
    }
}

pub fn direction(direction: p::Direction) -> w::Direction {
    simulation_direction(requested_direction(direction))
}

fn simulation_supplies(value: &a::SupplySelection) -> s::supplies::SupplySelection {
    match value {
        a::SupplySelection::Carried => s::supplies::SupplySelection::Carried,
        a::SupplySelection::Explicit { items } => s::supplies::SupplySelection::Explicit {
            items: items
                .iter()
                .map(|row| s::supplies::SelectedSupply {
                    cost_ordinal: row.cost_ordinal,
                    item: s::ItemId(row.item),
                })
                .collect(),
        },
    }
}
fn recorded_supplies(value: s::supplies::SupplySelection) -> a::SupplySelection {
    match value {
        s::supplies::SupplySelection::Carried => a::SupplySelection::Carried,
        s::supplies::SupplySelection::Explicit { items } => a::SupplySelection::Explicit {
            items: items
                .into_iter()
                .map(|row| a::SelectedSupply {
                    cost_ordinal: row.cost_ordinal,
                    item: row.item.0,
                })
                .collect(),
        },
    }
}

fn simulation_projectile_delivery(
    value: a::ProjectileDeliverySelection,
) -> s::abilities::ProjectileDeliverySelection {
    match value {
        a::ProjectileDeliverySelection::Throw { source } => {
            s::abilities::ProjectileDeliverySelection::Throw {
                source: match source {
                    a::ThrownSourceSelection::Equipped { item, socket } => {
                        s::abilities::ThrownSourceSelection::Equipped {
                            item: s::ItemId(item),
                            socket: s::EquipmentSlotId(socket),
                        }
                    }
                    a::ThrownSourceSelection::Carried { item, socket } => {
                        s::abilities::ThrownSourceSelection::Carried {
                            item: s::ItemId(item),
                            socket: s::EquipmentSlotId(socket),
                        }
                    }
                },
            }
        }
        a::ProjectileDeliverySelection::Launch {
            launcher,
            ammunition,
        } => s::abilities::ProjectileDeliverySelection::Launch {
            launcher: s::abilities::EquippedProjectileWeapon {
                item: s::ItemId(launcher.item),
                socket: s::EquipmentSlotId(launcher.socket),
            },
            ammunition: s::ItemId(ammunition),
        },
    }
}
fn recorded_projectile_delivery(
    value: s::abilities::ProjectileDeliverySelection,
) -> a::ProjectileDeliverySelection {
    match value {
        s::abilities::ProjectileDeliverySelection::Throw { source } => {
            a::ProjectileDeliverySelection::Throw {
                source: match source {
                    s::abilities::ThrownSourceSelection::Equipped { item, socket } => {
                        a::ThrownSourceSelection::Equipped {
                            item: item.0,
                            socket: socket.0,
                        }
                    }
                    s::abilities::ThrownSourceSelection::Carried { item, socket } => {
                        a::ThrownSourceSelection::Carried {
                            item: item.0,
                            socket: socket.0,
                        }
                    }
                },
            }
        }
        s::abilities::ProjectileDeliverySelection::Launch {
            launcher,
            ammunition,
        } => a::ProjectileDeliverySelection::Launch {
            launcher: a::EquippedProjectileWeapon {
                item: launcher.item.0,
                socket: launcher.socket.0,
            },
            ammunition: ammunition.0,
        },
    }
}

pub fn action(action: &a::Action) -> s::Action {
    match action {
        a::Action::Escape { hold } => s::Action::Escape { hold: *hold },
        a::Action::ChooseGrowthSource { basis, source } => s::Action::ChooseGrowthSource {
            basis: (**basis).clone(),
            source: source.clone(),
        },
        a::Action::ChooseIntellectExpertise { basis, choice } => {
            s::Action::ChooseIntellectExpertise {
                basis: basis.as_ref().clone(),
                choice: choice.clone(),
            }
        }
        a::Action::Purchase { basis, purchase } => s::Action::Purchase {
            basis: basis.as_ref().clone(),
            purchase: purchase.clone(),
        },
        a::Action::Respec {
            basis,
            replacement,
            supplies,
        } => s::Action::Respec {
            basis: basis.as_ref().clone(),
            replacement: replacement.clone(),
            supplies: simulation_supplies(supplies),
        },
        a::Action::UseAbility {
            id,
            invocation,
            supplies,
        } => s::Action::UseAbility {
            id: id.clone(),
            invocation: s::abilities::AbilityInvocation {
                aim: match &invocation.aim {
                    a::AbilityAim::CellRay { offset } => {
                        s::abilities::AbilityAim::CellRay { offset: *offset }
                    }
                    a::AbilityAim::CellProjectile { offset, delivery } => {
                        s::abilities::AbilityAim::CellProjectile {
                            offset: *offset,
                            delivery: simulation_projectile_delivery(*delivery),
                        }
                    }
                    a::AbilityAim::ActorTarget { target } => {
                        s::abilities::AbilityAim::ActorTarget { target: *target }
                    }
                    a::AbilityAim::ContactTarget { target } => {
                        s::abilities::AbilityAim::ContactTarget { target: *target }
                    }
                    a::AbilityAim::DirectionalProjectile {
                        direction,
                        delivery,
                    } => s::abilities::AbilityAim::DirectionalProjectile {
                        delivery: simulation_projectile_delivery(*delivery),
                        direction: match direction {
                            a::Direction::North => s::abilities::StepDirection::North,
                            a::Direction::East => s::abilities::StepDirection::East,
                            a::Direction::South => s::abilities::StepDirection::South,
                            a::Direction::West => s::abilities::StepDirection::West,
                            a::Direction::NorthEast => s::abilities::StepDirection::NorthEast,
                            a::Direction::SouthEast => s::abilities::StepDirection::SouthEast,
                            a::Direction::SouthWest => s::abilities::StepDirection::SouthWest,
                            a::Direction::NorthWest => s::abilities::StepDirection::NorthWest,
                            a::Direction::Up => s::abilities::StepDirection::Up,
                            a::Direction::Down => s::abilities::StepDirection::Down,
                        },
                    },
                    a::AbilityAim::SelfStep { direction } => s::abilities::AbilityAim::SelfStep {
                        direction: match direction {
                            a::Direction::North => s::abilities::StepDirection::North,
                            a::Direction::East => s::abilities::StepDirection::East,
                            a::Direction::South => s::abilities::StepDirection::South,
                            a::Direction::West => s::abilities::StepDirection::West,
                            a::Direction::NorthEast => s::abilities::StepDirection::NorthEast,
                            a::Direction::SouthEast => s::abilities::StepDirection::SouthEast,
                            a::Direction::SouthWest => s::abilities::StepDirection::SouthWest,
                            a::Direction::NorthWest => s::abilities::StepDirection::NorthWest,
                            a::Direction::Up => s::abilities::StepDirection::Up,
                            a::Direction::Down => s::abilities::StepDirection::Down,
                        },
                    },
                    a::AbilityAim::DirectionalRay { direction } => {
                        s::abilities::AbilityAim::DirectionalRay {
                            direction: match direction {
                                a::Direction::North => s::abilities::StepDirection::North,
                                a::Direction::East => s::abilities::StepDirection::East,
                                a::Direction::South => s::abilities::StepDirection::South,
                                a::Direction::West => s::abilities::StepDirection::West,
                                a::Direction::NorthEast => s::abilities::StepDirection::NorthEast,
                                a::Direction::SouthEast => s::abilities::StepDirection::SouthEast,
                                a::Direction::SouthWest => s::abilities::StepDirection::SouthWest,
                                a::Direction::NorthWest => s::abilities::StepDirection::NorthWest,
                                a::Direction::Up => s::abilities::StepDirection::Up,
                                a::Direction::Down => s::abilities::StepDirection::Down,
                            },
                        }
                    }
                },
                weapon: match invocation.weapon {
                    a::WeaponSelection::Default => s::abilities::WeaponSelection::Default,
                    a::WeaponSelection::Equipped { item, socket } => {
                        s::abilities::WeaponSelection::Equipped {
                            item: s::ItemId(item),
                            socket: s::EquipmentSlotId(socket),
                        }
                    }
                },
            },
            supplies: simulation_supplies(supplies),
        },
        a::Action::ExamineTrap { trap } => s::Action::ExamineTrap { trap: *trap },
        a::Action::SetDoor { door, open } => s::Action::SetDoor {
            door: *door,
            open: *open,
        },
        a::Action::Move { direction } => s::Action::Move(simulation_direction(*direction)),
        a::Action::TransferBatch(batch) => s::Action::TransferBatch(batch.clone()),
        a::Action::Take { item, quantity } => s::Action::Take {
            item: s::ItemId(*item),
            quantity: *quantity,
        },
        a::Action::TouchApparentObject { subject, quantity } => s::Action::TouchApparentObject {
            subject: *subject,
            quantity: *quantity,
        },
        a::Action::Drop { item, quantity } => s::Action::Drop {
            item: s::ItemId(*item),
            quantity: *quantity,
        },
        a::Action::Equip { item, slot } => s::Action::Equip {
            item: s::ItemId(*item),
            slot: s::EquipmentSlotId(*slot),
        },
        a::Action::Unequip { item } => s::Action::Unequip {
            item: s::ItemId(*item),
        },
        a::Action::Ignite { item } => s::Action::Ignite {
            item: s::ItemId(*item),
        },
        a::Action::Extinguish { item } => s::Action::Extinguish {
            item: s::ItemId(*item),
        },
        a::Action::Drink { item } => s::Action::Drink {
            item: s::ItemId(*item),
        },
        a::Action::Eat { item } => s::Action::Eat {
            item: s::ItemId(*item),
        },
        a::Action::Read { item } => s::Action::Read {
            item: s::ItemId(*item),
        },
        a::Action::Zap { item, aim } => s::Action::Zap {
            item: s::ItemId(*item),
            aim: device_aim(*aim),
        },
        a::Action::Identify { choice, item } => s::Action::Identify {
            choice: *choice,
            item: item.map(s::ItemId),
        },
        a::Action::Wait => s::Action::Wait,
        a::Action::ReturnPlane => s::Action::ReturnPlane,
    }
}

pub fn work(action: &a::Action) -> Option<s::Work> {
    Some(match action {
        a::Action::Escape { hold } => s::Work::Escape { hold: *hold },
        a::Action::Respec {
            basis,
            replacement,
            supplies,
        } => s::Work::Respec {
            basis: basis.as_ref().clone(),
            replacement: replacement.clone(),
            supplies: simulation_supplies(supplies),
        },
        a::Action::ChooseGrowthSource { .. }
        | a::Action::ChooseIntellectExpertise { .. }
        | a::Action::Purchase { .. } => return None,
        a::Action::UseAbility { .. } => {
            let s::Action::UseAbility {
                id,
                invocation,
                supplies,
            } = self::action(action)
            else {
                unreachable!()
            };
            s::Work::UseAbility {
                id,
                invocation,
                supplies,
            }
        }
        a::Action::Equip { item, slot } => s::Work::Equip {
            item: s::ItemId(*item),
            slot: s::EquipmentSlotId(*slot),
        },
        a::Action::Unequip { item } => s::Work::Unequip {
            item: s::ItemId(*item),
        },
        a::Action::Ignite { item } => s::Work::Ignite {
            item: s::ItemId(*item),
        },
        a::Action::Extinguish { item } => s::Work::Extinguish {
            item: s::ItemId(*item),
        },
        a::Action::Drink { item } => s::Work::Drink {
            item: s::ItemId(*item),
        },
        a::Action::Eat { item } => s::Work::Eat {
            item: s::ItemId(*item),
        },
        a::Action::Read { item } => s::Work::Read {
            item: s::ItemId(*item),
        },
        a::Action::Zap { item, aim } => s::Work::Zap {
            item: s::ItemId(*item),
            aim: device_aim(*aim),
        },
        a::Action::Identify { .. }
        | a::Action::ExamineTrap { .. }
        | a::Action::SetDoor { .. }
        | a::Action::Move { .. }
        | a::Action::Take { .. }
        | a::Action::TouchApparentObject { .. }
        | a::Action::Drop { .. }
        | a::Action::TransferBatch(_)
        | a::Action::Wait
        | a::Action::ReturnPlane => return None,
    })
}

pub fn recorded_action(action: s::Action) -> Option<a::Action> {
    Some(match action {
        s::Action::TransferBatch(batch) => a::Action::TransferBatch(batch),
        s::Action::Escape { hold } => a::Action::Escape { hold },
        s::Action::ChooseGrowthSource { basis, source } => a::Action::ChooseGrowthSource {
            basis: Box::new(basis),
            source,
        },
        s::Action::ChooseIntellectExpertise { basis, choice } => {
            a::Action::ChooseIntellectExpertise {
                basis: Box::new(basis),
                choice,
            }
        }
        s::Action::Purchase { basis, purchase } => a::Action::Purchase {
            basis: Box::new(basis),
            purchase,
        },
        s::Action::Respec {
            basis,
            replacement,
            supplies,
        } => a::Action::Respec {
            basis: Box::new(basis),
            replacement,
            supplies: recorded_supplies(supplies),
        },
        s::Action::Move(direction) => a::Action::Move {
            direction: match direction {
                w::Direction::North => a::Direction::North,
                w::Direction::East => a::Direction::East,
                w::Direction::South => a::Direction::South,
                w::Direction::West => a::Direction::West,
                w::Direction::NorthEast => a::Direction::NorthEast,
                w::Direction::SouthEast => a::Direction::SouthEast,
                w::Direction::SouthWest => a::Direction::SouthWest,
                w::Direction::NorthWest => a::Direction::NorthWest,
                w::Direction::Up => a::Direction::Up,
                w::Direction::Down => a::Direction::Down,
                w::Direction::EastUp
                | w::Direction::WestUp
                | w::Direction::NorthUp
                | w::Direction::SouthUp
                | w::Direction::EastDown
                | w::Direction::WestDown
                | w::Direction::NorthDown
                | w::Direction::SouthDown => return None,
            },
        },
        s::Action::UseAbility {
            id,
            invocation,
            supplies,
        } => a::Action::UseAbility {
            id,
            invocation: a::AbilityInvocation {
                aim: match invocation.aim {
                    s::abilities::AbilityAim::CellRay { offset } => {
                        a::AbilityAim::CellRay { offset }
                    }
                    s::abilities::AbilityAim::CellProjectile { offset, delivery } => {
                        a::AbilityAim::CellProjectile {
                            offset,
                            delivery: recorded_projectile_delivery(delivery),
                        }
                    }
                    s::abilities::AbilityAim::ActorTarget { target } => {
                        a::AbilityAim::ActorTarget { target }
                    }
                    s::abilities::AbilityAim::ContactTarget { target } => {
                        a::AbilityAim::ContactTarget { target }
                    }
                    s::abilities::AbilityAim::DirectionalProjectile {
                        direction,
                        delivery,
                    } => a::AbilityAim::DirectionalProjectile {
                        delivery: recorded_projectile_delivery(delivery),
                        direction: match direction {
                            s::abilities::StepDirection::North => a::Direction::North,
                            s::abilities::StepDirection::East => a::Direction::East,
                            s::abilities::StepDirection::South => a::Direction::South,
                            s::abilities::StepDirection::West => a::Direction::West,
                            s::abilities::StepDirection::NorthEast => a::Direction::NorthEast,
                            s::abilities::StepDirection::SouthEast => a::Direction::SouthEast,
                            s::abilities::StepDirection::SouthWest => a::Direction::SouthWest,
                            s::abilities::StepDirection::NorthWest => a::Direction::NorthWest,
                            s::abilities::StepDirection::Up => a::Direction::Up,
                            s::abilities::StepDirection::Down => a::Direction::Down,
                        },
                    },
                    s::abilities::AbilityAim::SelfStep { direction } => a::AbilityAim::SelfStep {
                        direction: match direction {
                            s::abilities::StepDirection::North => a::Direction::North,
                            s::abilities::StepDirection::East => a::Direction::East,
                            s::abilities::StepDirection::South => a::Direction::South,
                            s::abilities::StepDirection::West => a::Direction::West,
                            s::abilities::StepDirection::NorthEast => a::Direction::NorthEast,
                            s::abilities::StepDirection::SouthEast => a::Direction::SouthEast,
                            s::abilities::StepDirection::SouthWest => a::Direction::SouthWest,
                            s::abilities::StepDirection::NorthWest => a::Direction::NorthWest,
                            s::abilities::StepDirection::Up => a::Direction::Up,
                            s::abilities::StepDirection::Down => a::Direction::Down,
                        },
                    },
                    s::abilities::AbilityAim::DirectionalRay { direction } => {
                        a::AbilityAim::DirectionalRay {
                            direction: match direction {
                                s::abilities::StepDirection::North => a::Direction::North,
                                s::abilities::StepDirection::East => a::Direction::East,
                                s::abilities::StepDirection::South => a::Direction::South,
                                s::abilities::StepDirection::West => a::Direction::West,
                                s::abilities::StepDirection::NorthEast => a::Direction::NorthEast,
                                s::abilities::StepDirection::SouthEast => a::Direction::SouthEast,
                                s::abilities::StepDirection::SouthWest => a::Direction::SouthWest,
                                s::abilities::StepDirection::NorthWest => a::Direction::NorthWest,
                                s::abilities::StepDirection::Up => a::Direction::Up,
                                s::abilities::StepDirection::Down => a::Direction::Down,
                            },
                        }
                    }
                },
                weapon: match invocation.weapon {
                    s::abilities::WeaponSelection::Default => a::WeaponSelection::Default,
                    s::abilities::WeaponSelection::Equipped { item, socket } => {
                        a::WeaponSelection::Equipped {
                            item: item.0,
                            socket: socket.0,
                        }
                    }
                },
            },
            supplies: recorded_supplies(supplies),
        },
        s::Action::ExamineTrap { trap } => a::Action::ExamineTrap { trap },
        s::Action::SetDoor { door, open } => a::Action::SetDoor { door, open },
        s::Action::Take { item, quantity } => a::Action::Take {
            item: item.0,
            quantity,
        },
        s::Action::TouchApparentObject { subject, quantity } => {
            a::Action::TouchApparentObject { subject, quantity }
        }
        s::Action::Drop { item, quantity } => a::Action::Drop {
            item: item.0,
            quantity,
        },
        s::Action::Equip { item, slot } => a::Action::Equip {
            item: item.0,
            slot: slot.0,
        },
        s::Action::Unequip { item } => a::Action::Unequip { item: item.0 },
        s::Action::Ignite { item } => a::Action::Ignite { item: item.0 },
        s::Action::Extinguish { item } => a::Action::Extinguish { item: item.0 },
        s::Action::Drink { item } => a::Action::Drink { item: item.0 },
        s::Action::Eat { item } => a::Action::Eat { item: item.0 },
        s::Action::Read { item } => a::Action::Read { item: item.0 },
        s::Action::Zap { item, aim } => a::Action::Zap {
            item: item.0,
            aim: recorded_device_aim(aim),
        },
        s::Action::Identify { choice, item } => a::Action::Identify {
            choice,
            item: item.map(|item| item.0),
        },
        s::Action::Wait => a::Action::Wait,
        s::Action::ReturnPlane => a::Action::ReturnPlane,
    })
}

/// Script message text in the protocol's vocabulary, or `None` when it does
/// not fit the wire contract.
pub(crate) fn message_segments(
    segments: &[tor_simulation::scripting::MessageSegment],
) -> Option<Vec<p::UserMessageSegment>> {
    use tor_simulation::scripting::MessageSegment;
    let segments = segments
        .iter()
        .map(|segment| match segment {
            MessageSegment::Text(text) => Some(p::UserMessageSegment::Text(text.clone())),
            MessageSegment::Control(id) => {
                p::ControlHint::from_id(id).map(p::UserMessageSegment::Control)
            }
        })
        .collect::<Option<Vec<_>>>()?;
    p::valid_user_message(&segments).then_some(segments)
}

/// Convert a completed action exactly once; its tail must not be silently
/// dropped by either original execution or save replay.
pub(crate) fn action_event(outcome: s::ActionOutcome) -> Option<crate::journal::Event> {
    use crate::journal::{Event, TransferEffect, TransferJournal};
    if outcome.additional_transfers.is_empty() {
        return Some(event(outcome.kind));
    }
    let effects = std::iter::once(outcome.kind)
        .chain(outcome.additional_transfers)
        .map(|effect| {
            Some(match effect {
                s::OutcomeKind::Taken {
                    item,
                    result,
                    quantity,
                } => TransferEffect::Taken {
                    item: item.0,
                    result: result.0,
                    quantity,
                },
                s::OutcomeKind::Dropped {
                    item,
                    result,
                    quantity,
                } => TransferEffect::Dropped {
                    item: item.0,
                    result: result.0,
                    quantity,
                },
                s::OutcomeKind::Crumbled { item, quantity } => TransferEffect::Crumbled {
                    item: item.0,
                    quantity,
                },
                _ => return None,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    TransferJournal::new(effects).map(|effects| Event::BatchTransferred { effects })
}

pub fn event(kind: s::OutcomeKind) -> crate::journal::Event {
    match kind {
        s::OutcomeKind::TrapExamined { trap } => crate::journal::Event::TrapExamined { trap },
        s::OutcomeKind::PlaneReturned { .. } => crate::journal::Event::PlaneReturned,
        s::OutcomeKind::IdentificationResolved { choice, item } => {
            crate::journal::Event::IdentificationResolved {
                choice,
                item: item.map(|item| item.0),
            }
        }
        s::OutcomeKind::EscapeStarted { hold } => crate::journal::Event::EscapeStarted { hold },
        s::OutcomeKind::GrowthSourceChosen { .. } => crate::journal::Event::GrowthSourceChosen,
        s::OutcomeKind::IntellectExpertiseChosen { .. } => {
            crate::journal::Event::IntellectExpertiseChosen
        }
        s::OutcomeKind::Purchased { .. } => crate::journal::Event::Purchased,
        s::OutcomeKind::RespecStarted { .. } => crate::journal::Event::RespecStarted,
        s::OutcomeKind::AbilityStarted {
            id,
            name,
            target,
            reference,
        } => crate::journal::Event::AbilityStarted {
            reference,
            id,
            name,
            target: p::ActorId(target.0),
        },
        s::OutcomeKind::DoorChanged { door, open } => {
            crate::journal::Event::DoorChanged { door, open }
        }
        s::OutcomeKind::Moved { from, to } => crate::journal::Event::Moved {
            from: position(from),
            to: position(to),
        },
        s::OutcomeKind::Crumbled { item, quantity } => crate::journal::Event::Crumbled {
            item: item.0,
            quantity,
        },
        s::OutcomeKind::Taken {
            item,
            result,
            quantity,
        } => crate::journal::Event::Taken {
            item: item.0,
            result: result.0,
            quantity,
        },
        s::OutcomeKind::Dropped {
            item,
            result,
            quantity,
        } => crate::journal::Event::Dropped {
            item: item.0,
            result: result.0,
            quantity,
        },
        s::OutcomeKind::ItemStarted { work } => crate::journal::Event::ItemStarted {
            action: recorded_action(work.action()).unwrap(),
        },
        s::OutcomeKind::Escaped => crate::journal::Event::Escaped,
        // The paid touch carries no creature identity or pickup result publicly.
        s::OutcomeKind::ApparentObjectTouched { .. } | s::OutcomeKind::Waited => {
            crate::journal::Event::Waited
        }
    }
}

/// A region's floor, wall and door assets, if its scenario names them.
pub type Terrain<'a> = &'a dyn Fn(w::RegionId) -> [Option<String>; 3];

pub(crate) fn trap_family(family: w::TrapFamily) -> p::TrapFamily {
    match family {
        w::TrapFamily::Rust => p::TrapFamily::Rust,
        w::TrapFamily::SleepingGas => p::TrapFamily::SleepingGas,
        w::TrapFamily::TrapDoor => p::TrapFamily::TrapDoor,
        w::TrapFamily::Arrow => p::TrapFamily::Arrow,
        w::TrapFamily::BearTrap => p::TrapFamily::BearTrap,
        w::TrapFamily::Teleport => p::TrapFamily::Teleport,
        w::TrapFamily::PoisonDart => p::TrapFamily::PoisonDart,
        w::TrapFamily::Mysterious => p::TrapFamily::Mysterious,
    }
}

pub(crate) const WOODEN_DOOR_NAME: &str = "wooden door";
pub(crate) const WOODEN_DOOR_DESCRIPTION: &str = "A plain wooden door with an iron handle.";
pub(crate) fn door_appearance(secret: bool) -> (&'static str, &'static str) {
    if secret {
        (
            "secret entrance",
            "A concealed entrance in the surrounding stone.",
        )
    } else {
        (WOODEN_DOOR_NAME, WOODEN_DOOR_DESCRIPTION)
    }
}

/// Convert only the core-selected closed cosmetic payload. No palette selection,
/// live identity lookup or presentation cadence enters the wire adapter.
pub(crate) fn object_presentation(
    value: &s::appearance_catalog::ObjectPresentation,
) -> p::ObjectPresentation {
    p::ObjectPresentation {
        name: value.name.to_string(),
        asset: value.asset.as_deref().map(str::to_owned),
        kind: match value.kind {
            s::appearance_catalog::ObjectPresentationKind::Item { class } => {
                p::ObjectPresentationKind::Item {
                    class: item_class(class),
                }
            }
            s::appearance_catalog::ObjectPresentationKind::Stairs => {
                p::ObjectPresentationKind::Stairs
            }
        },
    }
}

/// Only ordinary physical cells already disclosed in this exact frame can anchor
/// geometry. Ambiguous offsets are omitted rather than guessing through a join.
fn effect_frame_anchors(
    view: &s::Observation,
    scene: &[w::SightCell],
    keys: &mut CellKeys,
) -> std::collections::BTreeMap<p::Position, String> {
    if view.combat.as_ref().is_none_or(|combat| {
        !combat
            .events
            .iter()
            .any(|event| matches!(event, s::combat::DisclosedCombatEvent::Effect { .. }))
    }) {
        return Default::default();
    }
    let disclosed: std::collections::BTreeSet<_> = view
        .visible_cells
        .iter()
        .map(|cell| (cell.location, cell.frame))
        .collect();
    let mut anchors = std::collections::BTreeMap::new();
    let mut ambiguous = std::collections::BTreeSet::new();
    for cell in scene
        .iter()
        .filter(|cell| cell.physical && disclosed.contains(&(cell.location, cell.rotation)))
    {
        let position = p::Position {
            x: cell.offset.x,
            y: cell.offset.y,
            z: cell.offset.z,
        };
        let key = keys.key(cell.location);
        if anchors.get(&position).is_some_and(|old| old != &key) {
            ambiguous.insert(position);
        }
        anchors.insert(position, key);
    }
    for position in ambiguous {
        anchors.remove(&position);
    }
    anchors
}

fn remembered_ground_charge(
    charges: &std::collections::BTreeMap<s::ItemId, u16>,
    item: &s::GroundItemView,
) -> Option<u16> {
    if !item.identified || item.presentation.is_some() {
        return None;
    }
    charges.get(&item.id).copied()
}

fn appearance_gender(gender: Option<s::creatures::Gender>) -> Option<p::AppearanceGender> {
    gender.map(|variant| match variant {
        s::creatures::Gender::Male => p::AppearanceGender::Male,
        s::creatures::Gender::Female => p::AppearanceGender::Female,
        s::creatures::Gender::Neither => p::AppearanceGender::Neither,
    })
}

fn corpse_appearance(
    source: &s::CorpseAppearance,
    targets: &crate::wire_adapter::TargetScope,
) -> p::CreatureAppearance {
    p::CreatureAppearance {
        seed: targets.appearance_seed(source.actor),
        gender: appearance_gender(source.gender),
        asset: source.asset.clone(),
        worn: Vec::new(),
    }
}

#[cfg(test)]
pub(crate) fn observation(
    view: s::Observation,
    scene: &[w::SightCell],
    salt: &str,
    ready: bool,
    terrain: Terrain,
    targets: &crate::wire_adapter::TargetScope,
) -> p::Observation {
    let mut keys = CellKeys::fresh(salt, view.actor.0);
    observation_keyed(view, scene, &mut keys, ready, terrain, |_| None, targets)
}

/// The attached actor's disclosed item interaction choices.
fn interaction_view(
    interaction: s::InteractionView,
    targets: &crate::wire_adapter::TargetScope,
    rules: Option<&s::rules::Ruleset>,
) -> p::InteractionView {
    p::InteractionView {
        identification: interaction
            .identification
            .map(|choice| p::IdentificationChoiceView {
                choice: targets.identification_choice(choice.choice),
                classes: choice.classes.into_iter().map(item_class).collect(),
                items: choice
                    .items
                    .into_iter()
                    .map(|item| targets.item(item))
                    .collect(),
            }),
        curse_blocked: interaction
            .curse_blocked
            .into_iter()
            .map(|item| targets.item(item))
            .collect(),
        refused: interaction
            .refused
            .into_iter()
            .map(|refusal| p::ItemRefusalView {
                action: crate::wire_adapter::encode_action(
                    &recorded_action(refusal.work.action()).expect("refused item action"),
                    targets,
                ),
                reason: match refusal.reason {
                    s::ItemRefusal::TooWeak => p::ItemRefusalReason::TooWeak,
                },
            })
            .collect(),
        completed: interaction
            .completed
            .into_iter()
            .map(|completion| {
                crate::wire_adapter::encode_action(
                    &recorded_action(completion.work.action()).expect("completed item action"),
                    targets,
                )
            })
            .collect(),
        slots: interaction.slots.into_iter().map(equipment_slot).collect(),
        // Attached spectators share this ordinary projection. Private advancement
        // operands are available only through the authorized owner query.
        preparation: interaction
            .preparation
            .filter(|progress| !matches!(progress.work, s::Work::Respec { .. }))
            .map(|progress| p::PreparationView {
                action: crate::wire_adapter::encode_action(
                    &recorded_action(progress.work.action()).unwrap(),
                    targets,
                ),
                remaining: progress.remaining,
                active: progress.active,
            }),
        inventory: interaction
            .inventory
            .into_iter()
            .map(|item| p::ItemInteractionView {
                item: targets.item(item.item),
                slot: item.slot.map(equipment_slot),
                equipped_slot: item.equipped_slot.map(|slot| slot.0),
                known_projectile_bonus: item.known_projectile_bonus.map(|bonus| {
                    p::ProjectileBonusView {
                        hit: bonus.hit,
                        damage: bonus.damage,
                    }
                }),
                known_cursed: item.known_cursed,
                known_protected: item.known_protected,
                known_equipment: item.known_equipment.and_then(|equipment| {
                    rules.map(|rules| p::EquipmentView {
                        attack: equipment
                            .attack
                            .as_ref()
                            .map(|attack| crate::creature_view::attack_view(attack, Some(rules))),
                        modifiers: equipment
                            .modifiers
                            .iter()
                            .map(|value| crate::creature_view::modifier(value, rules))
                            .collect(),
                    })
                }),
                portable_light: item.portable_light.map(|light| p::PortableLightView {
                    remaining: light.remaining,
                    lit: light.lit,
                    ignitable: light.ignitable,
                    extinguishable: light.extinguishable,
                }),
                drinkable: item.drinkable,
                edible: item.edible,
                readable: item.readable,
                zappable: item.zappable,
                device_activation: item.device_activation.map(|activation| match activation {
                    s::DeviceActivation::Direction => p::DeviceActivation::Direction,
                    s::DeviceActivation::SelfTarget => p::DeviceActivation::SelfTarget,
                    s::DeviceActivation::DirectionOrSelf => p::DeviceActivation::DirectionOrSelf,
                }),
                charges: item.charges,
            })
            .collect(),
    }
}

/// Shared inputs for adapting the attached actor's combat summary.
struct CombatAdapter<'a> {
    salt: &'a str,
    actor: s::ActorId,
    targets: &'a crate::wire_adapter::TargetScope,
    effect_anchors: &'a std::collections::BTreeMap<p::Position, String>,
}

impl CombatAdapter<'_> {
    fn view(&self, c: s::combat::CombatView, keys: &mut CellKeys) -> p::CombatView {
        let Self {
            salt,
            actor,
            targets,
            effect_anchors,
        } = *self;
        p::CombatView {
            public_plan: c
                .public_plan
                .as_deref()
                .map(|record| crate::public_plan_view::view(record, salt, actor)),
            own_stats: c
                .own_stats
                .map(|facts| crate::creature_view::own_stats(facts.into_owned())),
            hp: c.hp,
            max_hp: c.max_hp,
            preparation_remaining: c.preparation_remaining,
            preparation_active: c.preparation_active,
            sequence: c.sequence.map(|sequence| p::SequenceView {
                completed: sequence.completed,
                total: sequence.total,
                next_strike_remaining: sequence.next_strike_remaining,
                cancel_recovery_remaining: sequence.cancel_recovery_remaining,
            }),
            recovery_remaining: c.recovery_remaining,
            actors: c
                .actors
                .into_iter()
                .map(|(id, hostile, allied, injury)| p::CombatActorView {
                    actor: targets.actor(id),
                    hostile,
                    allied,
                    injury: injury_view(injury),
                })
                .collect(),
            events: c
                .events
                .into_iter()
                .filter_map(|event| combat_event_view(event, targets, effect_anchors))
                .collect(),
            // A goal is shown only when its text maps onto the protocol's
            // message vocabulary; the simulation already validates it.
            goal: c.goal.and_then(|goal| {
                Some(p::GoalView {
                    segments: message_segments(&goal.segments)?,
                    cell: goal.cell.map(|at| keys.key(at)),
                })
            }),
            victory: c.victory,
            dead: c.dead,
            terminal: c.terminal,
        }
    }
}

fn project_boundary_face_styles<T>(
    visible_faces: u8,
    cell_offset: w::Position,
    own_style: Option<u8>,
    open_by_offset: &std::collections::HashMap<w::Position, T>,
    mut cell_style: impl FnMut(&T) -> Option<u8>,
    face_overrides: &mut Vec<p::FaceOverrideView>,
) {
    if visible_faces == 0 {
        return;
    }
    for obs_face in 0..6u8 {
        if visible_faces & (1u8 << obs_face) == 0 {
            continue;
        }
        let Some([dx, dy, dz]) = p::face_normal(obs_face) else {
            continue;
        };
        let front_offset = w::Position {
            x: cell_offset.x + i32::from(dx),
            y: cell_offset.y + i32::from(dy),
            z: cell_offset.z + i32::from(dz),
        };
        let Some(front) = open_by_offset.get(&front_offset) else {
            continue;
        };
        let front_style = cell_style(front);
        if front_style.is_none() || front_style == own_style {
            continue;
        }
        if let Some(existing) = face_overrides.iter_mut().find(|ov| ov.face == obs_face) {
            if !existing.suppress_procedural && existing.surface.is_none() {
                existing.style = front_style;
            }
        } else {
            face_overrides.push(p::FaceOverrideView {
                face: obs_face,
                style: front_style,
                ..Default::default()
            });
        }
    }
    face_overrides.sort_by_key(|ov| ov.face);
}

/// The picture adaptation, taking cell keys from an observer's key memo.
pub(crate) fn observation_keyed(
    view: s::Observation,
    scene: &[w::SightCell],
    keys: &mut CellKeys,
    ready: bool,
    terrain: Terrain,
    mut cell_style: impl FnMut(&s::CellView) -> Option<u8>,
    targets: &crate::wire_adapter::TargetScope,
) -> p::Observation {
    assert_eq!(keys.actor, view.actor.0, "cell keys belong to the observer");
    let plane = view.plane.clone();
    let salt = keys.salt.clone();
    let salt = salt.as_str();
    let effect_anchors = effect_frame_anchors(&view, scene, keys);
    let offset = |position: w::Position| p::Position {
        x: position.x,
        y: position.y,
        z: position.z,
    };
    let rules = view
        .combat
        .as_ref()
        .and_then(|combat| combat.own_stats.as_ref())
        .map(|stats| stats.rules().clone());
    let mut visible_cells = Vec::new();
    let mut ground_items = Vec::new();
    let remembered_charges: std::collections::BTreeMap<_, _> =
        view.remembered_charge_facts.iter().copied().collect();
    let mut remembered_charge_facts = std::collections::BTreeMap::new();
    if !remembered_charges.is_empty() {
        for item in view.inventory.iter().filter(|item| item.identified) {
            if let Some(&charges) = remembered_charges.get(&item.id) {
                remembered_charge_facts.insert(targets.item(item.id), charges);
            }
        }
    }
    let mut visible_actors = Vec::new();
    // 3D scenes hold about a thousand cells; index them once instead of
    // scanning every visible cell for each scene cell.
    let disclosed: std::collections::BTreeMap<_, _> = view
        .visible_cells
        .iter()
        .map(|visible| ((visible.location, visible.frame), visible))
        .collect();
    // Index visible open cells by observer-frame offset once so boundary wall
    // faces bordering a different biome inherit the room they enclose without
    // extra world queries.
    let open_by_offset: std::collections::HashMap<w::Position, &tor_simulation::CellView> = scene
        .iter()
        .filter_map(|cell| {
            let visible = disclosed.get(&(cell.location, cell.rotation))?;
            (!visible.wall).then_some((cell.offset, *visible))
        })
        .collect();
    for cell in scene {
        let Some(&visible) = disclosed.get(&(cell.location, cell.rotation)) else {
            continue;
        };
        let [floor, wall, door_asset] = terrain(cell.location.region);
        let visible_faces = if visible.wall {
            // A portal can show the same location and frame at two different
            // offsets. Each appearance discloses only the faces seen there.
            visible.visible_faces & cell.visible_faces
        } else {
            0
        };
        let own_style = cell_style(visible);
        let mut face_overrides = if visible_faces != 0 && !visible.face_overrides.is_empty() {
            let mut out = Vec::new();
            for (local_face, ov) in &visible.face_overrides {
                let Some(obs_face) = w::local_face_to_observer(*local_face, cell.rotation) else {
                    continue;
                };
                if visible_faces & (1u8 << obs_face) == 0 {
                    continue;
                }
                out.push(p::FaceOverrideView {
                    face: obs_face,
                    style: None,
                    form: ov.form.clone(),
                    surface: ov.surface.clone(),
                    finish: ov.finish.clone(),
                    tone: ov.tone.clone(),
                    marks: ov.marks.clone(),
                    suppress_procedural: ov.suppress_procedural,
                });
            }
            out
        } else {
            Vec::new()
        };
        project_boundary_face_styles(
            visible_faces,
            cell.offset,
            own_style,
            &open_by_offset,
            |front| cell_style(front),
            &mut face_overrides,
        );
        visible_cells.push(p::CellView {
            object_presentation: visible
                .object_presentation
                .as_ref()
                .map(object_presentation),
            lit: visible.lit,
            asset: if visible.wall { wall } else { floor },
            visible_faces,
            face_overrides,
            style: own_style,
            door: visible.door.map(|door| p::DoorView {
                id: targets.door(door.id),
                name: door_appearance(visible.door_secret).0.into(),
                description: door_appearance(visible.door_secret).1.into(),
                open: door.open,
                reachable: visible.door_reachable,
                approaches: visible
                    .door_approaches
                    .iter()
                    .map(|location| keys.key(*location))
                    .collect(),
                asset: door_asset,
            }),
            trap: visible.trap.as_ref().map(|trap| p::TrapView {
                id: targets.trap(trap.id),
                family: trap.family.map(trap_family),
                reachable: trap.reachable,
            }),
            material: visible.material.into(),
            key: keys.key(cell.location),
            position: offset(cell.offset),
            wall: visible.wall,
            place_hint: visible.place_hint,
            stairs_up: view
                .exits
                .iter()
                .any(|exit| exit.location == cell.location && exit.direction == w::Direction::Up),
            stairs_down: view
                .exits
                .iter()
                .any(|exit| exit.location == cell.location && exit.direction == w::Direction::Down),
        });
        for item in view
            .ground_items
            .iter()
            .filter(|item| item.location == cell.location)
        {
            let id = targets.item(item.id);
            if let Some(charges) = remembered_ground_charge(&remembered_charges, item) {
                remembered_charge_facts.insert(id, charges);
            }
            ground_items.push(p::GroundItemView {
                presentation: item.presentation.as_ref().map(object_presentation),
                item: p::ItemView {
                    identity: if item.presentation.is_some() {
                        p::ItemClass::Misc.unknown_identity()
                    } else {
                        item.identity
                            .as_str()
                            .parse()
                            .expect("validated simulation identity")
                    },
                    knowledge: if item.presentation.is_some() {
                        p::ItemKnowledge::default()
                    } else {
                        item_knowledge(item.knowledge)
                    },
                    corpse: item
                        .corpse
                        .as_ref()
                        .filter(|_| item.identified && item.presentation.is_none())
                        .map(|source| corpse_appearance(source, targets)),
                    class: item_class(item.class),
                    quantity: item.quantity,
                    appearance: item.appearance.clone(),
                    identified: item.identified,
                    known_currency: item.known_currency.map(currency_kind),
                    known_supply: item.known_supply.as_ref().map(|value| p::SupplyView {
                        id: value.id.to_string(),
                        name: value.name.clone(),
                    }),
                    description: item.description.clone(),
                    id,
                    name: item.name.clone(),
                    asset: item.asset.clone(),
                },
                position: offset(cell.offset),
                reachable: item.location == view.location,
                supply_reachable: item.supply_reachable,
            });
        }
        for object in view
            .apparent_objects
            .iter()
            .filter(|object| object.location == cell.location)
        {
            ground_items.push(p::GroundItemView {
                presentation: object.presentation.as_ref().map(object_presentation),
                item: p::ItemView {
                    identity: p::ItemClass::Misc.unknown_identity(),
                    knowledge: p::ItemKnowledge::default(),
                    corpse: None,
                    class: item_class(object.appearance.class),
                    quantity: 1,
                    appearance: object.appearance.name.clone(),
                    identified: true,
                    known_currency: None,
                    known_supply: None,
                    description: object.appearance.description.clone(),
                    id: targets.apparent_object(object.subject),
                    name: object.appearance.name.clone(),
                    asset: object.appearance.asset.clone(),
                },
                position: offset(cell.offset),
                reachable: object.location == view.location,
                supply_reachable: false,
            });
        }
        for actor in view
            .visible_actors
            .iter()
            .filter(|actor| actor.location == cell.location)
        {
            visible_actors.push(p::ActorView {
                airborne: actor.presentation.is_none()
                    && actor.disclosure == s::perception::ActorDisclosure::Creature
                    && actor.airborne,
                name: actor
                    .presentation
                    .as_ref()
                    .map_or_else(|| actor.name.clone(), |value| value.name.to_string()),
                gender: if actor.presentation.is_none()
                    && actor.disclosure == s::perception::ActorDisclosure::Creature
                {
                    appearance_gender(actor.gender)
                } else {
                    None
                },
                appearance_seed: actor
                    .presentation
                    .as_ref()
                    .map(|_| p::AppearanceSeed::from_digest([0; 32]))
                    .or_else(|| {
                        (actor.disclosure == s::perception::ActorDisclosure::Creature)
                            .then(|| targets.appearance_seed(actor.id))
                    }),
                description: String::new(),
                id: targets.actor_reference(
                    actor.id,
                    actor
                        .disclosure
                        .reference()
                        .expect("selectable actor disclosure"),
                ),
                position: offset(cell.offset),
                asset: actor.presentation.as_ref().map_or_else(
                    || actor.asset.clone(),
                    |value| value.asset.as_deref().map(str::to_owned),
                ),
                worn: worn_views(&actor.worn),
            });
        }
        if cell.location == view.location && cell.offset != (w::Position { x: 0, y: 0, z: 0 }) {
            visible_actors.push(p::ActorView {
                airborne: view.motion.as_ref().is_some_and(|m| m.airborne),
                name: String::new(),
                gender: appearance_gender(view.gender),
                appearance_seed: Some(targets.appearance_seed(view.actor)),
                description: String::new(),
                id: targets.actor(view.actor),
                position: offset(cell.offset),
                asset: view.asset.clone(),
                worn: worn_views(&view.worn),
            });
        }
    }
    let linked_holds = view
        .linked_holds
        .iter()
        .map(|hold| p::LinkedHold {
            target: targets.hold(hold.id),
            holder: visible_actors
                .iter()
                .any(|actor| actor.id == targets.actor(hold.holder))
                .then(|| targets.actor(hold.holder)),
        })
        .collect();
    p::Observation {
        level_name: None,
        atmosphere: None,
        cell_styles: Vec::new(),
        known_item_uses: view
            .interactions
            .iter()
            .flat_map(|interaction| &interaction.inventory)
            .filter_map(|item| {
                if item.identifies.is_empty()
                    && item.throw_range.is_none()
                    && item.launch_range.is_none()
                {
                    return None;
                }
                let cells = |range: s::weapon_profiles::RangeBands| p::ProjectileRangeView {
                    short_cells: range.short_feet / s::weapon_profiles::PROJECTILE_STEP_FEET,
                    long_cells: range.long_feet / s::weapon_profiles::PROJECTILE_STEP_FEET,
                };
                Some(p::KnownItemUse {
                    item: targets.item(item.item),
                    identifies: item.identifies.iter().copied().map(item_class).collect(),
                    throw_range: item.throw_range.map(cells),
                    launch_range: item.launch_range.map(cells),
                })
            })
            .collect(),
        public_effects: Vec::new(),
        charts: vec![],
        self_appearance: Some(p::CreatureAppearance {
            gender: appearance_gender(view.gender),
            seed: targets.appearance_seed(view.actor),
            asset: view.asset.clone(),
            worn: worn_views(&view.worn),
        }),
        linked_holds,
        interactions: view
            .interactions
            .map(|interaction| interaction_view(interaction, targets, rules.as_deref())),
        combat: view.combat.map(|combat| {
            CombatAdapter {
                salt,
                actor: view.actor,
                targets,
                effect_anchors: &effect_anchors,
            }
            .view(combat, keys)
        }),
        motion: view.motion.map(|m| p::MotionView {
            airborne: m.airborne,
            velocity: m.velocity,
            units_per_cell: 65536,
            displaced: m.displaced,
            impacted: m.impacted,
        }),
        places: vec![],
        actor: p::ActorId(view.actor.0),
        self_target: targets.actor(view.actor),
        tick: view.tick,
        position: p::Position { x: 0, y: 0, z: 0 },
        ready,
        visible_cells,
        remembered_charge_facts: remembered_charge_facts
            .into_iter()
            .map(|(item, charges)| p::RememberedChargeFact { item, charges })
            .collect(),
        ground_items,
        visible_actors,
        inventory: view
            .inventory
            .into_iter()
            .map(|item| p::ItemView {
                identity: item
                    .identity
                    .as_str()
                    .parse()
                    .expect("validated simulation identity"),
                knowledge: item_knowledge(item.knowledge),
                corpse: item
                    .corpse
                    .as_ref()
                    .filter(|_| item.identified)
                    .map(|source| corpse_appearance(source, targets)),
                class: item_class(item.class),
                quantity: item.quantity,
                appearance: item.appearance.clone(),
                identified: item.identified,
                known_currency: item.known_currency.map(currency_kind),
                known_supply: item.known_supply.as_ref().map(|value| p::SupplyView {
                    id: value.id.to_string(),
                    name: value.name.clone(),
                }),
                description: item.description,
                id: targets.item(item.id),
                name: item.name,
                asset: item.asset,
            })
            .collect(),
        plane: plane.map(|plane| plane_view(plane, keys)),
    }
}

/// The observer's plane view in wire form. Plane keys are opaque per
/// observer; echo cells carry their own cell keys, so memory of the other
/// plane lines up when the observer later stands on it.
fn plane_view(
    plane: tor_simulation::planes::PlaneObservation,
    keys: &mut CellKeys,
) -> p::PlaneView {
    let reference =
        |plane: tor_world::PlaneId, known: bool, description: String, keys: &CellKeys| {
            p::PlaneRef {
                key: plane_key(keys.salt(), keys.actor(), plane),
                description,
                known,
            }
        };
    p::PlaneView {
        plane: reference(plane.plane, plane.known, plane.description, keys),
        echoes: plane
            .echoes
            .into_iter()
            .map(|(view, known, description)| p::PlaneEcho {
                plane: reference(view.plane, known, description, keys),
                cells: view
                    .cells
                    .iter()
                    .map(|cell| p::EchoCell {
                        key: keys.key(cell.location),
                        position: p::Position {
                            x: cell.offset.x,
                            y: cell.offset.y,
                            z: cell.offset.z,
                        },
                        wall: cell.wall,
                        material: if cell.wall {
                            cell.material.into()
                        } else {
                            String::new()
                        },
                    })
                    .collect(),
                actors: view
                    .actors
                    .into_iter()
                    .map(|actor| p::EchoActor {
                        position: p::Position {
                            x: actor.offset.x,
                            y: actor.offset.y,
                            z: actor.offset.z,
                        },
                        name: actor.name,
                    })
                    .collect(),
            })
            .collect(),
    }
}

/// An opaque per-observer plane key, derived like cell keys but in its own
/// domain, so it reveals no internal plane identity.
pub fn plane_key(salt: &str, actor: u64, plane: tor_world::PlaneId) -> String {
    use sha1::{Digest, Sha1};
    let mut digest = Sha1::new();
    digest.update(b"plane");
    digest.update(salt.as_bytes());
    digest.update(actor.to_le_bytes());
    digest.update(plane.0.to_le_bytes());
    digest.update(salt.as_bytes());
    cell_key_hex(digest.finalize().into())
}

fn equipment_slot(slot: s::EquipmentSlotView) -> p::EquipmentSlot {
    p::EquipmentSlot {
        id: slot.id.to_string(),
        name: slot.name,
        equipped_phrase: slot.equipped_phrase,
        requires_attack: slot.requires_attack,
    }
}
fn injury_view(injury: s::combat::Injury) -> p::Injury {
    match injury {
        s::combat::Injury::Healthy => p::Injury::Healthy,
        s::combat::Injury::Wounded => p::Injury::Wounded,
        s::combat::Injury::BadlyWounded => p::Injury::BadlyWounded,
        s::combat::Injury::NearDeath => p::Injury::NearDeath,
    }
}

fn strike_prose(prose: s::combat::StrikeProse) -> p::StrikeProse {
    match prose {
        s::combat::StrikeProse::DescribedContact => p::StrikeProse::DescribedContact,
        s::combat::StrikeProse::BiteAttempt => p::StrikeProse::BiteAttempt,
        s::combat::StrikeProse::ObservedBite => p::StrikeProse::ObservedBite,
        s::combat::StrikeProse::NaturalAttack => p::StrikeProse::NaturalAttack,
    }
}

fn combat_event_view(
    event: s::combat::DisclosedCombatEvent,
    targets: &crate::wire_adapter::TargetScope,
    frame_anchors: &std::collections::BTreeMap<p::Position, String>,
) -> Option<p::CombatEventView> {
    combat_event_projection(event, targets, frame_anchors, CombatProjection::Picture)
}

#[derive(Clone, Copy)]
enum CombatProjection {
    Picture,
    // Trusted semantic cache only; the session still applies attachment role.
    Outcome,
}

pub(crate) fn strike_unavailable_reason(
    reason: s::combat::StrikeUnavailableReason,
) -> p::StrikeUnavailableReason {
    match reason {
        s::combat::StrikeUnavailableReason::MeleeOutOfReach => {
            p::StrikeUnavailableReason::MeleeOutOfReach
        }
    }
}

fn combat_event_projection(
    event: s::combat::DisclosedCombatEvent,
    targets: &crate::wire_adapter::TargetScope,
    frame_anchors: &std::collections::BTreeMap<p::Position, String>,
    projection: CombatProjection,
) -> Option<p::CombatEventView> {
    use s::combat::DisclosedCombatEvent as E;
    let id = |actor: s::ActorId| targets.actor(actor);
    Some(match event {
        E::Effect {
            caster,
            caster_reference,
            ability,
            tick,
            timing,
            appearance,
            object,
            visual,
            style,
            delivery,
            cue,
            segments,
        } => {
            let anchors: Vec<_> = segments
                .iter()
                .flatten()
                .map(|at| p::Position {
                    x: at.x,
                    y: at.y,
                    z: at.z,
                })
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .filter_map(|position| {
                    frame_anchors.get(&position).map(|key| p::EffectAnchor {
                        key: key.clone(),
                        position,
                    })
                })
                .collect();
            if anchors.is_empty() {
                return None;
            }
            p::CombatEventView::Effect {
                anchors,
                caster: caster
                    .zip(caster_reference)
                    .map(|(actor, kind)| targets.actor_reference(actor, kind)),
                ability: ability.map(|(id, name)| p::ContentRef {
                    id: id.to_string(),
                    name,
                }),
                tick,
                timing: match timing {
                    s::combat::EffectTiming::Instant => p::EffectTiming::Instant,
                },
                presentation: p::EffectPresentation {
                    form: match appearance {
                        s::combat::EffectAppearance::Bolt => p::EffectAppearance::Bolt,
                        s::combat::EffectAppearance::Missile => p::EffectAppearance::Missile,
                        s::combat::EffectAppearance::Flash => p::EffectAppearance::Flash,
                        s::combat::EffectAppearance::Halo => p::EffectAppearance::Halo,
                        s::combat::EffectAppearance::Cloud => p::EffectAppearance::Cloud,
                        s::combat::EffectAppearance::StatusIndicator => {
                            p::EffectAppearance::StatusIndicator
                        }
                    },
                    visual: match visual {
                        s::rules::EffectVisual::Neutral => p::EffectVisual::Neutral,
                        s::rules::EffectVisual::Flame => p::EffectVisual::Flame,
                        s::rules::EffectVisual::Frost => p::EffectVisual::Frost,
                        s::rules::EffectVisual::Sparks => p::EffectVisual::Sparks,
                        s::rules::EffectVisual::Vapor => p::EffectVisual::Vapor,
                        s::rules::EffectVisual::Radiance => p::EffectVisual::Radiance,
                    },
                    style,
                    object: object.as_ref().map(object_presentation),
                },
                delivery: match delivery {
                    s::combat::EffectDelivery::Ray => p::EffectDelivery::Ray,
                    s::combat::EffectDelivery::Projectile => p::EffectDelivery::Projectile,
                    s::combat::EffectDelivery::Target => p::EffectDelivery::Target,
                    s::combat::EffectDelivery::Area => p::EffectDelivery::Area,
                },
                cue: match cue {
                    s::combat::EffectCue::Neutral => p::EffectCue::Neutral,
                    s::combat::EffectCue::Physical => p::EffectCue::Physical,
                    s::combat::EffectCue::Fire => p::EffectCue::Fire,
                    s::combat::EffectCue::Cold => p::EffectCue::Cold,
                    s::combat::EffectCue::Lightning => p::EffectCue::Lightning,
                    s::combat::EffectCue::Poison => p::EffectCue::Poison,
                    s::combat::EffectCue::Healing => p::EffectCue::Healing,
                    s::combat::EffectCue::Status => p::EffectCue::Status,
                },
                segments: segments
                    .into_iter()
                    .map(|segment| {
                        segment
                            .into_iter()
                            .map(|at| p::Position {
                                x: at.x,
                                y: at.y,
                                z: at.z,
                            })
                            .collect()
                    })
                    .collect(),
            }
        }
        E::UnseenAbility {
            caster,
            target,
            outcome,
            prose,
        } => p::CombatEventView::UnseenAbility {
            caster: caster.map(|actor| targets.contact(actor)),
            target: targets.actor(target),
            outcome: crate::creature_view::outcome_status(outcome),
            prose: prose.map(strike_prose),
        },
        E::AnonymousAbility {
            caster,
            caster_reference,
            target,
            target_reference,
            outcome,
            prose,
        } => p::CombatEventView::AnonymousAbility {
            caster: caster
                .zip(caster_reference)
                .map(|(actor, kind)| targets.actor_reference(actor, kind)),
            target: target
                .zip(target_reference)
                .map(|(actor, kind)| targets.actor_reference(actor, kind)),
            outcome: crate::creature_view::outcome_status(outcome),
            prose: prose.map(strike_prose),
        },
        E::EscapeResolved { hold, success } => p::CombatEventView::EscapeResolved {
            hold: targets.hold(hold),
            success,
        },
        E::Ability {
            caster,
            caster_reference,
            target,
            target_reference,
            id: ability_id,
            name,
            outcome,
            strike,
            prose,
        } => p::CombatEventView::Ability {
            caster: caster
                .zip(caster_reference)
                .map(|(actor, kind)| targets.actor_reference(actor, kind)),
            target: target
                .zip(target_reference)
                .map(|(actor, kind)| targets.actor_reference(actor, kind)),
            ability: p::ContentRef {
                id: ability_id.to_string(),
                name,
            },
            outcome: crate::creature_view::outcome_status(outcome),
            strike,
            prose: prose.map(strike_prose),
        },
        E::StrikeUnavailable {
            caster,
            strike,
            reason,
        } => p::CombatEventView::StrikeUnavailable {
            caster: id(caster),
            strike,
            reason: match projection {
                CombatProjection::Picture => None,
                CombatProjection::Outcome => reason.map(strike_unavailable_reason),
            },
        },
        E::Condition {
            id,
            name,
            bear_trap,
        } => p::CombatEventView::Condition {
            condition: p::ContentRef {
                id: id.to_string(),
                name,
            },
            bear_trap,
        },
        E::Interrupted { actor } => p::CombatEventView::Interrupted { actor: id(actor) },
        E::Died {
            actor,
            reference,
            cause,
        } => p::CombatEventView::Died {
            actor: targets.actor_reference(actor, reference),
            cause: match cause {
                s::combat::DeathCause::Injury => p::DeathCause::Injury,
                s::combat::DeathCause::Starvation => p::DeathCause::Starvation,
            },
        },
    })
}

/// One observer's salted cell keys from its recent derivations. A key is a
/// pure function of the salt, the observer and the location, so reusing one
/// is exact; only locations used in the last two derivations are kept.
#[derive(Debug, Default)]
pub(crate) struct CellKeys {
    salt: String,
    actor: u64,
    generation: u64,
    keys: std::collections::HashMap<
        w::Location,
        (u64, String),
        std::hash::BuildHasherDefault<CellHasher>,
    >,
}

/// Unkeyed multiply-rotate hashing (the "Fx" scheme) for the cell key memo.
/// Its keys are one observer's own visible cells, and the memo is only probed
/// and pruned, never iterated into output, so a keyed hash buys nothing here.
#[derive(Clone, Copy, Default)]
pub(crate) struct CellHasher(u64);
impl CellHasher {
    const SEED: u64 = 0xf135_7aea_2e62_a9c5;
    fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(Self::SEED);
    }
}
impl std::hash::Hasher for CellHasher {
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.add(u64::from_le_bytes(word));
        }
    }
    fn write_u64(&mut self, value: u64) {
        self.add(value);
    }
    fn write_i32(&mut self, value: i32) {
        self.add(u64::from(value as u32));
    }
    fn finish(&self) -> u64 {
        self.0
    }
}

#[cfg(test)]
thread_local! {
    static REUSED_CELL_KEYS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static VERIFYING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl CellKeys {
    /// An empty memo: every key is derived.
    pub(crate) fn fresh(salt: &str, actor: u64) -> Self {
        Self {
            salt: salt.to_owned(),
            actor,
            generation: 0,
            keys: Default::default(),
        }
    }

    /// The memo to use for this observer, kept only if it was made for the
    /// same salt and observer. Each call starts a new generation.
    pub(crate) fn resume(memo: Option<Self>, salt: &str, actor: u64) -> Self {
        let mut keys = memo
            .filter(|memo| memo.salt == salt && memo.actor == actor)
            .unwrap_or_else(|| Self::fresh(salt, actor));
        keys.generation += 1;
        let oldest = keys.generation - 1;
        keys.keys.retain(|_, (used, _)| *used >= oldest);
        keys
    }

    pub(crate) fn key(&mut self, location: w::Location) -> String {
        let generation = self.generation;
        if let Some((used, key)) = self.keys.get_mut(&location) {
            *used = generation;
            #[cfg(test)]
            {
                if !VERIFYING.with(std::cell::Cell::get) {
                    REUSED_CELL_KEYS.with(|count| count.set(count.get() + 1));
                }
                assert_eq!(
                    *key,
                    cell_key(&self.salt, self.actor, location),
                    "a reused cell key must equal the derived key"
                );
            }
            return key.clone();
        }
        let key = cell_key(&self.salt, self.actor, location);
        self.keys.insert(location, (generation, key.clone()));
        key
    }

    pub(crate) fn salt(&self) -> &str {
        &self.salt
    }

    pub(crate) fn actor(&self) -> u64 {
        self.actor
    }

    #[cfg(test)]
    pub(crate) fn reused_count() -> usize {
        REUSED_CELL_KEYS.with(|count| count.get())
    }

    /// Runs a test-build verification without counting its reuses.
    #[cfg(test)]
    pub(crate) fn verifying<T>(verify: impl FnOnce() -> T) -> T {
        let was = VERIFYING.with(|flag| flag.replace(true));
        let verified = verify();
        VERIFYING.with(|flag| flag.set(was));
        verified
    }
}

pub fn cell_key(salt: &str, actor: u64, location: w::Location) -> String {
    use sha1::{Digest, Sha1};
    let mut digest = Sha1::new();
    digest.update(salt.as_bytes());
    digest.update(actor.to_le_bytes());
    digest.update(location.region.0.to_le_bytes());
    for coordinate in [
        location.position.x,
        location.position.y,
        location.position.z,
    ] {
        digest.update(coordinate.to_le_bytes());
    }
    digest.update(salt.as_bytes());
    cell_key_hex(digest.finalize().into())
}

fn cell_key_hex(digest: [u8; 20]) -> String {
    tor_protocol::lower_hex(&digest)
}

#[cfg(test)]
mod cell_key_tests {
    use super::*;

    fn at(x: i32) -> w::Location {
        w::Location {
            region: w::RegionId(3),
            position: w::Position { x, y: 2, z: 0 },
        }
    }

    #[test]
    fn the_cell_memo_hash_separates_every_nearby_cell_and_region() {
        use std::hash::BuildHasher;
        let hasher = std::hash::BuildHasherDefault::<CellHasher>::default();
        let mut seen = std::collections::BTreeSet::new();
        for region in 1..=3 {
            for x in -6..=6 {
                for y in -6..=6 {
                    for z in -1..=1 {
                        let location = w::Location {
                            region: w::RegionId(region),
                            position: w::Position { x, y, z },
                        };
                        assert!(seen.insert(hasher.hash_one(location)), "{location:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn cell_key_memo_reuses_exact_keys_for_two_generations_of_one_observer() {
        let start = CellKeys::reused_count();
        let mut keys = CellKeys::resume(None, "salt", 7);
        assert_eq!(keys.key(at(1)), cell_key("salt", 7, at(1)));
        assert_eq!(keys.key(at(2)), cell_key("salt", 7, at(2)));
        assert_eq!(
            CellKeys::reused_count(),
            start,
            "first derivation reuses nothing"
        );
        // The next derivation finds both keys; one of them goes unused.
        let mut keys = CellKeys::resume(Some(keys), "salt", 7);
        assert_eq!(keys.key(at(1)), cell_key("salt", 7, at(1)));
        assert_eq!(CellKeys::reused_count(), start + 1);
        // Two derivations later, a key unused since the first is gone.
        let keys = CellKeys::resume(Some(keys), "salt", 7);
        let keys = CellKeys::resume(Some(keys), "salt", 7);
        assert!(!keys.keys.contains_key(&at(2)), "stale keys are dropped");
        assert!(
            !keys.keys.contains_key(&at(1)),
            "keys unused for two derivations are dropped"
        );
        // Another observer or salt never sees this memo.
        let mut keys = CellKeys::resume(None, "salt", 7);
        keys.key(at(1));
        let mut other = CellKeys::resume(Some(keys), "salt", 8);
        assert_eq!(other.key(at(1)), cell_key("salt", 8, at(1)));
        let mut resalted = CellKeys::resume(Some(other), "pepper", 8);
        assert_eq!(resalted.key(at(1)), cell_key("pepper", 8, at(1)));
        assert_eq!(
            CellKeys::reused_count(),
            start + 1,
            "no key crossed observers or salts"
        );
    }

    #[test]
    fn cell_key_preserves_salted_sha1_derivation_and_lowercase_encoding() {
        // Independent SHA1 goldens from Python hashlib over literal preimages:
        // UTF-8 salt || little-endian u64 actor, u64 region, i32 x/y/z || salt.
        // Keep literals: calculating expectations through cell_key would hide
        // changes to input order, widths, signedness, salt placement, or case.
        let cases = [
            (
                "",
                0,
                0,
                0,
                0,
                0,
                "40bf0c6cf2807a6e3c7a97fbd25244690e752b26",
            ),
            (
                "cell-salt",
                1,
                2,
                3,
                4,
                5,
                "1e0d8f587feafd247f49acdeea92ee2237bfa1fe",
            ),
            (
                "other-salt",
                1,
                2,
                3,
                4,
                5,
                "ff6352e7ad7b7c9d942eb092ba68de3c662f30c5",
            ),
            (
                "cell-salt",
                2,
                2,
                3,
                4,
                5,
                "78f3d58bd2fbda1bbc8ccb829c9f0ed3b5e7a837",
            ),
            (
                "cell-salt",
                1,
                3,
                3,
                4,
                5,
                "83411d236d101f4df6befa926438c3e0ed9b72e1",
            ),
            (
                "cell-salt",
                1,
                2,
                -3,
                4,
                5,
                "06051691fa62e9ecfe2d7f9f665b15616d817317",
            ),
            (
                "cell-salt",
                1,
                2,
                3,
                -4,
                5,
                "4401fccf6b7067aebd8fe844fd150c8ccfc6999c",
            ),
            (
                "cell-salt",
                1,
                2,
                3,
                4,
                -5,
                "0ac22f5e8ebec36d2f94ada59321a961656d874f",
            ),
            (
                "salt\0雪",
                0x0123_4567_89ab_cdef,
                0xfedc_ba98_7654_3210,
                i32::MIN,
                -1,
                i32::MAX,
                "64d8861c647fbe5c83178a4805e46dea3f5cb07c",
            ),
            (
                "",
                u64::MAX,
                u64::MAX,
                i32::MAX,
                i32::MIN,
                0,
                "c2aabc2125a3722321444b722a299db4214d7813",
            ),
        ];
        for (salt, actor, region, x, y, z, expected) in cases {
            let location = w::Location {
                region: w::RegionId(region),
                position: w::Position { x, y, z },
            };
            assert_eq!(
                cell_key(salt, actor, location),
                expected,
                "{salt:?}, {actor}, {location:?}"
            );
        }
    }

    #[test]
    fn cell_key_hex_matches_reference_format_for_every_byte_at_every_position() {
        for first in 0..=u8::MAX {
            let mut next = first;
            let digest = std::array::from_fn(|_| {
                let byte = next;
                next = next.wrapping_add(1);
                byte
            });
            // An independent oracle, not the shared encoder under test elsewhere.
            #[allow(clippy::format_collect)]
            let expected: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
            assert_eq!(cell_key_hex(digest), expected, "digest starting at {first}");
        }
    }
}

fn currency_kind(currency: s::CurrencyKind) -> p::CurrencyKind {
    match currency {
        s::CurrencyKind::Gold => p::CurrencyKind::Gold,
    }
}

/// Visible equipment, already in the simulation's canonical order.
fn worn_views(worn: &[s::WornView]) -> Vec<p::WornView> {
    worn.iter()
        .map(|w| p::WornView {
            slot: w.slot.as_str().to_owned(),
            occurrence: w.occurrence,
            class: item_class(w.class),
            appearance: w.appearance.clone(),
            asset: w.asset.clone(),
            ranged: w.ranged,
        })
        .collect()
}

macro_rules! item_class_conversions {
    ($($class:ident),+ $(,)?) => {
        pub(crate) fn item_class(class: s::ItemClass) -> p::ItemClass {
            match class {
                $(s::ItemClass::$class => p::ItemClass::$class,)+
            }
        }

        pub(crate) fn simulation_item_class(class: p::ItemClass) -> s::ItemClass {
            match class {
                $(p::ItemClass::$class => s::ItemClass::$class,)+
            }
        }
    };
}
item_class_conversions!(
    Misc, Weapon, Armor, Potion, Food, Corpse, Tool, Amulet, Ring, Scroll, Spellbook, Wand, Coin,
    Gem,
);

#[cfg(test)]
mod ability_journal_tests {
    #[test]
    fn arbitrary_content_ids_preserve_action_and_preparation_identity() {
        let id = tor_simulation::content_ids::AbilityId::new("fixture_ability").unwrap();
        let action = crate::actions::Action::UseAbility {
            id: id.clone(),
            invocation: crate::actions::AbilityInvocation {
                aim: crate::actions::AbilityAim::ActorTarget {
                    target: tor_simulation::ActorId(2),
                },
                weapon: crate::actions::WeaponSelection::Default,
            },
            supplies: Default::default(),
        };
        assert_eq!(
            super::work(&action),
            Some(tor_simulation::Work::UseAbility {
                id: id.clone(),
                invocation: tor_simulation::abilities::AbilityInvocation {
                    aim: tor_simulation::abilities::AbilityAim::ActorTarget {
                        target: tor_simulation::ActorId(2)
                    },
                    weapon: tor_simulation::abilities::WeaponSelection::Default
                },
                supplies: Default::default(),
            })
        );
        assert_eq!(super::recorded_action(super::action(&action)), Some(action));
        let reference = tor_simulation::perception::ActorReferenceKind::Creature;
        let event = super::event(tor_simulation::OutcomeKind::AbilityStarted {
            reference,
            id: id.clone(),
            name: "Fixture Ability".into(),
            target: tor_simulation::ActorId(2),
        });
        assert_eq!(
            event,
            crate::journal::Event::AbilityStarted {
                reference,
                id,
                name: "Fixture Ability".into(),
                target: tor_protocol::ActorId(2)
            }
        );
    }
}

#[cfg(test)]
mod ordered_strike_privacy_tests {
    use super::*;

    #[test]
    fn generic_picture_drops_private_strike_reason_before_transport() {
        let caster = s::ActorId(1);
        let scope = crate::wire_adapter::TargetScope::new(uuid::Uuid::nil(), caster);
        let event = s::combat::DisclosedCombatEvent::StrikeUnavailable {
            caster,
            strike: 1,
            reason: Some(s::combat::StrikeUnavailableReason::MeleeOutOfReach),
        };
        let anchors = Default::default();
        let picture = combat_event_view(event.clone(), &scope, &anchors).unwrap();
        let outcome =
            combat_event_projection(event, &scope, &anchors, CombatProjection::Outcome).unwrap();
        assert_eq!(
            picture,
            p::CombatEventView::StrikeUnavailable {
                caster: scope.actor(caster),
                strike: 1,
                reason: None,
            }
        );
        assert_eq!(
            outcome,
            p::CombatEventView::StrikeUnavailable {
                caster: scope.actor(caster),
                strike: 1,
                reason: Some(p::StrikeUnavailableReason::MeleeOutOfReach),
            }
        );
    }

    #[test]
    fn ordered_strikes_disclosure_maps_actual_ordinal_without_hidden_source_facts() {
        let scope = crate::wire_adapter::TargetScope::new(uuid::Uuid::nil(), s::ActorId(1));
        for caster in [None, Some(s::ActorId(2))] {
            let view = combat_event_view(
                s::combat::DisclosedCombatEvent::Ability {
                    caster,
                    caster_reference: caster.map(|_| s::perception::ActorReferenceKind::Creature),
                    target: Some(s::ActorId(1)),
                    target_reference: Some(s::perception::ActorReferenceKind::Creature),
                    id: s::content_ids::AbilityId::new("triple_strike").unwrap(),
                    name: "Triple Strike".into(),
                    outcome: s::abilities::OutcomeStatus::Miss,
                    strike: Some(1),
                    prose: None,
                },
                &scope,
                &Default::default(),
            )
            .unwrap();
            let value = serde_json::to_value(view).unwrap();
            assert_eq!(value["strike"], 1);
            assert_eq!(
                value["caster"],
                serde_json::to_value(caster.map(|id| scope.actor(id))).unwrap()
            );
            for key in [
                "total",
                "check",
                "tokens",
                "plan",
                "intention",
                "actor",
                "origin",
            ] {
                assert!(value.get(key).is_none(), "private {key}");
            }
        }
    }
}

fn step_direction(direction: a::Direction) -> s::abilities::StepDirection {
    match direction {
        a::Direction::North => s::abilities::StepDirection::North,
        a::Direction::East => s::abilities::StepDirection::East,
        a::Direction::South => s::abilities::StepDirection::South,
        a::Direction::West => s::abilities::StepDirection::West,
        a::Direction::NorthEast => s::abilities::StepDirection::NorthEast,
        a::Direction::SouthEast => s::abilities::StepDirection::SouthEast,
        a::Direction::SouthWest => s::abilities::StepDirection::SouthWest,
        a::Direction::NorthWest => s::abilities::StepDirection::NorthWest,
        a::Direction::Up => s::abilities::StepDirection::Up,
        a::Direction::Down => s::abilities::StepDirection::Down,
    }
}

fn recorded_step_direction(direction: s::abilities::StepDirection) -> a::Direction {
    match direction {
        s::abilities::StepDirection::North => a::Direction::North,
        s::abilities::StepDirection::East => a::Direction::East,
        s::abilities::StepDirection::South => a::Direction::South,
        s::abilities::StepDirection::West => a::Direction::West,
        s::abilities::StepDirection::NorthEast => a::Direction::NorthEast,
        s::abilities::StepDirection::SouthEast => a::Direction::SouthEast,
        s::abilities::StepDirection::SouthWest => a::Direction::SouthWest,
        s::abilities::StepDirection::NorthWest => a::Direction::NorthWest,
        s::abilities::StepDirection::Up => a::Direction::Up,
        s::abilities::StepDirection::Down => a::Direction::Down,
    }
}

pub fn device_aim(aim: a::DeviceAim) -> s::DeviceAim {
    match aim {
        a::DeviceAim::Direction { direction } => s::DeviceAim::Direction {
            direction: step_direction(direction),
        },
        a::DeviceAim::SelfTarget {} => s::DeviceAim::SelfTarget {},
        a::DeviceAim::Cell { offset } => s::DeviceAim::Cell { offset },
    }
}
pub fn recorded_device_aim(aim: s::DeviceAim) -> a::DeviceAim {
    match aim {
        s::DeviceAim::Direction { direction } => a::DeviceAim::Direction {
            direction: recorded_step_direction(direction),
        },
        s::DeviceAim::SelfTarget {} => a::DeviceAim::SelfTarget {},
        s::DeviceAim::Cell { offset } => a::DeviceAim::Cell { offset },
    }
}
pub fn requested_device_aim(aim: p::DeviceAim) -> a::DeviceAim {
    match aim {
        p::DeviceAim::Direction { direction } => a::DeviceAim::Direction {
            direction: requested_direction(direction),
        },
        p::DeviceAim::SelfTarget {} => a::DeviceAim::SelfTarget {},
        p::DeviceAim::Cell { offset } => a::DeviceAim::Cell { offset },
    }
}
pub fn wire_device_aim(aim: a::DeviceAim) -> p::DeviceAim {
    match aim {
        a::DeviceAim::Direction { direction } => p::DeviceAim::Direction {
            direction: wire_direction(direction),
        },
        a::DeviceAim::SelfTarget {} => p::DeviceAim::SelfTarget {},
        a::DeviceAim::Cell { offset } => p::DeviceAim::Cell { offset },
    }
}

pub(crate) fn item_knowledge(value: s::ItemKnowledge) -> p::ItemKnowledge {
    p::ItemKnowledge {
        buc: match value.buc {
            s::BucStatus::Unknown => p::BucStatus::Unknown,
            s::BucStatus::Uncursed => p::BucStatus::Uncursed,
            s::BucStatus::Cursed => p::BucStatus::Cursed,
        },
        enchantments: p::KnownEnchantments {
            hit: value.enchantments.hit,
            damage: value.enchantments.damage,
            armor: value.enchantments.armor,
            potency: value.enchantments.potency,
        },
        condition: p::KnownItemCondition {
            corrosion: value.condition.corrosion,
            armor_deterioration: value.condition.armor_deterioration,
            protected: value.condition.protected,
        },
    }
}

#[cfg(test)]
mod spatial_effect_adapter_tests {
    use super::*;

    #[test]
    fn spatial_effect_adapter_keeps_disclosed_frame_and_opaque_source() {
        let scope = crate::wire_adapter::TargetScope::new(uuid::Uuid::from_u128(19), s::ActorId(1));
        let event = combat_event_view(
            s::combat::DisclosedCombatEvent::Effect {
                caster: Some(s::ActorId(2)),
                caster_reference: Some(s::perception::ActorReferenceKind::Creature),
                ability: Some((
                    s::content_ids::AbilityId::new("basic_melee").unwrap(),
                    "Strike".into(),
                )),
                tick: 7,
                timing: s::combat::EffectTiming::Instant,
                appearance: s::combat::EffectAppearance::Flash,
                object: None,
                visual: s::rules::EffectVisual::Neutral,
                style: None,
                delivery: s::combat::EffectDelivery::Target,
                cue: s::combat::EffectCue::Physical,
                segments: vec![vec![w::Position { x: -2, y: 3, z: 1 }]],
            },
            &scope,
            &std::collections::BTreeMap::from([(
                p::Position { x: -2, y: 3, z: 1 },
                "a".repeat(40),
            )]),
        )
        .unwrap();
        let value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["type"], "effect");
        assert_eq!(
            value["caster"],
            serde_json::to_value(scope.actor(s::ActorId(2))).unwrap()
        );
        assert_eq!(value["tick"], "7");
        assert_eq!(
            value["segments"],
            serde_json::json!([[{"x":-2,"y":3,"z":1}]])
        );
        assert!(!value.to_string().contains("region"));
        assert_eq!(
            serde_json::from_value::<p::CombatEventView>(value).unwrap(),
            event
        );
    }
}

#[cfg(test)]
mod boundary_face_style_tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn dividing_wall_inherits_neighbor_room_style_per_exposed_face_only() {
        let wall_offset = w::Position { x: 0, y: 0, z: 0 };
        // face 0 = -x (own style 0), face 1 = +x (neighbor style 1),
        // face 3 = +y (neighbor style 2, hidden).
        let mut open = HashMap::new();
        open.insert(w::Position { x: 1, y: 0, z: 0 }, Some(1u8));
        open.insert(w::Position { x: -1, y: 0, z: 0 }, Some(0u8));
        open.insert(w::Position { x: 0, y: 1, z: 0 }, Some(2u8));

        // Faces 0 (-x) and 1 (+x) are visible; face 3 (+y) is NOT visible.
        let visible_faces = (1u8 << 0) | (1u8 << 1);
        let mut overrides = Vec::new();
        project_boundary_face_styles(
            visible_faces,
            wall_offset,
            Some(0),
            &open,
            |&style| style,
            &mut overrides,
        );
        assert_eq!(overrides.len(), 1);
        assert_eq!(overrides[0].face, 1);
        assert_eq!(overrides[0].style, Some(1));
    }

    #[test]
    fn explicit_surface_or_suppressed_override_preserves_own_substrate() {
        let wall_offset = w::Position { x: 0, y: 0, z: 0 };
        // face 0 = -x, face 1 = +x, face 3 = +y
        let mut open = HashMap::new();
        open.insert(w::Position { x: -1, y: 0, z: 0 }, Some(1u8));
        open.insert(w::Position { x: 1, y: 0, z: 0 }, Some(1u8));
        open.insert(w::Position { x: 0, y: 1, z: 0 }, Some(1u8));

        let visible_faces = (1u8 << 0) | (1u8 << 1) | (1u8 << 3);
        let mut overrides = vec![
            // Face 0 (-x): excavated cut surface -> must NOT inherit neighbor style.
            p::FaceOverrideView {
                face: 0,
                surface: Some("shell.cut".into()),
                ..Default::default()
            },
            // Face 1 (+x): procedural suppressed -> must NOT inherit neighbor style.
            p::FaceOverrideView {
                face: 1,
                suppress_procedural: true,
                ..Default::default()
            },
            // Face 3 (+y): mark-only override (no surface, not suppressed) -> SHOULD inherit style.
            p::FaceOverrideView {
                face: 3,
                marks: vec!["chisel".into()],
                ..Default::default()
            },
        ];
        project_boundary_face_styles(
            visible_faces,
            wall_offset,
            Some(0),
            &open,
            |&style| style,
            &mut overrides,
        );
        assert_eq!(overrides.len(), 3);
        assert_eq!(overrides[0].style, None);
        assert_eq!(overrides[1].style, None);
        assert_eq!(overrides[2].style, Some(1));
        assert_eq!(overrides[2].marks, vec!["chisel"]);
    }
}

pub(crate) use outcomes::{prepared_operand_label, singular_landing_label, transfer_label};
