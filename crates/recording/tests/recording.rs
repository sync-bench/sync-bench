use std::collections::{BTreeMap, BTreeSet};

use expect_test::expect_file;
use recording::{Event, Outcome, ReadError, ZoneDeletion, read, schema};

/// Written by the probe's own Swift test, which fails until this file holds what it writes.
const PROBE_WRITTEN: &str = include_str!("probe-written.jsonl");

fn held(records: &[&str]) -> BTreeSet<String> {
    records.iter().map(|record| (*record).to_owned()).collect()
}

#[test]
fn a_recording_the_probe_wrote_reads_to_what_it_recorded() -> Result<(), ReadError> {
    let entries = read(PROBE_WRITTEN)?;

    let expected = Outcome {
        held: BTreeMap::from([
            ("A".to_owned(), held(&["counter-1", "counter-3"])),
            ("B".to_owned(), held(&[])),
        ]),
        errors: BTreeMap::from([(("A".to_owned(), "counter-2".to_owned()), vec![14])]),
        zone_deletions: BTreeMap::from([("B".to_owned(), vec![ZoneDeletion::Purged])]),
    };

    assert_eq!(entries.len(), 13);
    assert_eq!(Outcome::of(&entries), expected);
    Ok(())
}

#[test]
fn the_documented_encryption_reset_loses_the_zone_and_refuses_a_save() -> Result<(), ReadError> {
    let entries = read(include_str!(
        "../../../apple/probe/recordings/encryptionReset.jsonl"
    ))?;

    let expected = Outcome {
        held: BTreeMap::from([("A".to_owned(), held(&[]))]),
        errors: BTreeMap::from([(("A".to_owned(), "encryption-1".to_owned()), vec![26])]),
        zone_deletions: BTreeMap::from([("A".to_owned(), vec![ZoneDeletion::EncryptedDataReset])]),
    };
    let is_marked_documented = matches!(
        entries.first().map(|entry| &entry.event),
        Some(Event::Documented { .. })
    );

    assert!(is_marked_documented);
    assert_eq!(Outcome::of(&entries), expected);
    Ok(())
}

#[test]
fn the_schema_file_is_generated_from_the_types() -> Result<(), serde_json::Error> {
    let generated = serde_json::to_string_pretty(&schema())? + "\n";

    expect_file!["../recording.schema.json"].assert_eq(&generated);
    Ok(())
}

#[test]
fn another_format_version_is_refused_with_its_line() {
    let text = concat!(
        r#"{"version":1,"scenario":"s","device":"A","at":0,"event":{"kind":"engine","name":"stateUpdate"}}"#,
        "\n",
        r#"{"version":2,"scenario":"s","device":"A","at":1,"event":{"kind":"engine","name":"stateUpdate"}}"#,
    );

    let refused = matches!(
        read(text),
        Err(ReadError::UnsupportedVersion {
            line: 2,
            version: 2
        })
    );

    assert!(refused);
}

#[test]
fn a_field_the_format_doesnt_have_is_refused() {
    let text = r#"{"version":1,"scenario":"s","device":"A","at":0,"event":{"kind":"fetched","record":"r","change":"modified","label":"x"}}"#;

    let refused = matches!(read(text), Err(ReadError::Malformed { line: 1, .. }));

    assert!(refused);
}

#[test]
fn timing_batching_and_engine_events_dont_change_whether_two_recordings_match()
-> Result<(), ReadError> {
    let real = read(concat!(
        r#"{"version":1,"scenario":"s","device":"A","at":0.1,"event":{"kind":"engine","name":"willSendChanges"}}"#,
        "\n",
        r#"{"version":1,"scenario":"s","device":"A","at":0.9,"event":{"kind":"sent","record":"r1","result":"saved"}}"#,
        "\n",
        r#"{"version":1,"scenario":"s","device":"A","at":0.9,"event":{"kind":"sent","record":"r2","result":"failed","error":{"code":14}}}"#,
        "\n",
        r#"{"version":1,"scenario":"s","device":"B","at":3.0,"event":{"kind":"fetched","record":"r1","change":"modified"}}"#,
    ))?;
    let simulated = read(concat!(
        r#"{"version":1,"scenario":"s","device":"B","at":0.0,"event":{"kind":"fetched","record":"r1","change":"modified"}}"#,
        "\n",
        r#"{"version":1,"scenario":"s","device":"A","at":0.0,"event":{"kind":"sent","record":"r2","result":"failed","error":{"code":14,"retryAfter":2.5}}}"#,
        "\n",
        r#"{"version":1,"scenario":"s","device":"A","at":5.0,"event":{"kind":"sent","record":"r1","result":"saved"}}"#,
    ))?;
    let other_error = read(concat!(
        r#"{"version":1,"scenario":"s","device":"A","at":0.9,"event":{"kind":"sent","record":"r1","result":"saved"}}"#,
        "\n",
        r#"{"version":1,"scenario":"s","device":"A","at":0.9,"event":{"kind":"sent","record":"r2","result":"failed","error":{"code":7}}}"#,
        "\n",
        r#"{"version":1,"scenario":"s","device":"B","at":3.0,"event":{"kind":"fetched","record":"r1","change":"modified"}}"#,
    ))?;

    assert_eq!(Outcome::of(&real), Outcome::of(&simulated));
    assert_ne!(Outcome::of(&real), Outcome::of(&other_error));
    Ok(())
}
