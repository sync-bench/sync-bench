use std::collections::BTreeMap;
use std::path::PathBuf;

use recording::{
    AccountChange, AppState, Change, CloudKitError, Entry, Event, Outcome, SendResult, ZoneDeletion,
};
use serde_json::{Value, json};
use sync_bench_kit::{Error, ErrorCode, SCHEMA_VERSION, files};

#[derive(Debug, Clone)]
pub struct RecordingSummarize {
    /// A probe recording, one JSON event per line.
    pub path: PathBuf,
}

/// What iCloud did in each scenario of one recording, per device, in plain sentences.
#[derive(Debug)]
pub struct Summary {
    recording: String,
    scenarios: Vec<Scenario>,
}

#[derive(Debug)]
struct Scenario {
    name: String,
    /// The source a hand-written recording was taken from, when it wasn't observed.
    documented: Option<String>,
    devices: Vec<Device>,
}

#[derive(Debug)]
struct Device {
    name: String,
    lines: Vec<Line>,
    held: Vec<String>,
    never_sent: Vec<String>,
}

/// One sentence, standing for a run of identical events: the rate-limit scenario saves one record
/// hundreds of times, and a summary that lists each one hides when the run stopped.
#[derive(Debug)]
struct Line {
    from: f64,
    to: f64,
    times: usize,
    text: String,
}

pub fn recording_summarize(input: &RecordingSummarize) -> Result<Summary, Error> {
    let subject = input.path.display().to_string();
    let text = files::read_text(&input.path)
        .map_err(|cause| Error::new(ErrorCode::RecordingUnreadable, &subject).with_cause(cause))?;
    let entries = recording::read(&text)
        .map_err(|cause| Error::new(ErrorCode::RecordingInvalid, &subject).with_cause(cause))?;

    Ok(Summary {
        recording: subject,
        scenarios: scenarios(&entries),
    })
}

/// Scenarios in the order the recording first mentions them, devices by their labels.
fn scenarios(entries: &[Entry]) -> Vec<Scenario> {
    let mut names: Vec<&str> = Vec::new();
    for entry in entries {
        let is_new = !names.contains(&entry.scenario.as_str());
        if is_new {
            names.push(&entry.scenario);
        }
    }

    names
        .into_iter()
        .map(|name| {
            let entries: Vec<Entry> = entries
                .iter()
                .filter(|entry| entry.scenario == name)
                .cloned()
                .collect();

            scenario(name, &entries)
        })
        .collect()
}

fn scenario(name: &str, entries: &[Entry]) -> Scenario {
    let documented = entries.iter().find_map(|entry| match &entry.event {
        Event::Documented { source } => Some(source.clone()),
        _ => None,
    });
    let mut outcome = Outcome::of(entries);

    let mut by_device: BTreeMap<&str, Vec<&Entry>> = BTreeMap::new();
    for entry in entries {
        by_device.entry(&entry.device).or_default().push(entry);
    }

    let devices = by_device
        .into_iter()
        .map(|(device, entries)| Device {
            name: device.to_owned(),
            lines: lines(&entries),
            held: outcome
                .held
                .remove(device)
                .unwrap_or_default()
                .into_iter()
                .collect(),
            never_sent: never_sent(&entries),
        })
        .collect();

    Scenario {
        name: name.to_owned(),
        documented,
        devices,
    }
}

fn lines(entries: &[&Entry]) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();

    for entry in entries {
        let Some(text) = sentence(&entry.event) else {
            continue;
        };

        match lines.last_mut() {
            Some(last) if last.text == text => {
                last.to = entry.at;
                last.times += 1;
            }
            _ => lines.push(Line {
                from: entry.at,
                to: entry.at,
                times: 1,
                text,
            }),
        }
    }

    lines
}

/// What iCloud did, or what happened to the device around it. The probe's own requests and the
/// engine's bookkeeping events say nothing about iCloud, so they have no sentence.
fn sentence(event: &Event) -> Option<String> {
    let text = match event {
        Event::Sent {
            record,
            result: SendResult::Saved,
            ..
        } => format!("iCloud saved {record}."),
        Event::Sent {
            record,
            result: SendResult::Deleted,
            ..
        } => format!("iCloud deleted {record}."),
        Event::Sent {
            record,
            result: SendResult::Failed,
            error: Some(error),
        } => format!("iCloud refused {record}: {}", refusal(error)),
        Event::Sent {
            record,
            result: SendResult::Failed,
            error: None,
        } => format!("iCloud refused {record}, giving no error."),
        Event::Fetched {
            record,
            change: Change::Modified,
        } => format!("Fetched a change to {record}."),
        Event::Fetched {
            record,
            change: Change::Deleted,
        } => format!("Fetched {record}'s deletion."),
        Event::Failed { error } => format!("iCloud refused the whole send: {}", refusal(error)),
        Event::Account { change, unsent } => account(*change, unsent),
        Event::ZoneDeleted { reason } => zone_deleted(*reason).to_owned(),
        Event::AppState {
            state: AppState::Background,
        } => "The app went to the background.".to_owned(),
        Event::AppState {
            state: AppState::Active,
        } => "The app came back on screen.".to_owned(),
        Event::Requested { .. } | Event::Engine { .. } | Event::Documented { .. } => return None,
    };

    Some(text)
}

fn refusal(error: &CloudKitError) -> String {
    let name = cloudkit_errors::explain(&error.code.to_string())
        .map_or("an error this version doesn't know", |known| known.name);
    let retry = error
        .retry_after
        .map(|seconds| format!(" It asked for a retry after {}.", seconds_text(seconds)))
        .unwrap_or_default();

    format!("{name} ({}).{retry}", error.code)
}

fn account(change: AccountChange, unsent: &[String]) -> String {
    let what = match change {
        AccountChange::SignIn => "The device signed in to iCloud",
        AccountChange::SignOut => "The device signed out of iCloud",
        AccountChange::SwitchAccounts => "The device switched iCloud accounts",
    };

    if unsent.is_empty() {
        format!("{what}, with nothing left unsent.")
    } else {
        format!("{what}, with {} still unsent.", list(unsent))
    }
}

fn zone_deleted(reason: ZoneDeletion) -> &'static str {
    match reason {
        ZoneDeletion::Sent => {
            "iCloud deleted the zone, as this device asked, and every record in it."
        }
        ZoneDeletion::Deleted => {
            "Fetched the zone's deletion by another device or the app, and lost every record in it."
        }
        ZoneDeletion::Purged => {
            "Fetched the zone's deletion: the user deleted the app's iCloud data from Settings."
        }
        ZoneDeletion::EncryptedDataReset => {
            "Fetched the zone's deletion: the user reset their encrypted data, which is lost for good."
        }
    }
}

/// Records asked for whose last request iCloud never answered on this device.
fn never_sent(entries: &[&Entry]) -> Vec<String> {
    let mut waiting: Vec<String> = Vec::new();

    for entry in entries {
        match &entry.event {
            Event::Requested { record, .. } if !waiting.contains(record) => {
                waiting.push(record.clone());
            }
            Event::Sent { record, .. } => waiting.retain(|name| name != record),
            _ => {}
        }
    }

    waiting
}

fn seconds_text(seconds: f64) -> String {
    format!("{seconds:.2}s")
}

fn list(records: &[String]) -> String {
    match records {
        [] => "nothing".to_owned(),
        [only] => only.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

impl Line {
    fn at_text(&self) -> String {
        if self.times == 1 {
            seconds_text(self.from)
        } else {
            format!("{}-{}", seconds_text(self.from), seconds_text(self.to))
        }
    }

    fn text_with_times(&self) -> String {
        if self.times == 1 {
            self.text.clone()
        } else {
            format!("{} ({} times)", self.text, self.times)
        }
    }
}

impl Summary {
    pub fn to_text(&self) -> String {
        let mut text = format!("Recording {}\n", self.recording);

        for scenario in &self.scenarios {
            let devices: Vec<String> = scenario.devices.iter().map(|d| d.name.clone()).collect();
            let on = if devices.len() == 1 {
                "device"
            } else {
                "devices"
            };
            text += &format!("\n{}, on {on} {}.\n", scenario.name, list(&devices));

            if let Some(source) = &scenario.documented {
                text += &format!("Written from Apple's documentation, not observed: {source}\n");
            }

            for device in &scenario.devices {
                text += &format!("\n  {}\n", device.name);

                let width = device
                    .lines
                    .iter()
                    .map(|line| line.at_text().len())
                    .max()
                    .unwrap_or_default();
                for line in &device.lines {
                    let at = line.at_text();
                    text += &format!("    {at:>width$}  {}\n", line.text_with_times());
                }

                text += &format!("    Ends holding {}.\n", list(&device.held));

                let has_never_sent = !device.never_sent.is_empty();
                if has_never_sent {
                    text += &format!("    Never sent {}.\n", list(&device.never_sent));
                }
            }
        }

        text
    }

    pub fn to_json(&self) -> String {
        let scenarios: Vec<Value> = self
            .scenarios
            .iter()
            .map(|scenario| {
                let devices: Vec<Value> = scenario
                    .devices
                    .iter()
                    .map(|device| {
                        let events: Vec<Value> = device
                            .lines
                            .iter()
                            .map(|line| {
                                json!({
                                    "from": line.from,
                                    "to": line.to,
                                    "times": line.times,
                                    "text": line.text,
                                })
                            })
                            .collect();

                        json!({
                            "device": device.name,
                            "events": events,
                            "held": device.held,
                            "neverSent": device.never_sent,
                        })
                    })
                    .collect();

                json!({
                    "scenario": scenario.name,
                    "documented": scenario.documented,
                    "devices": devices,
                })
            })
            .collect();
        let document = json!({
            "schemaVersion": SCHEMA_VERSION,
            "recording": self.recording,
            "scenarios": scenarios,
        });

        format!("{document:#}\n")
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use expect_test::expect_file;

    use super::{RecordingSummarize, recording_summarize};

    fn summarize(path: &str) -> super::Summary {
        recording_summarize(&RecordingSummarize {
            path: PathBuf::from(path),
        })
        .unwrap_or_else(|error| panic!("couldn't summarize {path}: {}", error.to_text()))
    }

    #[test]
    fn the_recording_the_probe_wrote_reads_as_sentences_per_device() {
        let summary = summarize("../recording/tests/probe-written.jsonl");

        expect_file!["../../recording/tests/summaries/probe-written.txt"]
            .assert_eq(&summary.to_text());
        expect_file!["../../recording/tests/summaries/probe-written.json"]
            .assert_eq(&summary.to_json());
    }

    #[test]
    fn a_documented_recording_says_it_wasnt_observed() {
        let summary = summarize("../../apple/probe/recordings/encryptionReset.jsonl");

        expect_file!["../../recording/tests/summaries/encryption-reset.txt"]
            .assert_eq(&summary.to_text());
    }

    #[test]
    fn a_run_of_the_same_event_is_one_line_with_its_count_and_span() {
        let text = (1..=300)
            .map(|second| {
                format!(
                    r#"{{"version":1,"scenario":"rateLimit","device":"A","at":{second},"event":{{"kind":"sent","record":"rate-1","result":"saved"}}}}"#
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        let entries = recording::read(&text)
            .unwrap_or_else(|error| panic!("the test's recording didn't read: {error}"));

        let scenarios = super::scenarios(&entries);
        let lines = &scenarios[0].devices[0].lines;

        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].times, 300);
        assert_eq!(lines[0].at_text(), "1.00s-300.00s");
    }

    #[test]
    fn a_file_that_isnt_a_recording_couldnt_check() {
        let missing = recording_summarize(&RecordingSummarize {
            path: PathBuf::from("missing.jsonl"),
        });
        let not_a_recording = recording_summarize(&RecordingSummarize {
            path: PathBuf::from("Cargo.toml"),
        });

        assert_eq!(
            missing.map(|_| ()).map_err(|error| error.code),
            Err(sync_bench_kit::ErrorCode::RecordingUnreadable)
        );
        assert_eq!(
            not_a_recording.map(|_| ()).map_err(|error| error.code),
            Err(sync_bench_kit::ErrorCode::RecordingInvalid)
        );
    }

    #[test]
    fn a_linked_recording_is_not_read() {
        let folder =
            std::env::temp_dir().join(format!("sync-bench-recording-link-{}", std::process::id()));
        let linked = folder.join("linked.jsonl");
        let real = std::fs::canonicalize("../recording/tests/probe-written.jsonl")
            .unwrap_or_else(|error| panic!("{error}"));
        std::fs::remove_dir_all(&folder).ok();
        std::fs::create_dir_all(&folder).ok();
        std::os::unix::fs::symlink(real, &linked).ok();

        let summary = recording_summarize(&RecordingSummarize { path: linked });

        assert_eq!(
            summary.map(|_| ()).map_err(|error| error.code),
            Err(sync_bench_kit::ErrorCode::RecordingUnreadable)
        );
        std::fs::remove_dir_all(&folder).ok();
    }
}
