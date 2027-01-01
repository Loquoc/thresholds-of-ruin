use super::*;

/// Every sentence a player could be told, once each, so that a wording change
/// is a decision and a new fact needs words of its own.
#[test]
fn each_perception_keeps_its_own_words() {
    use Perceived as P;
    let heard = |sound, way| P::Heard { sound, way };
    let magic = |sound, nearby, distorted| P::MagicSound {
        sound,
        nearby,
        distorted,
    };
    let creature = |reaction| P::Creature {
        name: "vault imp".into(),
        reaction,
    };
    let opened = |beneath, seen, distorted| P::TrapdoorOpened {
        beneath,
        seen,
        distorted,
    };
    let cases = [
        (
            heard(HeardNoise::Footsteps, SoundWay::North),
            "You hear footsteps to the north.",
        ),
        (
            heard(HeardNoise::Fighting, SoundWay::NorthEast),
            "You hear fighting to the northeast.",
        ),
        (
            heard(HeardNoise::DoorOpening, SoundWay::East),
            "You hear a door open to the east.",
        ),
        (
            heard(HeardNoise::DoorClosing, SoundWay::SouthEast),
            "You hear a door close to the southeast.",
        ),
        (
            heard(HeardNoise::Cry, SoundWay::South),
            "You hear a cry to the south.",
        ),
        (
            heard(HeardNoise::Cry, SoundWay::SouthWest),
            "You hear a cry to the southwest.",
        ),
        (
            heard(HeardNoise::Cry, SoundWay::West),
            "You hear a cry to the west.",
        ),
        (
            heard(HeardNoise::Cry, SoundWay::NorthWest),
            "You hear a cry to the northwest.",
        ),
        (
            heard(HeardNoise::Cry, SoundWay::Above),
            "You hear a cry above.",
        ),
        (
            heard(HeardNoise::Cry, SoundWay::Below),
            "You hear a cry below.",
        ),
        (
            heard(HeardNoise::Cry, SoundWay::Nearby),
            "You hear a cry nearby.",
        ),
        (
            heard(HeardNoise::Ability, SoundWay::East),
            "You hear a strange noise to the east.",
        ),
        (
            heard(HeardNoise::Crumbling, SoundWay::West),
            "You hear something crumble to the west.",
        ),
        (
            magic(MagicVoice::Laughter, true, false),
            "You hear a burst of laughter nearby.",
        ),
        (
            magic(MagicVoice::Laughter, true, true),
            "You hear teapots cackling nearby.",
        ),
        (
            magic(MagicVoice::Wail, false, false),
            "You hear a drawn-out wail in the distance.",
        ),
        (
            magic(MagicVoice::Wail, false, true),
            "You hear a choir of tea kettles wailing in the distance.",
        ),
        (
            P::HandsCharged {
                seen: true,
                distorted: false,
            },
            "Your hands begin to glow red.",
        ),
        (
            P::HandsCharged {
                seen: true,
                distorted: true,
            },
            "Your hands glow a color you can't quite name.",
        ),
        (
            P::HandsCharged {
                seen: false,
                distorted: false,
            },
            "Your hands begin to tingle.",
        ),
        (
            P::HandsCharged {
                seen: false,
                distorted: true,
            },
            "Your hands tingle as if they were full of tiny bells.",
        ),
        (
            creature(CreatureReaction::Appeared),
            "The vault imp appears.",
        ),
        (
            creature(CreatureReaction::Stopped),
            "The vault imp stops short.",
        ),
        (
            creature(CreatureReaction::Confused),
            "The vault imp reels in confusion.",
        ),
        (
            creature(CreatureReaction::Fled),
            "The vault imp recoils and flees.",
        ),
        (
            P::Recognized {
                name: "potion of poison".into(),
            },
            "You recognize the potion of poison.",
        ),
        (P::NothingHappened {}, "Nothing seems to happen."),
        (P::StrengthReturned {}, "You feel your strength return."),
        (P::SightReturned {}, "Your sight returns."),
        (P::WokeUp {}, "You wake up."),
        (
            P::SlidOffCreature {},
            "You slide off the creature beneath you.",
        ),
        (P::RoomLit {}, "The room lights up."),
        (P::FigureChanged {}, "You see a figure change shape."),
        (
            P::Bitten {
                by: Some("jackal".into()),
            },
            "The jackal bites you.",
        ),
        (P::Bitten { by: None }, "You feel a sharp bite."),
        (P::Resisted {}, "You resist an effect of the attack."),
        (P::Weakened {}, "You feel weaker."),
        (
            P::ArmorCorroded {
                name: Some("mail".into()),
            },
            "Your mail rusts.",
        ),
        (P::ArmorCorroded { name: None }, "Your armor deteriorates."),
        (
            P::StepBlocked {
                by: StepObstacle::Wall,
            },
            "A wall blocks your step.",
        ),
        (
            P::StepBlocked {
                by: StepObstacle::ClosedDoor,
            },
            "A closed door blocks your step.",
        ),
        (
            P::BearTrap {
                result: BearTrapStruggle::Free,
            },
            "You break free of the bear trap.",
        ),
        (
            P::BearTrap {
                result: BearTrapStruggle::HeldByAnother,
            },
            "You break free of one bear trap, but another still holds you.",
        ),
        (
            P::BearTrap {
                result: BearTrapStruggle::Held,
            },
            "You struggle, but the bear trap still holds you.",
        ),
        (opened(true, true, false), "A trapdoor opens beneath you."),
        (
            opened(true, true, true),
            "The floor seems to melt beneath you.",
        ),
        (
            opened(true, false, false),
            "The floor drops away beneath you.",
        ),
        (
            opened(true, false, true),
            "The floor drops away beneath you.",
        ),
        (opened(false, true, false), "A trapdoor opens."),
        (opened(false, true, true), "The floor seems to fold open."),
        (
            P::FellThroughTrapdoor {
                seen: true,
                distorted: false,
            },
            "You fall through the trapdoor.",
        ),
        (
            P::FellThroughTrapdoor {
                seen: false,
                distorted: false,
            },
            "You feel yourself falling.",
        ),
        (
            P::FellThroughTrapdoor {
                seen: true,
                distorted: true,
            },
            "Your stomach lurches as you tumble downward.",
        ),
        (
            P::FellThroughTrapdoor {
                seen: false,
                distorted: true,
            },
            "Your stomach lurches as you tumble downward.",
        ),
        (P::SomeoneFell {}, "You see someone fall."),
        (
            P::Teleported {
                seen: true,
                distorted: false,
            },
            "You suddenly find yourself somewhere else.",
        ),
        (
            P::Teleported {
                seen: true,
                distorted: true,
            },
            "The world seems to blink, and you're somewhere else.",
        ),
        (
            P::Teleported {
                seen: false,
                distorted: false,
            },
            "You feel a sudden jolt as you're whisked away.",
        ),
        (
            P::Teleported {
                seen: false,
                distorted: true,
            },
            "You feel a sudden jolt as you're whisked away.",
        ),
    ];
    for (perceived, expected) in cases {
        assert_eq!(text(&perceived), expected, "{perceived:?}");
    }
    for (effect, plain, strange) in [
        (
            ReadingEffect::WeaponGlowed,
            "A brief glow runs along your weapon.",
            "Your weapon flashes a checkerboard of colors.",
        ),
        (
            ReadingEffect::ArmorGlowed,
            "Your armor glows for a moment.",
            "Your armor ripples with impossible stripes.",
        ),
        (
            ReadingEffect::ArmorSheen,
            "A faint sheen settles over your armor.",
            "Your armor shimmers like a soap bubble.",
        ),
        (
            ReadingEffect::WeightLifted,
            "You feel a weight lift.",
            "It feels as if a tiny knot untied itself.",
        ),
        (
            ReadingEffect::Drowsy,
            "A wave of drowsiness overtakes you.",
            "It feels as if your thoughts are sinking into a pillow.",
        ),
        (
            ReadingEffect::GroundShifted,
            "You feel a sudden shift beneath your feet.",
            "It feels as if the floor skipped a beat.",
        ),
        (
            ReadingEffect::NothingMapped,
            "The scroll reveals no new terrain.",
            "A familiar maze goes around in your head.",
        ),
        (
            ReadingEffect::LevelMapped,
            "You sense the layout of the level.",
            "A maze clicks into place in your head.",
        ),
        (
            ReadingEffect::FoodSensed,
            "You sense where food lies.",
            "An imaginary dinner bell points the way to food.",
        ),
        (
            ReadingEffect::Unease,
            "You feel a sudden jolt of unease.",
            "You feel an itch of unease crawl up your spine.",
        ),
    ] {
        let reading = |distorted| text(&P::Reading { effect, distorted });
        assert_eq!(reading(false), plain);
        assert_eq!(reading(true), strange);
    }
}

#[test]
fn identification_names_the_item_as_it_was_and_as_it_is() {
    let identified = |before: &str, item, unprotected| {
        text(&Perceived::Identified {
            before: before.into(),
            item,
            unprotected,
        })
    };
    let wand =
        |charges| OutcomeName::physical("wand of sparks".into(), ItemKnowledge::default(), charges);
    assert_eq!(
        identified("ivory wand", wand(Some(3)), false),
        "You identify the ivory wand: wand of sparks [charges: 3]."
    );
    // A spectator learns only the kind.
    let mut public = wand(Some(3));
    public.clear_private_facts();
    assert_eq!(
        identified("ivory wand", public.clone(), false),
        "You identify the ivory wand: wand of sparks."
    );
    assert_eq!(
        identified("wand of sparks", public, false),
        "You identify the wand of sparks."
    );
    let mail = OutcomeName::physical("chain mail".into(), ItemKnowledge::default(), None);
    assert_eq!(
        identified("chain mail", mail, true),
        "You identify the chain mail: chain mail (not rust protected)."
    );
}

#[test]
fn history_facts_read_as_the_events_they_recorded() {
    let torch = || OutcomeName::physical("torch".into(), ItemKnowledge::default(), None);
    let cases = [
        (
            HistoryFact::Perceived {
                perceived: Perceived::WokeUp {},
            },
            "You wake up.",
        ),
        (
            HistoryFact::ActionInterrupted {
                reason: ActionInterruption::DoorAlreadyOpen {},
            },
            "The door is already open.",
        ),
        (
            HistoryFact::ActionInterrupted {
                reason: ActionInterruption::DoorAlreadyClosed {},
            },
            "The door is already closed.",
        ),
        (
            HistoryFact::ActionInterrupted {
                reason: ActionInterruption::MeleeOutOfReach {
                    target: Some("jackal".into()),
                },
            },
            "The jackal is out of reach before you strike.",
        ),
        (
            HistoryFact::ActionInterrupted {
                reason: ActionInterruption::MeleeOutOfReach { target: None },
            },
            "Your target is out of reach before you strike.",
        ),
        (
            HistoryFact::ActionInterrupted {
                reason: ActionInterruption::MutualSightUnavailable {},
            },
            "The ability couldn't complete: you and your target need to see each other from within range.",
        ),
        (
            HistoryFact::Refused {
                reason: ActionRefusal::PickupStackCapacity,
            },
            "The destination stack cannot hold the selected amount. Try a smaller amount.",
        ),
        (
            HistoryFact::TravelStopped {
                obstruction: TravelObstruction::ClosedDoor,
            },
            "Travel stopped: a closed door blocks the way.",
        ),
        (
            HistoryFact::ItemTaken {
                item: torch(),
                quantity: 1,
            },
            "You pick up the torch.",
        ),
        (
            HistoryFact::ItemDropped {
                item: torch(),
                quantity: 4,
            },
            "You drop 4 x torch.",
        ),
        (
            HistoryFact::ItemFound {
                direction: Direction::West,
                item: torch(),
                quantity: 1,
            },
            "You move west. You notice the torch.",
        ),
    ];
    for (fact, expected) in cases {
        assert_eq!(history_fact_text(&fact), expected);
    }
}
