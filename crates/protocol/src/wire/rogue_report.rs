//! Bounded, owner-only report pages for a completed Rogue run.
use super::*;

pub const MAX_ROGUE_REPORT_ROWS: usize = 32;
pub const MAX_ROGUE_REPORT_BYTES: usize = 128 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "section", rename_all = "snake_case", deny_unknown_fields)]
pub enum RogueReportSection {
    Summary {},
    Inventory { offset: u16 },
    Kills { offset: u16 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RogueReportEnding {
    Victory,
    Defeat,
    Quit,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RogueReportHeader {
    pub ending: RogueReportEnding,
    pub deepest_floor: Option<std::num::NonZeroU32>,
    #[serde(with = "crate::integers::optional_unsigned")]
    pub gold: Option<u64>,
    #[serde(with = "crate::integers::optional_unsigned")]
    pub death_tax: Option<u64>,
    #[serde(with = "crate::integers::optional_unsigned")]
    pub final_score: Option<u64>,
    pub inventory_rows: Option<u16>,
    pub kill_rows: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RogueReportItemRow {
    pub identity: crate::ItemIdentity,
    pub name: String,
    #[serde(with = "crate::integers::unsigned")]
    pub quantity: u64,
    pub equipped_slot: Option<u16>,
    pub charges: Option<u16>,
    pub effective_armor: Option<u32>,
    pub hit_enchantment: i32,
    pub damage_enchantment: i32,
    pub potency: i32,
    pub corrosion: u32,
    pub armor_deterioration: u32,
    pub armor_enchantment: u32,
    pub cursed: bool,
    pub protected: bool,
    #[serde(with = "crate::integers::optional_unsigned")]
    pub sale_value: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RogueReportKillRow {
    pub species: String,
    #[serde(with = "crate::integers::unsigned")]
    pub count: u64,
}

/// Unavailable is distinct from an empty list or a not-yet-terminal run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "section", rename_all = "snake_case", deny_unknown_fields)]
pub enum RogueReportPayload {
    NoReport {},
    Summary {
        header: RogueReportHeader,
    },
    InventoryUnavailable {},
    KillsUnavailable {},
    Inventory {
        offset: u16,
        next: Option<u16>,
        #[serde(deserialize_with = "crate::bounded::bounded::<_, _, MAX_ROGUE_REPORT_ROWS>")]
        rows: Vec<RogueReportItemRow>,
    },
    Kills {
        offset: u16,
        next: Option<u16>,
        #[serde(deserialize_with = "crate::bounded::bounded::<_, _, MAX_ROGUE_REPORT_ROWS>")]
        rows: Vec<RogueReportKillRow>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rogue_report_wire_payload_bounds_and_denies_extra_fields() {
        let row = json!({"species":"hobgoblin","count":"5"});
        let mut page = json!({"section":"kills","offset":0,"next":32,"rows":vec![row.clone(); 32]});
        assert!(serde_json::from_value::<RogueReportPayload>(page.clone()).is_ok());
        page["rows"].as_array_mut().unwrap().push(row);
        assert!(serde_json::from_value::<RogueReportPayload>(page).is_err());
        assert!(serde_json::from_value::<RogueReportSection>(
            json!({"section":"summary","actor":1})
        )
        .is_err());
        assert!(serde_json::from_value::<RogueReportPayload>(
            json!({"section":"no_report","private":true})
        )
        .is_err());
        let oversize = format!(
            "{{\"type\":\"rogue_report\",\"extra\":\"{}\"}}",
            "x".repeat(MAX_ROGUE_REPORT_BYTES)
        );
        assert!(matches!(
            crate::decode_response(&oversize),
            Err(crate::DecodeError::TooLarge {
                limit: MAX_ROGUE_REPORT_BYTES
            })
        ));
    }
}
