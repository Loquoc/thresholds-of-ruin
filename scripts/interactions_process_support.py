"""Ordinary setup shared by the interaction process acceptance fixtures."""


def acquire_unexamined_potions(case, player, frame):
    view = frame["state"]["observation"]
    potions = [row["item"] for row in view["ground_items"] if row["item"]["class"] == "potion"]
    case.assertEqual(len(potions), 2)
    case.assertTrue(all(item["name"] == "red potion" and not item["identified"] for item in potions))
    for item in potions:
        frame = case.act(player, {"type": "take", "item": item["id"], "quantity": None})
        case.assertIsNone(frame["error"])
    return frame
