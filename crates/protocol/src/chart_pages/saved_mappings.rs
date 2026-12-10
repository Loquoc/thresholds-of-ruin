//! Bounded metadata for an immutable saved-map catalog, not map geometry.
use super::*;
use std::collections::BTreeSet;

/// Maximum retained surveys for one observer. A catalog is deliberately atomic:
/// it fits in a single normal chart frame and has no continuation to mix across
/// different pictures. Geometry still uses the separate paged Chart transport.
pub const MAX_SAVED_MAPPINGS: usize = 64;

record!(SavedMappingQuery {
    #[serde(deserialize_with = "read::context")]
    context: StreamContext,
    #[serde(deserialize_with = "read::branch")]
    branch: BranchId,
    #[serde(deserialize_with = "read::base")]
    base: ObservationBase,
});

impl SavedMappingQuery {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.context.is_valid()
            && self.base.snapshot.is_valid()
            && read::valid_label(&self.branch.0)
        {
            Ok(())
        } else {
            Err("invalid saved mapping query boundary")
        }
    }
}

fn label<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    #[derive(Deserialize)]
    struct Label(#[serde(deserialize_with = "read::text::<_, 80>")] String);
    Option::<Label>::deserialize(d).map(|value| value.map(|text| text.0))
}

record!(SavedMappingEntry {
    #[serde(deserialize_with = "read::token")]
    chart: String,
    #[serde(with = "crate::integers::unsigned")]
    acquired_at: u64,
    #[serde(deserialize_with = "label")]
    label: Option<String>,
});

impl SavedMappingEntry {
    /// The existing geometry transfer validates these same sample facts.
    pub fn chart_summary(&self) -> ChartSummary {
        ChartSummary {
            kind: ChartKind::Mapping,
            supported: true,
            mode: ChartMode::Historical,
            status: ChartStatus::Available,
            acquired_at: Some(self.acquired_at),
            chart: Some(self.chart.clone()),
            latest_attempt: None,
        }
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if !read::valid_token(&self.chart)
            || self
                .label
                .as_deref()
                .is_some_and(|v| !crate::valid_level_name(v))
        {
            return Err("invalid saved mapping entry");
        }
        Ok(())
    }
}

fn entries<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<SavedMappingEntry>, D::Error> {
    crate::bounded::bounded::<D, _, MAX_SAVED_MAPPINGS>(d)
}

record!(SavedMappingCatalog {
    request: SavedMappingQuery,
    #[serde(deserialize_with = "entries")]
    entries: Vec<SavedMappingEntry>,
});

impl SavedMappingCatalog {
    pub fn validate(&self) -> Result<(), &'static str> {
        self.request.validate()?;
        if self.entries.len() > MAX_SAVED_MAPPINGS {
            return Err("saved mapping catalog exceeds entry limit");
        }
        let mut charts = BTreeSet::new();
        for entry in &self.entries {
            entry.validate()?;
            if entry.acquired_at > self.request.base.cursor.tick
                || !charts.insert(entry.chart.as_str())
            {
                return Err("duplicate or future saved mapping entry");
            }
        }
        Ok(())
    }

    /// Check the exact observation recorded by the outstanding request. The
    /// surrounding reply must independently validate its request ID and actor.
    pub fn validate_for(&self, request: &SavedMappingQuery) -> Result<(), &'static str> {
        self.validate()?;
        if &self.request != request {
            return Err("saved mapping catalog does not match the outstanding query");
        }
        Ok(())
    }
}

/// Validate the complete correlated envelope, including header size.
pub(crate) fn validate_reply(
    context: &crate::ReplyContext,
    request_id: &str,
    catalog: &SavedMappingCatalog,
) -> Result<(), &'static str> {
    catalog.validate()?;
    let query = &catalog.request;
    if !read::valid_request_id(request_id)
        || context.input.stream != query.context
        || context.branch != query.branch
        || context.revision < query.base.revision
        || context.cursor.tick < query.base.cursor.tick
        || context.cursor.sequence < query.base.cursor.sequence
    {
        return Err("saved mapping reply disagrees with its observation");
    }
    #[derive(Serialize)]
    struct Envelope<'a> {
        #[serde(rename = "type")]
        kind: &'static str,
        context: &'a crate::ReplyContext,
        request_id: &'a str,
        catalog: &'a SavedMappingCatalog,
    }
    let envelope = Envelope {
        kind: "saved_mappings",
        context,
        request_id,
        catalog,
    };
    if crate::encoded_length(&envelope, MAX_CHART_PAGE_BYTES)
        .map_err(|_| "saved mapping encoding failed")?
        .is_none()
    {
        return Err("saved mapping reply exceeds envelope bound");
    }
    Ok(())
}

pub(crate) fn read_reply<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<(crate::ReplyContext, String, Box<SavedMappingCatalog>), D::Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Fields {
        #[serde(deserialize_with = "read::reply_context")]
        context: crate::ReplyContext,
        #[serde(deserialize_with = "read::request_id")]
        request_id: String,
        catalog: Box<SavedMappingCatalog>,
    }
    let f: Fields = crate::bounded::named_map(d)?;
    validate_reply(&f.context, &f.request_id, &f.catalog).map_err(serde::de::Error::custom)?;
    Ok((f.context, f.request_id, f.catalog))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SnapshotId, StreamCursor, StreamId};

    fn query() -> SavedMappingQuery {
        SavedMappingQuery {
            context: StreamContext {
                stream: StreamId("stream".into()),
                epoch: 1,
            },
            branch: BranchId("branch".into()),
            base: ObservationBase {
                snapshot: SnapshotId("snapshot".into()),
                cursor: StreamCursor {
                    sequence: 14,
                    tick: 80,
                },
                revision: 40,
            },
        }
    }
    fn entry(chart: String, acquired_at: u64) -> SavedMappingEntry {
        SavedMappingEntry {
            chart,
            acquired_at,
            label: Some("Lower Halls".into()),
        }
    }
    fn decode(catalog: &SavedMappingCatalog) -> Result<SavedMappingCatalog, serde_json::Error> {
        serde_json::from_slice(&serde_json::to_vec(catalog).unwrap())
    }

    #[test]
    fn same_label_is_not_sample_identity_and_empty_is_explicit() {
        let mut catalog = SavedMappingCatalog {
            request: query(),
            entries: Vec::new(),
        };
        assert_eq!(decode(&catalog).unwrap(), catalog);
        catalog.entries = vec![entry("one".into(), 80), entry("two".into(), 60)];
        assert_eq!(decode(&catalog).unwrap(), catalog);
        assert!(catalog.validate_for(&query()).is_ok());
        catalog.entries[1].chart = "one".into();
        assert!(decode(&catalog).is_err());
        catalog.entries[1].chart = "two".into();
        catalog.entries[1].acquired_at = 81;
        assert!(decode(&catalog).is_err());
    }

    #[test]
    fn catalog_correlates_exact_picture_not_just_tick() {
        let catalog = SavedMappingCatalog {
            request: query(),
            entries: Vec::new(),
        };
        let other = query();
        let mut attempts = vec![other.clone(); 5];
        attempts[0].context.epoch += 1;
        attempts[1].branch = BranchId("other".into());
        attempts[2].base.revision += 1;
        attempts[3].base.cursor.sequence += 1;
        attempts[4].base.snapshot = SnapshotId("other".into());
        assert!(attempts
            .iter()
            .all(|attempt| catalog.validate_for(attempt).is_err()));
    }

    #[test]
    fn maximum_catalog_fits_one_chart_frame_and_one_more_is_rejected() {
        let mut catalog = SavedMappingCatalog {
            request: query(),
            entries: (0..MAX_SAVED_MAPPINGS)
                .map(|n| SavedMappingEntry {
                    chart: format!("{n:0width$}", width = MAX_CHART_TOKEN_BYTES),
                    acquired_at: 80,
                    label: Some("\\\"".repeat(40)),
                })
                .collect(),
        };
        assert_eq!(decode(&catalog).unwrap(), catalog);
        assert!(
            serde_json::to_vec(&catalog).unwrap().len() + CHART_ENVELOPE_BYTES
                <= MAX_CHART_PAGE_BYTES
        );
        catalog.entries.push(entry("extra".into(), 79));
        assert!(decode(&catalog).is_err());
    }

    #[test]
    fn rejects_unknown_positional_invalid_label_and_token_fields() {
        let catalog = SavedMappingCatalog {
            request: query(),
            entries: vec![entry("one".into(), 60)],
        };
        let mut value = serde_json::to_value(catalog).unwrap();
        for (field, invalid) in [
            ("label", serde_json::json!("not trimmed ")),
            ("label", serde_json::json!("line\nbreak")),
            ("label", serde_json::json!("x".repeat(81))),
            ("chart", serde_json::json!("bad chart")),
            ("level_id", serde_json::json!(1)),
        ] {
            let mut changed = value.clone();
            changed["entries"][0][field] = invalid;
            assert!(
                serde_json::from_value::<SavedMappingCatalog>(changed).is_err(),
                "{field}"
            );
        }
        value["entries"][0] = serde_json::json!(["one", 60, "Lower Halls"]);
        assert!(serde_json::from_value::<SavedMappingCatalog>(value).is_err());
    }
}
