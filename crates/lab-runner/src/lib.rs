//! Runs an app's tests for `sync-bench lab`. The lab's cases run inside the app's own tests, since
//! only the app can adopt the lab's adapter, so the CLI starts `swift test`, or `xcodebuild test`
//! for tests in an Xcode project, and reads the line SyncBenchLab appends per case run to a file it
//! names.

use std::ffi::OsStr;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use sync_bench_kit::{Error, ErrorCode};

/// Each variable is read by SyncBenchLab inside the test process.
const RESULTS_VARIABLE: &str = "SYNC_BENCH_RESULTS";
const CASE_VARIABLE: &str = "SYNC_BENCH_CASE";
const SEED_VARIABLE: &str = "SYNC_BENCH_SEED";

/// `xcodebuild test` passes a variable to the tests only under this prefix, which it strips.
const TEST_RUNNER_PREFIX: &str = "TEST_RUNNER_";

/// One test run of an app's lab tests, narrowed to one case or one seed when either is given.
pub struct LabRun {
    /// A Swift package's folder, or with `Tests::Xcode` an `.xcodeproj`, an `.xcworkspace`, or the
    /// folder holding one.
    pub path: PathBuf,
    pub tests: Tests,
    pub case: Option<String>,
    pub seed: Option<u64>,
}

pub enum Tests {
    SwiftPackage,
    /// Without a destination, `xcodebuild` picks one, which only a macOS scheme reliably has.
    Xcode {
        scheme: String,
        destination: Option<String>,
    },
}

/// What the run left: the results file's lines, whether the tests passed, and what they printed.
pub struct Ran {
    pub results: String,
    pub succeeded: bool,
    pub output: String,
}

pub fn run(test: &LabRun) -> Result<Ran, Error> {
    let subject = test.path.display().to_string();
    let results = results_file();
    std::fs::File::create_new(&results)
        .map_err(|cause| Error::new(ErrorCode::LabResultsUnreadable, &subject).with_cause(cause))?;

    let ran = run_tests(test, &results, &subject);
    let read = std::fs::read_to_string(&results);
    std::fs::remove_file(&results).ok();

    let output = ran?;
    let results = read
        .map_err(|cause| Error::new(ErrorCode::LabResultsUnreadable, &subject).with_cause(cause))?;
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    Ok(Ran {
        results,
        succeeded: output.status.success(),
        output: printed,
    })
}

fn run_tests(test: &LabRun, results: &Path, subject: &str) -> Result<std::process::Output, Error> {
    let (mut command, prefix) = match &test.tests {
        Tests::SwiftPackage => (swift_test(&test.path), ""),
        Tests::Xcode {
            scheme,
            destination,
        } => (
            xcodebuild_test(&test.path, scheme, destination.as_deref()),
            TEST_RUNNER_PREFIX,
        ),
    };

    for variable in [RESULTS_VARIABLE, CASE_VARIABLE, SEED_VARIABLE] {
        command
            .env_remove(variable)
            .env_remove(format!("{TEST_RUNNER_PREFIX}{variable}"));
    }
    command.env(format!("{prefix}{RESULTS_VARIABLE}"), results);
    if let Some(case) = &test.case {
        command.env(format!("{prefix}{CASE_VARIABLE}"), case);
    }
    if let Some(seed) = test.seed {
        command.env(format!("{prefix}{SEED_VARIABLE}"), seed.to_string());
    }

    command.output().map_err(|cause| {
        // A missing folder for `xcodebuild` to start in fails as NotFound too.
        let is_tool_missing = cause.kind() == ErrorKind::NotFound && test.path.exists();
        let code = if is_tool_missing {
            ErrorCode::LabSwiftMissing
        } else {
            ErrorCode::LabTestsFailed
        };

        Error::new(code, subject).with_cause(cause)
    })
}

fn swift_test(package: &Path) -> Command {
    let mut command = Command::new("swift");
    command.arg("test").arg("--package-path").arg(package);

    command
}

fn xcodebuild_test(path: &Path, scheme: &str, destination: Option<&str>) -> Command {
    let mut command = Command::new("xcodebuild");
    command.arg("test").arg("-scheme").arg(scheme);

    match path.extension().and_then(OsStr::to_str) {
        Some("xcodeproj") => {
            command.arg("-project").arg(path);
        }
        Some("xcworkspace") => {
            command.arg("-workspace").arg(path);
        }
        _ => {
            command.current_dir(path);
        }
    }
    if let Some(destination) = destination {
        command.arg("-destination").arg(destination);
    }

    command
}

/// Named by this process and the moment, so two runs at once each read only their own results.
fn results_file() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());

    std::env::temp_dir().join(format!(
        "sync-bench-lab-{}-{nanos}.jsonl",
        std::process::id()
    ))
}
