"""Put test items outside the starting inventory, then take them normally."""


def place_unexamined_start_items(manifest, regions, names):
    """Re-use the same recipe and quantity, but create ordinary floor stacks."""
    character, = [row for row in manifest["characters"] if row["id"] == manifest["default_character"]]
    region_id, anchor = character["anchor"].split("/", 1)
    region, = [region for region in regions if region["id"] == int(region_id)]
    next_id = max((row["id"] for part in regions for row in part.get("items", [])), default=99) + 1
    moved = []
    kept = []
    for row in character["loadout"]:
        if row["archetype"] not in names:
            kept.append(row)
            continue
        if "equipped_slot" in row:
            raise ValueError("A fixture must explicitly handle changing equipped setup")
        region.setdefault("items", []).append({
            "id": next_id, "at": region["anchors"][anchor], **row,
        })
        next_id += 1
        moved.append(row["archetype"])
    if set(moved) != set(names):
        raise ValueError("Missing requested floor fixture recipe")
    character["loadout"] = kept


def take_unexamined_start_items(test, player, peers, initial, category, count, *, unidentified=True):
    """Advance only paid setup turns and select solely from disclosed items."""
    frame = initial
    for left in range(count, 0, -1):
        candidates = [row["item"] for row in frame["state"]["observation"]["ground_items"]
                      if row["position"] == {"x": 0, "y": 0, "z": 0}
                      and row["item"]["class"] == category
                      and (not unidentified or not row["item"]["identified"])]
        test.assertEqual(len(candidates), left)
        test.assertIsNone(test.act(player, {"type": "take", "item": candidates[0]["id"],
                                           "quantity": None})["error"])
        for _ in range(16):
            frame = test.request(player, {"type": "snapshot"})
            test.assertIsNone(frame["error"])
            if (frame["state"]["observation"]["ready"] and frame["readiness"]["admission"]
                    and not frame["intentions"]):
                break
            for peer in peers:
                seen = test.request(peer, {"type": "snapshot"})
                if seen["state"]["observation"]["ready"] and seen["readiness"]["admission"]:
                    test.assertIsNone(test.act(peer, {"type": "wait"})["error"])
        else:
            test.fail("Ordinary fixture pickup did not settle")
    return frame
