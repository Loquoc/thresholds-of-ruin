//! Opaque identities issued by the server.
use super::*;

/// Opaque capability for one issued visual snapshot, independent of rules activity.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct SnapshotId(pub String);

impl SnapshotId {
    pub fn is_valid(&self) -> bool {
        !self.0.is_empty() && self.0.len() <= 128 && !self.0.chars().any(char::is_control)
    }
}

impl<'de> Deserialize<'de> for SnapshotId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Self(String::deserialize(deserializer)?);
        if !value.is_valid() {
            return Err(serde::de::Error::custom("invalid snapshot identity"));
        }
        Ok(value)
    }
}

/// Opaque history identities use server entropy, never simulation randomness.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EntryId(pub String);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BranchId(pub String);

/// Opaque admission or paid-choice identity. Scheduling counters never cross the wire.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct IntentionId(pub String);
