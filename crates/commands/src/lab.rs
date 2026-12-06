use lab_runner::{LabRun, Ran, Tests};
use serde::Deserialize;
use serde_json::json;
use sync_bench_kit::{Error, ErrorCode, ExitCode, SCHEMA_VERSION};

/// What `swift test` printed last, as the cause of a run that failed before any case did. The end
/// is where the compiler's error or the failing test is.
const OUTPUT_LINES_KEPT: usize = 30;

/// Each case run on each seed, as SyncBenchLab wrote it, failures first.
#[derive(Debug)]
pub struct LabReport {
    package: String,
    /// The `sync-bench lab` command that ran these tests, which a replay narrows to a case and seed.
    command: String,
    runs: Vec<CaseRun>,
}

#[derive(Debug, Deserialize)]
struct CaseRun {
    case: String,
    group: String,
    seed: u64,
    passed: bool,
    holds: Option<String>,
    seen: Option<String>,
}

/// Runs the package's tests, which run the lab's catalogue and the app's own cases.
pub fn lab(test: &LabRun) -> Result<LabReport, Error> {
    let ran = lab_runner::run(test)?;

    report(test, &ran)
}

fn report(test: &LabRun, ran: &Ran) -> Result<LabReport, Error> {
    let subject = test.path.display().to_string();
    let mut runs = ran
        .results
        .lines()
        .map(serde_json::from_str::<CaseRun>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|cause| Error::new(ErrorCode::LabResultsUnreadable, &subject).with_cause(cause))?;
    runs.sort_by(|a, b| (a.passed, &a.case, a.seed).cmp(&(b.passed, &b.case, b.seed)));

    let has_failed_case = runs.iter().any(|run| !run.passed);
    if !ran.succeeded && !has_failed_case {
        return Err(Error::new(ErrorCode::LabTestsFailed, &subject).with_cause(tail(&ran.output)));
    }
    if runs.is_empty() {
        return Err(Error::new(ErrorCode::LabNothingRan, &subject));
    }

    Ok(LabReport {
        command: lab_command(test, &subject),
        package: subject,
        runs,
    })
}

fn lab_command(test: &LabRun, path: &str) -> String {
    let mut command = format!("sync-bench lab {}", shell_word(path));

    if let Tests::Xcode {
        scheme,
        destination,
    } = &test.tests
    {
        command += &format!(" --scheme {}", shell_word(scheme));
        if let Some(destination) = destination {
            command += &format!(" --destination {}", shell_word(destination));
        }
    }

    command
}

fn tail(output: &str) -> String {
    let lines: Vec<&str> = output.lines().collect();
    let start = lines.len().saturating_sub(OUTPUT_LINES_KEPT);

    lines[start..].join("\n")
}

/// Quoted only when the shell would read it as more than one plain word.
fn shell_word(text: &str) -> String {
    let is_plain = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._/-".contains(c));

    if is_plain {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

impl CaseRun {
    fn replay(&self, command: &str) -> String {
        format!(
            "{command} --case {} --seed {}",
            shell_word(&self.case),
            self.seed
        )
    }
}

impl LabReport {
    pub fn exit_code(&self) -> ExitCode {
        if self.failed().next().is_some() {
            ExitCode::Findings
        } else {
            ExitCode::Clean
        }
    }

    fn failed(&self) -> impl Iterator<Item = &CaseRun> {
        self.runs.iter().filter(|run| !run.passed)
    }

    /// Each passed case once, with the seeds it passed on.
    fn passed(&self) -> Vec<(&str, Vec<u64>)> {
        let mut cases: Vec<(&str, Vec<u64>)> = Vec::new();

        for run in self.runs.iter().filter(|run| run.passed) {
            match cases.last_mut() {
                Some((case, seeds)) if *case == run.case => seeds.push(run.seed),
                _ => cases.push((&run.case, vec![run.seed])),
            }
        }

        cases
    }

    pub fn to_text(&self) -> String {
        let failed: Vec<&CaseRun> = self.failed().collect();
        let mut text = format!(
            "Lab run of {}: {} runs, {} failed.\n",
            self.package,
            self.runs.len(),
            failed.len()
        );

        for run in failed {
            text += &format!("\nfailed  {}, seed {}\n", run.case, run.seed);
            text += &format!("  {} failed.\n", run.holds.as_deref().unwrap_or(""));
            text += &format!("  Seen: {}.\n", run.seen.as_deref().unwrap_or(""));
            text += &format!("  Replay: {}\n", run.replay(&self.command));
        }

        let passed = self.passed();
        if !passed.is_empty() {
            text += "\n";
        }
        for (case, seeds) in passed {
            let seeds: Vec<String> = seeds.iter().map(u64::to_string).collect();
            text += &format!("passed  {case}, seeds {}\n", seeds.join(", "));
        }

        text
    }

    pub fn to_json(&self) -> String {
        let runs: Vec<_> = self
            .runs
            .iter()
            .map(|run| {
                let replay = (!run.passed).then(|| run.replay(&self.command));

                json!({
                    "case": run.case,
                    "group": run.group,
                    "seed": run.seed,
                    "passed": run.passed,
                    "holds": run.holds,
                    "seen": run.seen,
                    "replay": replay,
                })
            })
            .collect();
        let document = json!({
            "schemaVersion": SCHEMA_VERSION,
            "package": self.package,
            "failed": self.failed().count(),
            "runs": runs,
        });

        format!("{document:#}\n")
    }
}

#[cfg(test)]
mod tests {
    use expect_test::expect;
    use lab_runner::{LabRun, Ran, Tests};
    use sync_bench_kit::{ErrorCode, ExitCode};

    use super::report;

    const PASSED: &str = r#"{"case":"iCloud full","group":"limits","passed":true,"seed":42}
{"case":"App killed mid-send","group":"lifecycle","passed":true,"seed":7}
{"case":"iCloud full","group":"limits","passed":true,"seed":9}"#;

    const FAILED: &str = r#"{"case":"The app's own: a parent's children","group":"app","holds":"the app's rule No child outlives its parent","passed":false,"seed":311,"seen":"device 1 holds child-2 without parent-1"}"#;

    fn ran(results: &str, succeeded: bool) -> Ran {
        Ran {
            results: results.to_owned(),
            succeeded,
            output: "Building for debugging...\nerror: no such module 'SyncBenchLab'".to_owned(),
        }
    }

    fn package(path: &str) -> LabRun {
        LabRun {
            path: path.into(),
            tests: Tests::SwiftPackage,
            case: None,
            seed: None,
        }
    }

    #[test]
    fn a_failed_case_reads_with_what_broke_and_the_command_that_replays_it() {
        let results = format!("{PASSED}\n{FAILED}\n");
        let lab = report(&package("Apps/My App"), &ran(&results, false))
            .unwrap_or_else(|error| panic!("{}", error.to_text()));

        assert_eq!(lab.exit_code(), ExitCode::Findings);
        expect![[r#"
            Lab run of Apps/My App: 4 runs, 1 failed.

            failed  The app's own: a parent's children, seed 311
              the app's rule No child outlives its parent failed.
              Seen: device 1 holds child-2 without parent-1.
              Replay: sync-bench lab 'Apps/My App' --case 'The app'\''s own: a parent'\''s children' --seed 311

            passed  App killed mid-send, seeds 7
            passed  iCloud full, seeds 9, 42
        "#]]
        .assert_eq(&lab.to_text());
    }

    #[test]
    fn json_lists_every_run_with_a_replay_for_each_failure() {
        let lab = report(&package("."), &ran(FAILED, false))
            .unwrap_or_else(|error| panic!("{}", error.to_text()));

        expect![[r#"
            {
              "failed": 1,
              "package": ".",
              "runs": [
                {
                  "case": "The app's own: a parent's children",
                  "group": "app",
                  "holds": "the app's rule No child outlives its parent",
                  "passed": false,
                  "replay": "sync-bench lab . --case 'The app'\\''s own: a parent'\\''s children' --seed 311",
                  "seed": 311,
                  "seen": "device 1 holds child-2 without parent-1"
                }
              ],
              "schemaVersion": 1
            }
        "#]]
        .assert_eq(&lab.to_json());
    }

    #[test]
    fn an_xcode_projects_replay_names_its_scheme_and_destination() {
        let test = LabRun {
            path: "Pikos.xcodeproj".into(),
            tests: Tests::Xcode {
                scheme: "Pikos".to_owned(),
                destination: Some("platform=iOS Simulator,name=iPhone 17".to_owned()),
            },
            case: None,
            seed: None,
        };
        let lab = report(&test, &ran(FAILED, false))
            .unwrap_or_else(|error| panic!("{}", error.to_text()));

        expect![[r#"
            Lab run of Pikos.xcodeproj: 1 runs, 1 failed.

            failed  The app's own: a parent's children, seed 311
              the app's rule No child outlives its parent failed.
              Seen: device 1 holds child-2 without parent-1.
              Replay: sync-bench lab Pikos.xcodeproj --scheme Pikos --destination 'platform=iOS Simulator,name=iPhone 17' --case 'The app'\''s own: a parent'\''s children' --seed 311
        "#]]
        .assert_eq(&lab.to_text());
    }

    #[test]
    fn every_case_passing_is_clean() {
        let lab = report(&package("."), &ran(PASSED, true))
            .unwrap_or_else(|error| panic!("{}", error.to_text()));

        assert_eq!(lab.exit_code(), ExitCode::Clean);
    }

    #[test]
    fn tests_that_fail_with_no_case_failed_couldnt_check_and_show_the_end_of_the_output() {
        let error = report(&package("."), &ran(PASSED, false)).err();

        assert_eq!(
            error.as_ref().map(|error| error.code),
            Some(ErrorCode::LabTestsFailed)
        );
        assert!(
            error
                .map(|error| error.to_text())
                .is_some_and(|text| text.contains("no such module 'SyncBenchLab'"))
        );
    }

    #[test]
    fn tests_that_pass_with_no_case_run_couldnt_check() {
        let error = report(&package("."), &ran("", true)).err();

        assert_eq!(
            error.map(|error| error.code),
            Some(ErrorCode::LabNothingRan)
        );
    }

    #[test]
    fn a_line_that_isnt_a_result_couldnt_check() {
        let error = report(&package("."), &ran("not json\n", true)).err();

        assert_eq!(
            error.map(|error| error.code),
            Some(ErrorCode::LabResultsUnreadable)
        );
    }
}
