//! The one crate that starts Apple's `cktool`, and it can only read. A stray `cktool
//! reset-schema` deletes a container's Development data, so the subcommands it can run are a
//! closed enum, and `scripts/check-house.sh` keeps process spawning and this crate's dependents
//! to here and the two shells.

use std::io::ErrorKind;
use std::process::Command;

use schema_check::{Environment, Schema, SchemaSource};
use sync_bench_kit::{Error, ErrorCode};

/// Read when set and not empty; otherwise `cktool` falls back to the token in its keychain.
pub const TOKEN_VARIABLE: &str = "SYNC_BENCH_CKTOOL_TOKEN";

/// Where `cktool` reads a management token from its environment. The token goes to it here rather
/// than as `--token`, since any user on the machine can read another's arguments with `ps`.
const CKTOOL_TOKEN_VARIABLE: &str = "CLOUDKIT_MANAGEMENT_TOKEN";

/// `cktool` ships only with Xcode, so off a Mac nothing is spawned. On Linux a missing `xcrun` can
/// come back as a bare non-zero exit rather than not-found, and so be blamed on CloudKit.
const HAS_CKTOOL: bool = cfg!(target_os = "macos");

/// Every subcommand this crate can run. Each one only reads; `cktool`'s writes have no variant,
/// so one can't be spelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Subcommand {
    ExportSchema,
}

impl Subcommand {
    #[cfg(test)]
    const ALL: &[Self] = &[Self::ExportSchema];

    fn as_str(self) -> &'static str {
        match self {
            Self::ExportSchema => "export-schema",
        }
    }
}

/// One container on one team, read through `xcrun cktool`.
pub struct Cktool {
    team: String,
    container: String,
    token: Option<String>,
}

impl Cktool {
    pub fn from_environment(team: impl Into<String>, container: impl Into<String>) -> Self {
        let token = std::env::var(TOKEN_VARIABLE)
            .ok()
            .filter(|token| !token.is_empty());

        Self {
            team: team.into(),
            container: container.into(),
            token,
        }
    }

    fn command(&self, subcommand: Subcommand, environment: Environment) -> Command {
        let mut command = Command::new("xcrun");
        command.args([
            "cktool",
            subcommand.as_str(),
            "--team-id",
            &self.team,
            "--container-id",
            &self.container,
            "--environment",
            environment.as_str(),
        ]);

        if let Some(token) = &self.token {
            command.env(CKTOOL_TOKEN_VARIABLE, token);
        }

        command
    }

    fn subject(&self, environment: Environment) -> String {
        format!("{} ({environment})", self.container)
    }

    fn run(&self, subcommand: Subcommand, environment: Environment) -> Result<String, Error> {
        let subject = self.subject(environment);

        if !HAS_CKTOOL {
            return Err(Error::new(ErrorCode::CktoolMissing, subject));
        }

        let output = self
            .command(subcommand, environment)
            .output()
            .map_err(|cause| {
                let is_missing = cause.kind() == ErrorKind::NotFound;
                let code = if is_missing {
                    ErrorCode::CktoolMissing
                } else {
                    ErrorCode::CktoolFailed
                };

                Error::new(code, &subject).with_cause(cause)
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);

            return Err(failure(subject, &stderr, self.token.as_deref()));
        }

        String::from_utf8(output.stdout)
            .map_err(|cause| Error::new(ErrorCode::CktoolExportInvalid, subject).with_cause(cause))
    }
}

impl SchemaSource for Cktool {
    fn schema(&self, environment: Environment) -> Result<Schema, Error> {
        let export = self.run(Subcommand::ExportSchema, environment)?;

        schema_check::parse(&export).map_err(|cause| {
            Error::new(ErrorCode::CktoolExportInvalid, self.subject(environment)).with_cause(cause)
        })
    }
}

/// `cktool` says "authorization-failed" for a wrong team, a wrong container and a missing token
/// alike, and "Session has expired or is invalid." for a bad token. Its stderr is kept as the
/// cause with the token cut out, since no error may carry it.
fn failure(subject: String, stderr: &str, token: Option<&str>) -> Error {
    let is_unauthorized = stderr.contains("authorization-failed")
        || stderr.contains("Session has expired or is invalid");
    let is_missing = stderr.contains("unable to find utility");

    let code = if is_unauthorized {
        ErrorCode::CktoolUnauthorized
    } else if is_missing {
        ErrorCode::CktoolMissing
    } else {
        ErrorCode::CktoolFailed
    };

    let mut cause = stderr.trim().to_owned();
    if let Some(token) = token {
        cause = cause.replace(token, "[token]");
    }

    let error = Error::new(code, subject);
    if cause.is_empty() {
        error
    } else {
        error.with_cause(cause)
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use schema_check::{Environment, SchemaSource};
    use sync_bench_kit::ErrorCode;

    use super::{Cktool, Subcommand, failure};

    const READ_ONLY: &[&str] = &["export-schema", "validate-schema"];

    const TOKEN: &str = "made-up-token-4f1c";

    fn with_token() -> Cktool {
        Cktool {
            team: "TEAM123".into(),
            container: "iCloud.dev.example".into(),
            token: Some(TOKEN.into()),
        }
    }

    #[test]
    fn every_subcommand_only_reads() {
        for subcommand in Subcommand::ALL {
            assert!(
                READ_ONLY.contains(&subcommand.as_str()),
                "{} isn't one of cktool's read-only subcommands",
                subcommand.as_str()
            );
        }
    }

    #[test]
    fn the_token_reaches_cktool_in_its_environment_and_never_in_its_arguments() {
        let command = with_token().command(Subcommand::ExportSchema, Environment::Production);
        let has_token = |text: &OsStr| text.to_string_lossy().contains(TOKEN);
        let environment: Vec<(&OsStr, Option<&OsStr>)> = command.get_envs().collect();

        assert!(!command.get_args().any(has_token));
        assert!(!command.get_args().any(|argument| argument == "--token"));
        assert_eq!(
            environment,
            [(
                OsStr::new("CLOUDKIT_MANAGEMENT_TOKEN"),
                Some(OsStr::new(TOKEN))
            )]
        );
    }

    #[test]
    fn no_error_contains_the_token() {
        let stderr = format!("Error: bad request for --token {TOKEN}\n");
        let error = failure(
            "iCloud.dev.example (production)".into(),
            &stderr,
            Some(TOKEN),
        );

        assert!(!error.to_text().contains(TOKEN));
        assert!(!error.to_json().contains(TOKEN));
        assert!(!error.to_string().contains(TOKEN));
        assert!(error.to_text().contains("[token]"));
    }

    #[test]
    fn cktool_failures_say_what_to_do() {
        let cases = [
            (
                "An unknown error occured with message: authorization-failed.",
                ErrorCode::CktoolUnauthorized,
            ),
            (
                "Session has expired or is invalid.",
                ErrorCode::CktoolUnauthorized,
            ),
            (
                "xcrun: error: unable to find utility \"cktool\", not a developer tool or in PATH",
                ErrorCode::CktoolMissing,
            ),
            ("Something else went wrong.", ErrorCode::CktoolFailed),
        ];

        for (stderr, code) in cases {
            assert_eq!(
                failure("subject".into(), stderr, None).code,
                code,
                "{stderr}"
            );
        }
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn off_a_mac_the_container_check_says_cktool_needs_one() {
        let error = with_token().schema(Environment::Production).err();

        assert_eq!(
            error.map(|error| error.code),
            Some(ErrorCode::CktoolMissing)
        );
    }

    /// Reads the probe's real container. Runs only with `SYNC_BENCH_LIVE=1` and the probe's team
    /// in `SYNC_BENCH_LIVE_TEAM`, which watched sessions set and the runner never does.
    #[test]
    fn live_probe_development_reports_the_red_case() -> Result<(), sync_bench_kit::Error> {
        let is_live = std::env::var("SYNC_BENCH_LIVE").is_ok_and(|live| live == "1");
        let team = std::env::var("SYNC_BENCH_LIVE_TEAM").ok();
        let Some(team) = team.filter(|_| is_live) else {
            return Ok(());
        };

        let probe = Cktool::from_environment(team, "iCloud.dev.syncbench.probe");
        let development = probe.schema(Environment::Development)?;
        let production = probe.schema(Environment::Production)?;
        let report = schema_check::compare_development(&development, &production);

        assert!(report.to_text().contains("SchemaCheckRedCase"));
        Ok(())
    }
}
