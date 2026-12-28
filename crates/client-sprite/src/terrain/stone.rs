//! Material-specific, hue-shifted ramps. Dark blue ink is shared by masonry,
//! organic rock and travel landmarks to keep their edges legible together.
use tor_client_common::atmosphere::lookup_dotted;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) enum Stone {
    Flagstone,
    Mist,
    Ashlar,
    Ruin,
    Megalith,
    Catacomb,
    Granite,
    Iron,
    Planks,
    Plaster,
    Mine,
    Obsidian,
    Cavern,
    Limestone,
    Basalt,
    Sandstone,
    Sewer,
    Earth,
    Talus,
    Roots,
    Fungal,
    Geode,
    Ice,
    Sinter,
    Watercourse,
}

use Stone::*;

pub(super) const SAMPLES: &[(&str, Stone)] = &[
    ("Dungeon", Flagstone),
    ("Ancient", Ashlar),
    ("Threshold", Ruin),
    ("Megalith", Megalith),
    ("Catacomb", Catacomb),
    ("Misty hall", Mist),
    ("Granite", Granite),
    ("Forge", Iron),
    ("Timber", Planks),
    ("Plaster", Plaster),
    ("Mine", Mine),
    ("Obsidian", Obsidian),
    ("Cavern", Cavern),
    ("Limestone", Limestone),
    ("Basalt", Basalt),
    ("Sandstone", Sandstone),
    ("Sewer", Sewer),
    ("Clay", Earth),
    ("Shale", Talus),
    ("Roots", Roots),
    ("Fungal", Fungal),
    ("Geode", Geode),
    ("Glacier", Ice),
    ("Geothermal", Sinter),
    ("Watercourse", Watercourse),
];

#[derive(Clone, Copy)]
pub(super) struct Dye {
    pub ink: u32,
    pub shade: u32,
    pub mid: u32,
    pub light: u32,
    pub rim: u32,
    pub accent: u32,
}

impl Stone {
    pub fn resolve(surface: &str, form: Option<&str>) -> Self {
        let form = super::ancestor(tor_protocol::VocabularyAxis::Form, form.unwrap_or(""));
        let default = match form {
            "shell.cut" => Mine,
            "shell.planked" => Planks,
            "shell.packed" => Earth,
            "shell.sculpted" => Cavern,
            _ => Flagstone,
        };
        lookup_dotted(
            &[
                (
                    "stone.limestone",
                    if form == "shell.coursed" {
                        Catacomb
                    } else {
                        Limestone
                    },
                ),
                ("stone.ashlar", Ashlar),
                ("stone.ruin_slate", Ruin),
                ("stone.megalith", Megalith),
                ("stone.granite", Granite),
                ("stone.obsidian", Obsidian),
                ("stone.basalt", Basalt),
                ("stone.sandstone", Sandstone),
                ("stone.sewer_brick", Sewer),
                ("stone.waterworn", Watercourse),
                ("earth.rootbound", Roots),
                ("stone.geode", Geode),
                ("stone.sinter", Sinter),
                ("stone.talus", Talus),
                ("stone.fungal", Fungal),
                ("earth.sand", Sandstone),
                ("earth", Earth),
                ("ice", Ice),
                ("metal", Iron),
                ("wood", Planks),
                ("plaster", Plaster),
            ],
            surface,
        )
        .unwrap_or(default)
    }

    pub fn dye(self) -> Dye {
        let [ink, shade, mid, light, rim, accent] = match self {
            Flagstone => [0x101525, 0x253042, 0x424c60, 0x6a7689, 0xacb3b6, 0x83ad88],
            Mist => [0x17212e, 0x2d3c48, 0x4c606d, 0x72858d, 0xb6c9c6, 0xcee0ec],
            Ashlar => [0x191625, 0x302d3a, 0x504957, 0x807373, 0xc8b697, 0xd3a570],
            Ruin => [0x13142e, 0x272941, 0x474867, 0x716e90, 0xb0adc3, 0xc594f3],
            Megalith => [0x151925, 0x2d3642, 0x4b575a, 0x7c867d, 0xbcbba3, 0x98b571],
            Catacomb => [0x1b1625, 0x332d36, 0x554d50, 0x847973, 0xdac8a2, 0xcf8d53],
            Granite => [0x0f1a24, 0x21333d, 0x3f5559, 0x667f79, 0xa9b6a0, 0x95b768],
            Iron => [0x0d1525, 0x243040, 0x3b4e61, 0x617b90, 0xa4bccc, 0xe49455],
            Planks => [0x1d1320, 0x392430, 0x653f38, 0x986046, 0xe4ab6d, 0xe1ab66],
            Plaster => [0x201c2d, 0x3c3541, 0x635862, 0x8f8284, 0xded7ba, 0xb88264],
            Mine => [0x17151e, 0x302938, 0x4a4249, 0x77695d, 0xbda882, 0xe9bd57],
            Obsidian => [0x0e0b1d, 0x201a34, 0x352d51, 0x564977, 0x9d91be, 0xdf89b6],
            Cavern => [0x171426, 0x292639, 0x4c4257, 0x786475, 0xa89999, 0x72d1c6],
            Limestone => [0x161a2b, 0x303747, 0x555e66, 0x87908a, 0xd9d2b8, 0xaccaaf],
            Basalt => [0x100e21, 0x222132, 0x393747, 0x59576a, 0x8f8796, 0xb5664b],
            Sandstone => [0x241626, 0x442833, 0x724437, 0xaa6945, 0xeeb777, 0xe19354],
            Sewer => [0x101a23, 0x213336, 0x425043, 0x687959, 0xabc07d, 0x9ac862],
            Earth => [0x1c1421, 0x38242b, 0x583b33, 0x81563c, 0xbc895a, 0xbe9057],
            Talus => [0x171322, 0x302b3d, 0x504455, 0x796573, 0xb29892, 0xcd9265],
            Roots => [0x131720, 0x27332f, 0x464b35, 0x71704c, 0xb1a663, 0x87b354],
            Fungal => [0x0c1522, 0x17313a, 0x25514f, 0x3f8278, 0x81c6aa, 0x64f4c8],
            Geode => [0x18112c, 0x322046, 0x563968, 0x855391, 0xcc99dc, 0xf3c6ff],
            Ice => [0x0e2036, 0x234661, 0x387696, 0x5ca5bb, 0xb3e5e9, 0xd0faff],
            Sinter => [0x201423, 0x402731, 0x6a3c37, 0xa1653c, 0xe2af56, 0xffb349],
            Watercourse => [0x0b1b2e, 0x15334a, 0x21536b, 0x3d8392, 0x8dc5ca, 0x9bddd8],
        };
        Dye {
            ink,
            shade,
            mid,
            light,
            rim,
            accent,
        }
    }
}
