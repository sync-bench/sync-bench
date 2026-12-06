//! The probe's recording format: what real iCloud did during one scenario, as JSON Lines, one
//! event per line. The probe writes it in Swift (`apple/probe/ProbeKit/Recording.swift`), these
//! types read it, and the JSON Schema generated from them is `recording.schema.json` beside this
//! crate. A recording never holds anything a person wrote: records carry made-up names, and
//! change tokens are opaque hashes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The format version every line carries. A reader refuses any other, so a recording in a changed
/// format is never read as this one.
pub const VERSION: u32 = 1;

/// One line of a recording.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Entry {
    pub version: u32,
    pub scenario: String,
    /// The probe's own label for the device, such as `A`, never the device's name.
    pub device: String,
    /// Seconds since this device started recording, on its own clock. Clocks on two devices are
    /// never compared.
    pub at: f64,
    pub event: Event,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Event {
    /// The probe asked its engine to save or delete a record.
    Requested { action: Action, record: String },
    /// The engine handed the probe an event, named as its case in `CKSyncEngine.Event`.
    Engine {
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        change_token: Option<String>,
    },
    /// The server's answer to one record the engine sent.
    Sent {
        record: String,
        result: SendResult,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<CloudKitError>,
    },
    /// One record's change the engine fetched from the server.
    Fetched { record: String, change: Change },
    /// An error not tied to one record, such as a whole send refused.
    Failed { error: CloudKitError },
    /// The engine reported the iCloud account changed, with the records it still held to send
    /// when it did.
    Account {
        change: AccountChange,
        unsent: Vec<String>,
    },
    /// The probe's zone is gone from the device, and every record it held with it.
    ZoneDeleted { reason: ZoneDeletion },
    /// The app moved on or off screen. A background stretch is where iOS decides whether the
    /// engine runs at all.
    AppState { state: AppState },
    /// The recording is written from Apple's documentation, not observed, since no test account
    /// can cause what it shows. The probe never writes this; it opens a hand-written recording.
    Documented { source: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ZoneDeletion {
    /// This device's own delete, taken by the server.
    Sent,
    /// Fetched: deleted by another device or the app.
    Deleted,
    /// Fetched: the user deleted the app's iCloud data from Settings.
    Purged,
    /// Fetched: the user reset their encrypted data, which is lost for good.
    EncryptedDataReset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum AppState {
    Active,
    Background,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum AccountChange {
    SignIn,
    SignOut,
    SwitchAccounts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Save,
    Delete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum SendResult {
    Saved,
    Deleted,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Change {
    Modified,
    Deleted,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CloudKitError {
    /// `CKError.Code`'s raw value.
    pub code: i64,
    /// `CKErrorRetryAfterKey`, in seconds, when the server sent one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_after: Option<f64>,
}

#[derive(Debug)]
pub enum ReadError {
    Malformed {
        line: usize,
        cause: serde_json::Error,
    },
    UnsupportedVersion {
        line: usize,
        version: u32,
    },
}

impl fmt::Display for ReadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed { line, cause } => {
                write!(formatter, "line {line} isn't a recording event: {cause}")
            }
            Self::UnsupportedVersion { line, version } => write!(
                formatter,
                "line {line} is recording format version {version}, and this reads version {VERSION}"
            ),
        }
    }
}

impl std::error::Error for ReadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Malformed { cause, .. } => Some(cause),
            Self::UnsupportedVersion { .. } => None,
        }
    }
}

pub fn read(text: &str) -> Result<Vec<Entry>, ReadError> {
    let mut entries = Vec::new();

    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        let entry: Entry = serde_json::from_str(line).map_err(|cause| ReadError::Malformed {
            line: number,
            cause,
        })?;

        let is_other_version = entry.version != VERSION;
        if is_other_version {
            return Err(ReadError::UnsupportedVersion {
                line: number,
                version: entry.version,
            });
        }

        entries.push(entry);
    }

    Ok(entries)
}

/// `entries` as a recording, one JSON line each, which [`read`] reads back.
pub fn write(entries: &[Entry]) -> Result<String, serde_json::Error> {
    let mut text = String::new();

    for entry in entries {
        text.push_str(&serde_json::to_string(entry)?);
        text.push('\n');
    }

    Ok(text)
}

/// The JSON Schema for one line, generated from [`Entry`].
pub fn schema() -> serde_json::Value {
    schemars::schema_for!(Entry).to_value()
}

/// What two recordings of one scenario must share to match, which is the test the simulated iCloud
/// is held to against the probe's recordings of the real one.
///
/// They match when their outcomes are equal: each device ends holding the same records, on each
/// device each record got the same CloudKit error codes in the same order, and each device saw
/// its zone deleted the same times for the same reasons, since an app recovers differently from
/// each reason. Nothing else
/// counts: not timing, not how the engine batched its sends and fetches, not the engine's own
/// events, not retry-after values, and not the order of events between devices, since Apple's
/// scheduling is neither reproducible nor what an app's correctness rests on.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// The records each device holds after its last event: saved or fetched, and not since
    /// deleted.
    pub held: BTreeMap<String, BTreeSet<String>>,
    /// The error codes each device got for each record it sent, keyed by device then record.
    pub errors: BTreeMap<(String, String), Vec<i64>>,
    /// Each device's zone deletions, oldest first.
    pub zone_deletions: BTreeMap<String, Vec<ZoneDeletion>>,
}

impl Outcome {
    pub fn of(entries: &[Entry]) -> Self {
        let mut outcome = Self::default();

        for entry in entries {
            let held = outcome.held.entry(entry.device.clone()).or_default();

            match &entry.event {
                Event::Sent {
                    record,
                    result,
                    error,
                } => {
                    match result {
                        SendResult::Saved => {
                            held.insert(record.clone());
                        }
                        SendResult::Deleted => {
                            held.remove(record);
                        }
                        SendResult::Failed => {}
                    }

                    if let Some(error) = error {
                        outcome
                            .errors
                            .entry((entry.device.clone(), record.clone()))
                            .or_default()
                            .push(error.code);
                    }
                }
                Event::Fetched { record, change } => match change {
                    Change::Modified => {
                        held.insert(record.clone());
                    }
                    Change::Deleted => {
                        held.remove(record);
                    }
                },
                Event::ZoneDeleted { reason } => {
                    held.clear();
                    outcome
                        .zone_deletions
                        .entry(entry.device.clone())
                        .or_default()
                        .push(*reason);
                }
                Event::Requested { .. }
                | Event::Engine { .. }
                | Event::Failed { .. }
                | Event::Account { .. }
                | Event::AppState { .. }
                | Event::Documented { .. } => {}
            }
        }

        outcome
    }
}
