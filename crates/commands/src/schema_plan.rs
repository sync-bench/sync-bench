use std::path::PathBuf;

use schema_check::{Environment, SchemaSource};
use sync_bench_kit::{Error, Report};

/// A deploy planned from two exports, so it can run offline or in CI without a token.
#[derive(Debug, Clone)]
pub struct SchemaPlan {
    pub development: PathBuf,
    pub production: PathBuf,
}

pub fn schema_plan(input: &SchemaPlan) -> Result<Report, Error> {
    let production = schema_check::read(&input.production)?;
    let development = schema_check::read(&input.development)?;

    Ok(schema_check::plan_deploy(&development, &production))
}

pub fn schema_plan_container(source: &impl SchemaSource) -> Result<Report, Error> {
    let production = source.schema(Environment::Production)?;
    let development = source.schema(Environment::Development)?;

    Ok(schema_check::plan_deploy(&development, &production))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use expect_test::expect_file;
    use sync_bench_kit::ExitCode;

    use super::{SchemaPlan, schema_plan};

    /// Pikos's schema file stands in for its Development once the file is imported there: the
    /// plan shows the field Production lacks going in for good.
    #[test]
    fn pikos_schema_file_deploys_one_permanent_field() {
        let input = SchemaPlan {
            development: PathBuf::from("../schema-check/fixtures/pikos/checked-in.ckdb"),
            production: PathBuf::from("../schema-check/fixtures/pikos/production.ckdb"),
        };

        let report = schema_plan(&input)
            .unwrap_or_else(|error| panic!("the plan couldn't run: {}", error.to_text()));

        assert_eq!(report.exit_code(), ExitCode::Clean);
        expect_file!["../../schema-check/fixtures/pikos/checked-in.plan.txt"]
            .assert_eq(&report.to_text());
        expect_file!["../../schema-check/fixtures/pikos/checked-in.plan.json"]
            .assert_eq(&report.to_json());
    }
}
