use std::path::{Path, PathBuf};

use schema_check::{Environment, SchemaSource};
use sync_bench_kit::{Error, Report, Severity};

/// Where the app's side of the comparison comes from.
#[derive(Debug, Clone)]
pub enum AppSchema {
    /// A schema file the app ships with: what it declares, the app saves.
    File(PathBuf),
    /// An export of Development, used when the app ships no schema file.
    Development(PathBuf),
}

#[derive(Debug, Clone)]
pub struct SchemaCheck {
    pub app: AppSchema,
    pub production: PathBuf,
    /// A signed `.xcarchive` or `.app` about to be uploaded, checked for the environment it names.
    pub build: Option<PathBuf>,
}

pub fn schema_check(input: &SchemaCheck) -> Result<Report, Error> {
    let build = check_build(input.build.as_deref())?;
    let production = schema_check::read(&input.production)?;

    let report = match &input.app {
        AppSchema::File(path) => {
            schema_check::compare_schema_file(&schema_check::read(path)?, &production)
        }
        AppSchema::Development(path) => {
            schema_check::compare_development(&schema_check::read(path)?, &production)
        }
    };

    Ok(with_build(report, build))
}

/// A check against a container. Without a schema file, the app's side is the container's
/// Development.
#[derive(Debug, Clone)]
pub struct ContainerCheck {
    pub app: Option<PathBuf>,
    pub build: Option<PathBuf>,
}

pub fn schema_check_container(
    input: &ContainerCheck,
    source: &impl SchemaSource,
) -> Result<Report, Error> {
    let build = check_build(input.build.as_deref())?;
    let production = source.schema(Environment::Production)?;

    let report = match &input.app {
        Some(path) => schema_check::compare_schema_file(&schema_check::read(path)?, &production),
        None => schema_check::compare_development(
            &source.schema(Environment::Development)?,
            &production,
        ),
    };

    Ok(with_build(report, build))
}

/// Read before the schemas, so a wrong build path fails without a call to CloudKit.
fn check_build(path: Option<&Path>) -> Result<Option<Report>, Error> {
    let build = path.map(app_build::read).transpose()?;

    Ok(build.as_ref().map(app_build::check))
}

fn with_build(schema: Report, build: Option<Report>) -> Report {
    let Some(build) = build else {
        return schema;
    };

    let mut findings = build.findings;
    findings.extend(schema.findings);
    findings.sort_by_key(|finding| finding.severity != Severity::Error);

    Report {
        summary: format!("{}\n{}", schema.summary, build.summary),
        findings,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use expect_test::{ExpectFile, expect_file};
    use schema_check::{Environment, Schema, SchemaSource};
    use sync_bench_kit::{Error, ExitCode, Report};

    use super::{AppSchema, ContainerCheck, SchemaCheck, schema_check, schema_check_container};

    const FIXTURES: &str = "../schema-check/fixtures";

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(FIXTURES).join(name)
    }

    /// A container's environments as `development.ckdb` and `production.ckdb` in one folder.
    struct FixtureContainer(PathBuf);

    impl SchemaSource for FixtureContainer {
        fn schema(&self, environment: Environment) -> Result<Schema, Error> {
            schema_check::read(&self.0.join(format!("{environment}.ckdb")))
        }
    }

    fn assert_golden(input: &SchemaCheck, exit_code: ExitCode, text: ExpectFile, json: ExpectFile) {
        assert_result_golden(schema_check(input), exit_code, text, json);
    }

    fn assert_result_golden(
        result: Result<Report, Error>,
        exit_code: ExitCode,
        text: ExpectFile,
        json: ExpectFile,
    ) {
        match result {
            Ok(report) => {
                assert_eq!(report.exit_code(), exit_code);
                text.assert_eq(&report.to_text());
                json.assert_eq(&report.to_json());
            }
            Err(error) => {
                assert_eq!(error.exit_code(), exit_code);
                text.assert_eq(&error.to_text());
                json.assert_eq(&error.to_json());
            }
        }
    }

    #[test]
    fn pikos_schema_file_fails_against_production() {
        let input = SchemaCheck {
            app: AppSchema::File(fixture("pikos/checked-in.ckdb")),
            production: fixture("pikos/production.ckdb"),
            build: None,
        };

        assert_golden(
            &input,
            ExitCode::Findings,
            expect_file!["../../schema-check/fixtures/pikos/checked-in.check.txt"],
            expect_file!["../../schema-check/fixtures/pikos/checked-in.check.json"],
        );
    }

    #[test]
    fn pikos_development_passes_against_production() {
        let input = SchemaCheck {
            app: AppSchema::Development(fixture("pikos/development.ckdb")),
            production: fixture("pikos/production.ckdb"),
            build: None,
        };

        assert_golden(
            &input,
            ExitCode::Clean,
            expect_file!["../../schema-check/fixtures/pikos/development.check.txt"],
            expect_file!["../../schema-check/fixtures/pikos/development.check.json"],
        );
    }

    #[test]
    fn pikos_container_with_its_schema_file_fails() {
        let input = ContainerCheck {
            app: Some(fixture("pikos/checked-in.ckdb")),
            build: None,
        };

        assert_result_golden(
            schema_check_container(&input, &FixtureContainer(fixture("pikos"))),
            ExitCode::Findings,
            expect_file!["../../schema-check/fixtures/pikos/checked-in.check.txt"],
            expect_file!["../../schema-check/fixtures/pikos/checked-in.check.json"],
        );
    }

    #[test]
    fn pikos_container_development_passes() {
        let input = ContainerCheck {
            app: None,
            build: None,
        };

        assert_result_golden(
            schema_check_container(&input, &FixtureContainer(fixture("pikos"))),
            ExitCode::Clean,
            expect_file!["../../schema-check/fixtures/pikos/development.check.txt"],
            expect_file!["../../schema-check/fixtures/pikos/development.check.json"],
        );
    }

    #[test]
    fn a_missing_production_file_could_not_check() {
        let input = SchemaCheck {
            app: AppSchema::File(fixture("pikos/checked-in.ckdb")),
            production: fixture("missing.ckdb"),
            build: None,
        };

        assert_golden(
            &input,
            ExitCode::CouldNotCheck,
            expect_file!["../../schema-check/fixtures/missing.check.txt"],
            expect_file!["../../schema-check/fixtures/missing.check.json"],
        );
    }

    fn build(name: &str) -> Option<PathBuf> {
        Some(PathBuf::from("../app-build/fixtures").join(name))
    }

    #[test]
    fn a_build_signed_for_production_passes() {
        let input = SchemaCheck {
            app: AppSchema::Development(fixture("pikos/development.ckdb")),
            production: fixture("pikos/production.ckdb"),
            build: build("production.xcarchive"),
        };

        assert_golden(
            &input,
            ExitCode::Clean,
            expect_file!["../../app-build/fixtures/production.check.txt"],
            expect_file!["../../app-build/fixtures/production.check.json"],
        );
    }

    #[test]
    fn a_build_signed_for_development_fails() {
        let input = ContainerCheck {
            app: None,
            build: build("development/Example.app"),
        };

        assert_result_golden(
            schema_check_container(&input, &FixtureContainer(fixture("pikos"))),
            ExitCode::Findings,
            expect_file!["../../app-build/fixtures/development.check.txt"],
            expect_file!["../../app-build/fixtures/development.check.json"],
        );
    }
}
