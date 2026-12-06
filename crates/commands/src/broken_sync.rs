//! Every free command run on the sample app in `examples/broken-sync`, whose golden outputs are
//! what the site and the README show.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use expect_test::{ExpectFile, expect_file};
use sync_bench_kit::{Error, ExitCode, Report};

use crate::{AppSchema, Doctor, Lint, SchemaCheck, SchemaPlan};

const SAMPLE: &str = "../../examples/broken-sync";

fn sample(path: &str) -> PathBuf {
    Path::new(SAMPLE).join(path)
}

fn report(result: Result<Report, Error>) -> Report {
    match result {
        Ok(report) => report,
        Err(error) => panic!("couldn't check the sample app: {}", error.to_text()),
    }
}

fn assert_golden(report: &Report, exit_code: ExitCode, text: ExpectFile, json: ExpectFile) {
    assert_eq!(report.exit_code(), exit_code);
    text.assert_eq(&report.to_text());
    json.assert_eq(&report.to_json());
}

fn lint() -> Report {
    report(crate::lint(&Lint { path: sample("") }))
}

fn doctor() -> Report {
    report(crate::doctor(&Doctor { path: sample("") }))
}

fn schema_check() -> Report {
    report(crate::schema_check(&SchemaCheck {
        app: AppSchema::File(sample("Schema.ckdb")),
        production: sample("Production.ckdb"),
        build: None,
    }))
}

fn schema_plan() -> Report {
    report(crate::schema_plan(&SchemaPlan {
        development: sample("Schema.ckdb"),
        production: sample("Production.ckdb"),
    }))
}

#[test]
fn lint_fails_on_the_sample() {
    assert_golden(
        &lint(),
        ExitCode::Findings,
        expect_file!["../../../examples/broken-sync/outputs/lint.txt"],
        expect_file!["../../../examples/broken-sync/outputs/lint.json"],
    );
}

#[test]
fn doctor_fails_on_the_sample() {
    assert_golden(
        &doctor(),
        ExitCode::Findings,
        expect_file!["../../../examples/broken-sync/outputs/doctor.txt"],
        expect_file!["../../../examples/broken-sync/outputs/doctor.json"],
    );
}

#[test]
fn schema_check_fails_on_the_sample() {
    assert_golden(
        &schema_check(),
        ExitCode::Findings,
        expect_file!["../../../examples/broken-sync/outputs/schema-check.txt"],
        expect_file!["../../../examples/broken-sync/outputs/schema-check.json"],
    );
}

#[test]
fn schema_plan_on_the_sample_adds_the_missing_field() {
    assert_golden(
        &schema_plan(),
        ExitCode::Clean,
        expect_file!["../../../examples/broken-sync/outputs/schema-plan.txt"],
        expect_file!["../../../examples/broken-sync/outputs/schema-plan.json"],
    );
}

/// A `Finding: <code>` marker in the sample's source names a finding it exists to cause.
fn marked_codes(dir: &Path, codes: &mut BTreeSet<String>) {
    for entry in fs::read_dir(dir).expect("the sample app's folders are readable") {
        let path = entry.expect("the sample app's folders are readable").path();

        if path.is_dir() {
            marked_codes(&path, codes);
            continue;
        }

        let Ok(source) = fs::read_to_string(&path) else {
            continue;
        };
        let markers = source
            .lines()
            .filter_map(|line| line.split_once("Finding: "));

        for (_, rest) in markers {
            let code = rest.split([' ', ',']).next().unwrap_or_default();
            codes.insert(code.to_owned());
        }
    }
}

#[test]
fn every_marked_mistake_is_found_and_every_finding_is_marked() {
    let mut marked = BTreeSet::new();
    marked_codes(&sample("BrokenSync"), &mut marked);

    let found: BTreeSet<String> = [lint(), doctor(), schema_check()]
        .iter()
        .flat_map(|report| {
            report
                .findings
                .iter()
                .map(|finding| finding.code.to_string())
        })
        .collect();

    assert_eq!(marked, found);
}
