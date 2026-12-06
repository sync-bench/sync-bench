//! The MCP server: each command from `commands` registered as a tool, answering with the same JSON
//! the CLI prints with `--json`.

use std::path::PathBuf;

use cktool::Cktool;
use commands::{
    AppSchema, ContainerCheck, Doctor, Explain, Init, LabRun, Lint, RecordingSummarize,
    SchemaCheck, SchemaPlan, Tests,
};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolResult, ContentBlock, ErrorData, Implementation, ServerCapabilities, ServerConfig,
};
use rmcp::{ServerHandler, ServiceExt, schemars, tool, tool_handler, tool_router};
use serde::Deserialize;
use sync_bench_kit::{Error, Report, ids};

/// The schema check's arguments, named and combined as the CLI's flags are.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SchemaCheckArgs {
    /// The iCloud container to read Development and Production from, through `xcrun cktool`.
    /// The token comes from SYNC_BENCH_CKTOOL_TOKEN, or else cktool's keychain.
    pub container: Option<String>,
    /// The Apple Developer team the container belongs to. Required with `container`.
    pub team: Option<String>,
    /// The schema file the app ships with. What it declares and Production lacks is an error.
    pub app: Option<PathBuf>,
    /// An export of Development, for an app that ships no schema file.
    pub development: Option<PathBuf>,
    /// An export of Production, used instead of `container`.
    pub production: Option<PathBuf>,
    /// A signed .xcarchive or .app about to be uploaded. Its iCloud environment entitlement must
    /// say Production.
    pub build: Option<PathBuf>,
}

/// The deploy plan's arguments, named and combined as the CLI's flags are.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SchemaPlanArgs {
    /// The iCloud container to read Development and Production from, through `xcrun cktool`.
    /// The token comes from SYNC_BENCH_CKTOOL_TOKEN, or else cktool's keychain.
    pub container: Option<String>,
    /// The Apple Developer team the container belongs to. Required with `container`.
    pub team: Option<String>,
    /// An export of Development, used with `production` instead of `container`.
    pub development: Option<PathBuf>,
    /// An export of Production, used with `development` instead of `container`.
    pub production: Option<PathBuf>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct LintArgs {
    /// The app's source folder, or one Swift file or .xcdatamodeld. Folders are searched, skipping
    /// hidden ones, build output and dependencies.
    pub path: PathBuf,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DoctorArgs {
    /// The folder holding the app's .xcodeproj, XcodeGen project.yml or Tuist Project.swift, or
    /// that file itself. Each target's Release configuration is checked, and Swift files beside it
    /// are searched for container IDs.
    pub path: PathBuf,
}

/// No `force`: a tool call can't replace a file the repository already has. A person runs
/// `sync-bench init --force` for that.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InitArgs {
    /// The repository's root folder, with the app's .xcodeproj inside it.
    pub path: PathBuf,
    /// Say what would be written, and write nothing.
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ExplainArgs {
    /// A CloudKit error's code, such as 25 or (25/2035), or its name, such as quotaExceeded or
    /// CKErrorQuotaExceeded. Or a lint or doctor finding's code, such as lint.unique-constraint.
    pub error: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RecordingSummarizeArgs {
    /// The .jsonl file Sync Bench's probe wrote, one event per line.
    pub file: PathBuf,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct LabArgs {
    /// The Swift package whose tests run the catalogue with SyncBenchLab, run with `swift test`. With
    /// `scheme`, the Xcode project or workspace, or the folder holding one, run with
    /// `xcodebuild test`.
    pub path: PathBuf,
    /// Run the tests in an Xcode project with `xcodebuild test` and this scheme.
    pub scheme: Option<String>,
    /// Where `xcodebuild` runs the tests, as its `-destination` takes it, like
    /// 'platform=iOS Simulator,name=iPhone 17'. Needed for an iOS scheme; ignored without `scheme`.
    pub destination: Option<String>,
    /// Run only the case with this name, as a failure's replay command names it.
    pub case: Option<String>,
    /// Run every case on this seed only, instead of seeds drawn fresh.
    pub seed: Option<u64>,
}

const SCHEMA_PLAN_USAGE: &str =
    "Pass `container` with `team`, or pass `development` with `production`.";

const SCHEMA_CHECK_USAGE: &str = "Pass `container` with `team`, optionally with `app`; or pass \
    `production` with exactly one of `app` or `development`.";

#[derive(Debug, Clone)]
pub struct SyncBench {
    tool_router: ToolRouter<Self>,
}

impl Default for SyncBench {
    fn default() -> Self {
        Self {
            tool_router: Self::tool_router(),
        }
    }
}

#[tool_router]
impl SyncBench {
    #[tool(
        description = "Check a CloudKit schema against Production. Fails when Production lacks a type or field the app saves, or can't take a change. Returns the same JSON as `sync-bench schema check --json`."
    )]
    fn schema_check(
        &self,
        Parameters(args): Parameters<SchemaCheckArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(call_result(run_schema_check(args)?))
    }

    #[tool(
        description = "Show what deploying a CloudKit container's Development schema to Production would change, before anyone clicks Deploy. Each change Production can never undo says Permanent; a change Production can't take is an error. Returns the same JSON as `sync-bench schema plan --json`."
    )]
    fn schema_plan(
        &self,
        Parameters(args): Parameters<SchemaPlanArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(call_result(run_schema_plan(args)?))
    }

    #[tool(
        description = "Check an app's SwiftData models and Core Data model files for what CloudKit sync refuses: unique constraints, required attributes with no default, required relationships, relationships with no inverse and the Deny delete rule. Returns the same JSON as `sync-bench lint --json`."
    )]
    fn lint(&self, Parameters(args): Parameters<LintArgs>) -> Result<CallToolResult, ErrorData> {
        let path = inside_working_folder(args.path)?;

        Ok(call_result(commands::lint(&Lint { path })))
    }

    #[tool(
        description = "Check an Xcode project's setup for iCloud sync: the iCloud entitlement with CloudKit and a container, push, the remote-notification background mode on iOS, container IDs in code and Info.plist that the entitlements list, and the iCloud environment a Release build is signed for. Returns the same JSON as `sync-bench doctor --json`."
    )]
    fn doctor(
        &self,
        Parameters(args): Parameters<DoctorArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let path = inside_working_folder(args.path)?;

        Ok(call_result(commands::doctor(&Doctor { path })))
    }

    #[tool(
        description = "Set an app's repository up for Sync Bench: write the schema check's CI step for each CI service it already uses, the agent skill, and a Sync Bench section in AGENTS.md, then run doctor on the project. Keeps every file that exists, since replacing one is for a person to run as `sync-bench init --force`; `dry_run` writes nothing. Returns the same JSON as `sync-bench init --json`, listing each file and the steps left to the developer."
    )]
    fn init(&self, Parameters(args): Parameters<InitArgs>) -> Result<CallToolResult, ErrorData> {
        let input = Init {
            path: inside_working_folder(args.path)?,
            force: false,
            dry_run: args.dry_run,
        };

        Ok(match commands::init(&input) {
            Ok(setup) => CallToolResult::success(vec![ContentBlock::text(setup.to_json())]),
            Err(error) => CallToolResult::error(vec![ContentBlock::text(error.to_json())]),
        })
    }

    #[tool(
        description = "Say what a CloudKit error (CKError.Code) means, why it happens and what to do about it, with Apple's documentation for it. Takes the error's number or name. Given a lint or doctor finding's code instead, says what CloudKit refuses and why, with a before and after. Returns the same JSON as `sync-bench explain --json`."
    )]
    fn explain(&self, Parameters(args): Parameters<ExplainArgs>) -> CallToolResult {
        match commands::explain(&Explain { error: args.error }) {
            Ok(explanation) => {
                CallToolResult::success(vec![ContentBlock::text(explanation.to_json())])
            }
            Err(error) => CallToolResult::error(vec![ContentBlock::text(error.to_json())]),
        }
    }

    #[tool(
        description = "Run the simulated iCloud's failure catalogue, and the app's own cases, through a Swift package's tests with `swift test`, or an Xcode project's with `xcodebuild test` when `scheme` is given, and say which cases held on which seeds. Each failure says what must hold, what was seen instead, and the command that replays it; pass its `case` and `seed` to run only that again. Takes minutes, as a test run does. Returns the same JSON as `sync-bench lab --json`."
    )]
    fn lab(&self, Parameters(args): Parameters<LabArgs>) -> Result<CallToolResult, ErrorData> {
        let tests = match args.scheme {
            Some(scheme) => Tests::Xcode {
                scheme,
                destination: args.destination,
            },
            None => Tests::SwiftPackage,
        };
        let test = LabRun {
            path: inside_working_folder(args.path)?,
            tests,
            case: args.case,
            seed: args.seed,
        };

        Ok(match commands::lab(&test) {
            Ok(report) => CallToolResult::success(vec![ContentBlock::text(report.to_json())]),
            Err(error) => CallToolResult::error(vec![ContentBlock::text(error.to_json())]),
        })
    }

    #[tool(
        description = "Read a recording of what real iCloud did, written by Sync Bench's probe, and say per scenario and device what iCloud saved, deleted, refused with which CloudKit error and retry-after, and what each device fetched and ended up holding, in plain sentences. A run of the same event is one sentence with its count. Returns the same JSON as `sync-bench recording summarize --json`."
    )]
    fn recording_summarize(
        &self,
        Parameters(args): Parameters<RecordingSummarizeArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let path = inside_working_folder(args.file)?;

        Ok(
            match commands::recording_summarize(&RecordingSummarize { path }) {
                Ok(summary) => CallToolResult::success(vec![ContentBlock::text(summary.to_json())]),
                Err(error) => CallToolResult::error(vec![ContentBlock::text(error.to_json())]),
            },
        )
    }
}

impl SyncBench {
    /// Every tool's name, for the test that every CLI command has one.
    pub fn tool_names(&self) -> Vec<String> {
        self.tool_router
            .list_all()
            .into_iter()
            .map(|tool| tool.name.into_owned())
            .collect()
    }
}

/// Findings are a successful call, read from each one's severity; only "couldn't check" is a tool
/// error, as only it exits 2 from the CLI.
fn call_result(result: Result<Report, Error>) -> CallToolResult {
    match result {
        Ok(report) => CallToolResult::success(vec![ContentBlock::text(report.to_json())]),
        Err(error) => CallToolResult::error(vec![ContentBlock::text(error.to_json())]),
    }
}

/// The folder the server was started in bounds what a tool reads or writes, so a prompt that
/// steers an agent can't point one at a file elsewhere on this machine. A path is resolved, links
/// and `..` included, before it's compared. One that doesn't exist is passed on, since there's
/// nothing at it, and the command says it couldn't read it.
fn inside_working_folder(path: PathBuf) -> Result<PathBuf, ErrorData> {
    let refused = |reason: String| Err(ErrorData::invalid_params(reason, None));
    let folder = match std::env::current_dir().and_then(std::fs::canonicalize) {
        Ok(folder) => folder,
        Err(cause) => {
            return refused(format!(
                "Couldn't read the folder the MCP server was started in, which bounds what its tools read: {cause}. Start the server from the project's folder."
            ));
        }
    };

    let resolved = match std::fs::canonicalize(&path) {
        Ok(resolved) => resolved,
        Err(cause) if cause.kind() == std::io::ErrorKind::NotFound => return Ok(path),
        Err(cause) => {
            return refused(format!("Couldn't resolve `{}`: {cause}.", path.display()));
        }
    };

    if resolved.starts_with(&folder) {
        Ok(path)
    } else {
        refused(format!(
            "`{}` is outside {}, the folder the MCP server was started in. Sync Bench's tools read and write only inside it, so a prompt can't point them at files elsewhere on this machine. Pass a path inside it, or start the server from the project's folder.",
            path.display(),
            folder.display()
        ))
    }
}

fn inside_working_folder_if_given(path: Option<PathBuf>) -> Result<Option<PathBuf>, ErrorData> {
    path.map(inside_working_folder).transpose()
}

/// The container and team are typed into `cktool`'s arguments, so each has to have the shape of
/// one: a value starting with `-` would be read as an option.
fn cktool(container: &str, team: &str) -> Result<Cktool, ErrorData> {
    let invalid = |message: String| ErrorData::invalid_params(message, None);
    let container = ids::container_id(container).map_err(invalid)?;
    let team = ids::team_id(team).map_err(invalid)?;

    Ok(Cktool::from_environment(team, container))
}

fn run_schema_check(args: SchemaCheckArgs) -> Result<Result<Report, Error>, ErrorData> {
    let args = SchemaCheckArgs {
        app: inside_working_folder_if_given(args.app)?,
        development: inside_working_folder_if_given(args.development)?,
        production: inside_working_folder_if_given(args.production)?,
        build: inside_working_folder_if_given(args.build)?,
        ..args
    };

    match args {
        SchemaCheckArgs {
            container: Some(container),
            team: Some(team),
            app,
            development: None,
            production: None,
            build,
        } => Ok(commands::schema_check_container(
            &ContainerCheck { app, build },
            &cktool(&container, &team)?,
        )),
        SchemaCheckArgs {
            container: None,
            team: None,
            app: Some(file),
            development: None,
            production: Some(production),
            build,
        } => Ok(commands::schema_check(&SchemaCheck {
            app: AppSchema::File(file),
            production,
            build,
        })),
        SchemaCheckArgs {
            container: None,
            team: None,
            app: None,
            development: Some(development),
            production: Some(production),
            build,
        } => Ok(commands::schema_check(&SchemaCheck {
            app: AppSchema::Development(development),
            production,
            build,
        })),
        _ => Err(ErrorData::invalid_params(SCHEMA_CHECK_USAGE, None)),
    }
}

fn run_schema_plan(args: SchemaPlanArgs) -> Result<Result<Report, Error>, ErrorData> {
    let args = SchemaPlanArgs {
        development: inside_working_folder_if_given(args.development)?,
        production: inside_working_folder_if_given(args.production)?,
        ..args
    };

    match args {
        SchemaPlanArgs {
            container: Some(container),
            team: Some(team),
            development: None,
            production: None,
        } => Ok(commands::schema_plan_container(&cktool(&container, &team)?)),
        SchemaPlanArgs {
            container: None,
            team: None,
            development: Some(development),
            production: Some(production),
        } => Ok(commands::schema_plan(&SchemaPlan {
            development,
            production,
        })),
        _ => Err(ErrorData::invalid_params(SCHEMA_PLAN_USAGE, None)),
    }
}

#[tool_handler]
impl ServerHandler for SyncBench {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("sync-bench", env!("CARGO_PKG_VERSION")))
    }
}

/// Serves MCP on stdin and stdout until the client disconnects.
pub fn serve() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let runtime = tokio::runtime::Runtime::new()?;

    runtime.block_on(async {
        let service = SyncBench::default().serve(rmcp::transport::stdio()).await?;

        service.waiting().await?;

        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use rmcp::model::ErrorCode;

    use serde_json::json;

    use super::{InitArgs, SchemaCheckArgs, SchemaPlanArgs, run_schema_check, run_schema_plan};

    fn args() -> SchemaCheckArgs {
        SchemaCheckArgs {
            container: None,
            team: None,
            app: None,
            development: None,
            production: None,
            build: None,
        }
    }

    fn is_usage_error(args: SchemaCheckArgs) -> bool {
        run_schema_check(args).is_err_and(|error| error.code == ErrorCode::INVALID_PARAMS)
    }

    #[test]
    fn arguments_combine_as_the_cli_flags_do() {
        let file = || Some(PathBuf::from("missing.ckdb"));
        let container = || Some("iCloud.dev.example".to_owned());
        let team = || Some("ABCDE12345".to_owned());

        assert!(is_usage_error(args()));
        assert!(is_usage_error(SchemaCheckArgs {
            production: file(),
            ..args()
        }));
        assert!(is_usage_error(SchemaCheckArgs {
            app: file(),
            development: file(),
            production: file(),
            ..args()
        }));
        assert!(is_usage_error(SchemaCheckArgs {
            container: container(),
            ..args()
        }));
        assert!(is_usage_error(SchemaCheckArgs {
            container: container(),
            team: team(),
            production: file(),
            ..args()
        }));
        assert!(is_usage_error(SchemaCheckArgs {
            container: container(),
            team: team(),
            development: file(),
            ..args()
        }));
        assert!(!is_usage_error(SchemaCheckArgs {
            app: file(),
            production: file(),
            ..args()
        }));
        assert!(!is_usage_error(SchemaCheckArgs {
            development: file(),
            production: file(),
            ..args()
        }));
    }

    fn plan_args() -> SchemaPlanArgs {
        SchemaPlanArgs {
            container: None,
            team: None,
            development: None,
            production: None,
        }
    }

    fn is_plan_usage_error(args: SchemaPlanArgs) -> bool {
        run_schema_plan(args).is_err_and(|error| error.code == ErrorCode::INVALID_PARAMS)
    }

    #[test]
    fn plan_arguments_combine_as_the_cli_flags_do() {
        let file = || Some(PathBuf::from("missing.ckdb"));

        assert!(is_plan_usage_error(plan_args()));
        assert!(is_plan_usage_error(SchemaPlanArgs {
            production: file(),
            ..plan_args()
        }));
        assert!(is_plan_usage_error(SchemaPlanArgs {
            container: Some("iCloud.dev.example".to_owned()),
            team: Some("ABCDE12345".to_owned()),
            development: file(),
            production: file(),
        }));
        assert!(!is_plan_usage_error(SchemaPlanArgs {
            development: file(),
            production: file(),
            ..plan_args()
        }));
    }

    #[test]
    fn init_over_mcp_cant_replace_a_file() {
        let forced = serde_json::from_value::<InitArgs>(json!({ "path": ".", "force": true }));
        let plain = serde_json::from_value::<InitArgs>(json!({ "path": ".", "dry_run": true }));

        assert!(forced.is_err());
        assert!(plain.is_ok());
    }

    /// A schema export that exists, outside the folder the tests run in.
    fn export_outside(name: &str) -> PathBuf {
        let file =
            std::env::temp_dir().join(format!("sync-bench-mcp-{name}-{}.ckdb", std::process::id()));
        std::fs::copy("../schema-check/fixtures/pikos/production.ckdb", &file)
            .unwrap_or_else(|error| panic!("{error}"));
        file
    }

    #[test]
    fn a_path_outside_the_working_folder_is_refused() {
        let outside = export_outside("outside");
        let inside = || Some(PathBuf::from("Cargo.toml"));

        assert!(is_plan_usage_error(SchemaPlanArgs {
            development: Some(outside.clone()),
            production: Some(outside.clone()),
            ..plan_args()
        }));
        assert!(is_plan_usage_error(SchemaPlanArgs {
            development: Some(PathBuf::from(
                "../schema-check/fixtures/pikos/development.ckdb"
            )),
            production: inside(),
            ..plan_args()
        }));
        assert!(!is_plan_usage_error(SchemaPlanArgs {
            development: inside(),
            production: inside(),
            ..plan_args()
        }));
        std::fs::remove_file(outside).ok();
    }

    #[test]
    fn a_container_or_team_that_isnt_one_is_refused_before_cktool_runs() {
        for (container, team) in [
            ("iCloud.dev.example", "--token=stolen"),
            ("--output-file=/tmp/x", "ABCDE12345"),
            ("iCloud.dev.example\n", "ABCDE12345"),
        ] {
            assert!(
                is_plan_usage_error(SchemaPlanArgs {
                    container: Some(container.to_owned()),
                    team: Some(team.to_owned()),
                    ..plan_args()
                }),
                "{container} {team}"
            );
        }
    }
}
