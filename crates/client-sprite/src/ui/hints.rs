//! Adapt the two shipped tutorials after the shared narration layer expands
//! control segments to [neutral names]. Match whole lines so a key, glyph
//! or verb in an inscription, player note or other story stays untouched.
use std::borrow::Cow;

pub(super) fn for_player(text: &str, touch: bool) -> Cow<'_, str> {
    let input = |desktop: &'static str, tablet: &'static str| {
        if touch {
            tablet
        } else {
            desktop
        }
    };
    Cow::Borrowed(match text {
        // Practice hall
        "Welcome to the practice hall. Walk east with [move]." => input(
            "Welcome to the practice hall. Press Right Arrow to walk east.",
            "Welcome to the practice hall. Tap right on the pad to walk east.",
        ),
        "Whenever you are unsure what to do, [help] lists your commands." => input(
            "Press F1 to see How to play.",
            "Open the menu and tap How to play.",
        ),
        "Try [move] toward the east. You can also [wait] to let time pass." => input(
            "Press Right Arrow to walk east or Space to wait.",
            "Tap right on the pad to walk east or tap Wait to let time pass.",
        ),
        "Something small lies here. Pick it up with [pick up]." => input(
            "Something small lies here. Press G and choose it.",
            "Something small lies here. Tap Pick up and choose it.",
        ),
        "Your [inventory] shows everything you carry." => input(
            "Press I to see everything in your pack.",
            "Tap Pack to see everything you carry.",
        ),
        "A closed door blocks the way. Open it with [open door]." => input(
            "Stand beside the closed door and click it to open it.",
            "Stand beside the closed door and tap it to open it.",
        ),

        // First steps in the Rogue tutorial
        "Press Right Arrow to walk east to the door." => input(
            "Walk east to the door with Right Arrow.",
            "Tap right on the movement pad to reach the door.",
        ),
        "You are @. Press the Right Arrow to walk east. The game waits for your action." => input(
            "Press Right Arrow to walk east. The game waits for you.",
            "Tap right on the pad to walk east. The game waits for you.",
        ),
        "Open the east door: press o, then Right Arrow."
        | "Open the guard's door: o, then Right Arrow." => input(
            "Press Right Arrow beside the east door to open it.",
            "Stand beside the east door and tap it to open it.",
        ),
        "A closed door blocks movement and sight. Use [open door], then choose east." => input(
            "Closed doors block movement and sight. Press Right Arrow to open this one.",
            "Closed doors block movement and sight. Tap the east door to open it.",
        ),
        "Stand on the ration, then press comma (,) to pick it up." => input(
            "Stand on the ration. Press G and choose the ration.",
            "Stand on the ration. Tap Pick up and choose the ration.",
        ),
        "Walk onto the ration, then use [pick up]. Use [inventory] to check your pack." => input(
            "Stand on the ration. Press G to pick it up, then I to check your pack.",
            "Stand on the ration. Tap Pick up and choose it. Tap Pack to check.",
        ),
        "If hungry, press e and choose the ration. Then go east." => input(
            "Hungry? Press I, choose the ration and select Eat. Then go east.",
            "Hungry? Tap Pack, the ration and Eat. Then go east.",
        ),
        "Check the status line. If it says hungry, press e and choose your ration. Eating takes time; this room is safe." =>
            "If you see a hunger warning, choose the ration in your pack and select Eat. Eating takes time. This room is safe.",
        "At the dark east wall: s to Search, then o to open." => input(
            "Press R by the dark east wall. If a door appears, press Right Arrow.",
            "By the dark east wall, tap Skills and choose Search. Tap any door you find.",
        ),
        "You cannot see a way through the dark wall. Stand beside it and use [search] to feel for a door. Searching takes time." => input(
            "Stand beside the dark wall and press R to feel for a door. Searching takes time.",
            "Stand beside the dark wall. Tap Skills and choose Search to feel for a door. Searching takes time.",
        ),
        "If the wall still looks solid, search again. If a door appeared, open it. Missed a prompt? Ctrl-P shows earlier messages." => input(
            "If the wall still looks solid, search again. Open any door you find. Press J to check your goal.",
            "If the wall still looks solid, search again. Tap any door you find. Open the journal to check your goal.",
        ),
        "Stand on > and press > to go down." => input(
            "Stand on the down stairs and press Page Down.",
            "Stand on the stairs and choose Descend in Actions.",
        ),
        "Stand on > and press > to go down. Remember this route; you will come back the same way." => input(
            "On the stairs, press Page Down. Remember this route for the way back.",
            "On the stairs, tap Actions and choose Descend. Remember this route for the way back.",
        ),

        // Trial Cellar and optional practice rooms
        "The < here leads back up. Go east for the guard, or north for optional bow practice." =>
            "These stairs lead back up. Go east for the guard or north for bow practice.",
        "The guard stays downstairs. Use [wait], then check Health again. Waiting uses food too." => input(
            "The guard stays downstairs. Press Space to wait, then check your health. Waiting uses food too.",
            "The guard stays downstairs. Tap Wait, then check your health. Waiting uses food too.",
        ),
        "Use w to wield your shortbow. Take one step north and one east to the firing line." =>
            "Choose the shortbow in your pack and select Wield. Step north once and east once to reach the firing line.",
        "Press f, then Tab to aim at a square. Try Esc first: aiming and cancelling cost no arrow." => input(
            "Press F and choose Launch. Select your bow and arrows if asked. Escape cancels your aim without spending an arrow.",
            "Tap Skills and choose Launch. Select your bow and arrows if asked. Tap Cancel while aiming to keep your arrow.",
        ),
        "Aim three squares south at the practice mark, then press Enter once. If the bow sticks when you try to switch back, pick up and read the Remove Curse scroll here." => input(
            "Click the practice mark three squares south to fire. If the bow sticks, pick up and read the Remove Curse scroll here.",
            "Tap the practice mark three squares south to fire. If the bow sticks, pick up and read the Remove Curse scroll here.",
        ),
        "Once both are in your pack, use [read] on the Identify scroll, then choose the potion." =>
            "Once both are in your pack, select the Identify scroll, choose Read and select the potion.",
        "Use [inventory] to compare: the name changes, but the bottle keeps its color. Esc in the Identify choice leaves the potion unknown and does not return the scroll." =>
            "Check your pack. The name changes but the bottle keeps its color. Choosing Skip identification spends the scroll and leaves the potion unknown.",
        "Try taking off your ring mail with uppercase T. Check i to see what is worn, then use uppercase W to put the mail back on." =>
            "Choose the ring mail in your pack and select Remove. Check what you are wearing, then choose the mail and select Equip.",
        "Use #remove and choose your weapon to empty your hands. Use w to wield it again. Try the ring one square north when ready." =>
            "Choose your weapon in your pack and select Remove. Wield it again, then try the ring one square north.",
        "Pick up the labeled training ring. Uppercase P puts it on; uppercase R removes it. Check i after each." =>
            "Pick up the labeled training ring. Choose it in your pack to Equip or Remove it. Check the pack after each change.",
        "Use #equip to hold the torch, then a to light it. Look east. Turn it off with a before trying the device just south of the landing." =>
            "Equip the torch in your pack, then choose it again and select Ignite. Look east. Choose Extinguish before trying the device south of the landing.",
        "Press z to zap a wand or staff, then aim east if asked. Compare the room with the torch off." =>
            "Choose a wand or staff in your pack and select Zap. Aim east if asked. Compare the room with the torch off.",
        "Use q to drink Blindness. Watch what changes, then drink See Invisible to restore sight. A brighter room does not cure blindness." =>
            "In your pack, choose Blindness and select Drink. Watch what changes, then drink See Invisible to restore sight. Light alone cannot cure blindness.",
        "If a ^ appears, use ;, move the cursor to it, and press Enter to examine. You can go around a trap; finding it does not make it safe." => input(
            "Right-click a trap to inspect it. Choose Study trap if offered. You can go around it. Finding a trap does not make it safe.",
            "Hold a trap to inspect it. Tap Study trap if offered. You can go around it. Finding a trap does not make it safe.",
        ),

        // Return journey
        "Walk back or use _ then < to aim Travel at known up stairs on this floor. Enter follows an open route; it does not climb." => input(
            "Walk back or click the up stairs to travel there. Climb them separately.",
            "Walk back or tap the up stairs to travel there. Climb them separately.",
        ),
        "Once you are standing on <, press < to climb." => input(
            "On the up stairs, press Page Up to climb.",
            "On the up stairs, tap Actions and choose Ascend.",
        ),
        "Carry the Amulet onto the final < and press < to climb." => input(
            "Carry the Amulet onto the final stairs and press Page Up.",
            "Carry the Amulet onto the final stairs. Tap Actions and choose Ascend.",
        ),
        "This is the exit. Stand on < and press < once more to reach the surface." => input(
            "This is the exit. Press Page Up on the stairs to reach the surface.",
            "This is the exit. On the stairs, tap Actions and choose Ascend to reach the surface.",
        ),
        "You reached daylight without the Amulet. Stand on > and go back down to continue." => input(
            "You reached daylight without the Amulet. Press Page Down on the stairs to return.",
            "You reached daylight without the Amulet. On the stairs, tap Actions and choose Descend to return.",
        ),
        _ => text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_layout_teaches_its_own_controls() {
        for (lesson, desktop, tablet) in [
            ("Press Right Arrow to walk east to the door.", "Right Arrow", "movement pad"),
            ("Stand on the ration, then press comma (,) to pick it up.", "Press G", "Pick up"),
            ("At the dark east wall: s to Search, then o to open.", "Press R", "Skills"),
            ("Stand on > and press > to go down.", "Page Down", "Descend"),
            ("Once you are standing on <, press < to climb.", "Page Up", "Ascend"),
            ("Press f, then Tab to aim at a square. Try Esc first: aiming and cancelling cost no arrow.", "Escape", "Cancel"),
        ] {
            let keys = for_player(lesson, false);
            let pad = for_player(lesson, true);
            assert!(keys.contains(desktop), "{keys}");
            assert!(pad.contains(tablet) && !pad.contains(desktop), "{pad}");
        }
    }

    #[test]
    fn both_authored_lessons_cover_their_projected_control_names() {
        use tor_client_common::narration::neutral_control_name;
        use tor_protocol::ControlHint;
        for script in [
            include_str!("../../../../scenarios/tutorial/scripts/lessons.luau"),
            include_str!("../../../../scenarios/rogue-tutorial/scripts/lessons.luau"),
        ] {
            let mut covered = 0;
            for line in script.lines().filter(|line| line.contains("{control:")) {
                let mut message = line.split('"').nth(1).unwrap().to_owned();
                while let Some((_, tail)) = message.split_once("{control:") {
                    let (id, _) = tail.split_once('}').unwrap();
                    let name = neutral_control_name(ControlHint::from_id(id).unwrap());
                    message = message.replace(&format!("{{control:{id}}}"), &name);
                }
                for touch in [false, true] {
                    let adapted = for_player(&message, touch);
                    assert!(!adapted.contains('['), "{adapted}");
                }
                covered += 1;
            }
            assert!(covered > 0);
        }
    }

    #[test]
    fn ordinary_narration_and_quoted_keys_are_untouched() {
        for text in [
            "A closed door blocks the way.",
            "The rune reads [move], then > and @.",
            "Note: Stand on > and press > to go down.",
            "Walk east with [move].",
            "Use #remove and choose your weapon to empty your hands.",
        ] {
            for touch in [true, false] {
                assert!(matches!(for_player(text, touch), Cow::Borrowed(s) if s == text));
            }
        }
    }
}
