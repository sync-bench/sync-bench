use std::io::Write;
use std::path::PathBuf;

use cktool::Cktool;
use clap::{ArgGroup, Args, Parser, Subcommand, ValueEnum};
use commands::{
    AppSchema, ContainerCheck, Doctor, Explain, Init, LabRun, Lint, RecordingSummarize,
    SchemaCheck, SchemaPlan, Tests,
};
use sync_bench_kit::{Error, ExitCode, GithubCommit, Report, ids};

/// Tests iCloud sync for Apple apps.
#[derive(Parser)]
#[command(name = "sync-bench", version, about, arg_required_else_help = true)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Set an app up for Sync Bench: the CI step, the agent skill and an AGENTS.md section.
    Init(InitArgs),
    /// Check a CloudKit schema against Production, or plan a deploy to it.
    Schema {
        #[command(subcommand)]
        command: SchemaCommand,
    },
    /// Fail on SwiftData models and Core Data model files that CloudKit sync refuses.
    Lint(LintArgs),
    /// Fail when an Xcode project's setup is missing something iCloud sync needs.
    Doctor(DoctorArgs),
    /// Say what a CloudKit error means, why it happens and what to do about it, or what a lint or
    /// doctor rule catches and how to fix it.
    Explain(ExplainArgs),
    /// Run the simulated iCloud's failure catalogue and the app's own cases through the Swift
    /// package's tests, and say which held on each seed.
    Lab(LabArgs),
    /// Read a recording of what real iCloud did, written by Sync Bench's probe.
    Recording {
        #[command(subcommand)]
        command: RecordingCommand,
    },
    /// Serve every command as an MCP tool on stdin and stdout.
    Mcp,
}

#[derive(Args)]
struct InitArgs {
    /// The repository's root folder, with the app's .xcodeproj inside it. The CI step is written
    /// for each service the repository already uses: GitHub Actions, Xcode Cloud, Bitrise,
    /// CircleCI or GitLab.
    #[arg(value_name = "PATH", default_value = ".")]
    path: PathBuf,

    /// Replace files that exist. A Sync Bench section already in AGENTS.md is kept even so.
    #[arg(long)]
    force: bool,

    /// Print what would be written, and write nothing.
    #[arg(long)]
    dry_run: bool,

    /// Print JSON for agents and CI.
    #[arg(long)]
    json: bool,
}

#[derive(Args)]
struct ExplainArgs {
    /// A CloudKit error's code, such as 25 or (25/2035), or its name, such as quotaExceeded or
    /// CKErrorQuotaExceeded. Or a lint or doctor finding's code, such as lint.unique-constraint.
    #[arg(value_name = "ERROR")]
    error: String,

    /// Print JSON for agents and CI.
    #[arg(long)]
    json: bool,
}

#[derive(Args)]
struct LabArgs {
    /// The Swift package whose tests run the catalogue with SyncBenchLab, run with `swift test`. With
    /// `--scheme`, the Xcode project or workspace, or the folder holding one, run with
    /// `xcodebuild test`.
    #[arg(value_name = "PATH", default_value = ".")]
    path: PathBuf,

    /// Run the tests in an Xcode project with `xcodebuild test` and this scheme, rather than a Swift
    /// package's with `swift test`.
    #[arg(long, value_name = "SCHEME")]
    scheme: Option<String>,

    /// Where `xcodebuild` runs the tests, as its `-destination` takes it, like
    /// 'platform=iOS Simulator,name=iPhone 17'. Needed for an iOS scheme.
    #[arg(long, value_name = "SPECIFIER", requires = "scheme")]
    destination: Option<String>,

    /// Run only the case with this name, as a failure's replay command names it.
    #[arg(long = "case", value_name = "NAME")]
    case_name: Option<String>,

    /// Run every case on this seed only, instead of seeds drawn fresh.
    #[arg(long, value_name = "SEED")]
    seed: Option<u64>,

    /// Print JSON for agents and CI.
    #[arg(long)]
    json: bool,
}

#[derive(Subcommand)]
enum RecordingCommand {
    /// Say per scenario and device what iCloud did, in plain sentences, and what each device ended
    /// up holding.
    Summarize(SummarizeArgs),
}

#[derive(Args)]
struct SummarizeArgs {
    /// The .jsonl file the probe wrote, one event per line.
    #[arg(value_name = "FILE")]
    file: PathBuf,

    /// Print JSON for agents and CI.
    #[arg(long)]
    json: bool,
}

#[derive(Args)]
struct LintArgs {
    /// The app's source folder, or one Swift file or .xcdatamodeld. Folders are searched, skipping
    /// hidden ones, build output and dependencies.
    #[arg(value_name = "PATH")]
    path: PathBuf,

    #[command(flatten)]
    output: OutputArgs,
}

#[derive(Args)]
struct DoctorArgs {
    /// The folder holding the app's .xcodeproj, XcodeGen project.yml or Tuist Project.swift, or
    /// that file itself. Each target's Release configuration is checked, and Swift files beside it
    /// are searched for container IDs.
    #[arg(value_name = "PATH")]
    path: PathBuf,

    #[command(flatten)]
    output: OutputArgs,
}

#[derive(Args)]
struct OutputArgs {
    /// Print JSON for agents and CI.
    #[arg(long, conflicts_with = "format")]
    json: bool,

    /// How to print the report: text, json, xcode, a line per finding for Xcode's issue navigator
    /// from a Run Script build phase, or github, the text with an annotation per finding for a
    /// GitHub Actions step.
    #[arg(long, value_enum, value_name = "FORMAT")]
    format: Option<Format>,
}

impl OutputArgs {
    fn format(&self) -> Format {
        match (self.json, self.format) {
            (true, _) => Format::Json,
            (false, format) => format.unwrap_or(Format::Text),
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Text,
    Json,
    Xcode,
    Github,
}

impl Format {
    fn from_json_flag(json: bool) -> Self {
        if json { Self::Json } else { Self::Text }
    }
}

#[derive(Subcommand)]
enum SchemaCommand {
    /// Fail when Production lacks a type or field the app saves, or can't take a change.
    Check(CheckArgs),
    /// Show what deploying Development to Production would change, and which changes are permanent.
    Plan(PlanArgs),
}

/// Both environments come from `--container`, or from a `--development` and a `--production` file.
#[derive(Args)]
#[command(group(ArgGroup::new("environments").required(true).args(["container", "production"])))]
struct PlanArgs {
    /// The iCloud container to read Development and Production from, through `xcrun cktool`. The
    /// token comes from SYNC_BENCH_CKTOOL_TOKEN, or else cktool's keychain.
    #[arg(long, value_name = "ID", requires = "team", value_parser = ids::container_id)]
    container: Option<String>,

    /// The Apple Developer team the container belongs to.
    #[arg(long, value_name = "ID", requires = "container", value_parser = ids::team_id)]
    team: Option<String>,

    /// An export of Development.
    #[arg(
        long,
        value_name = "FILE",
        requires = "production",
        conflicts_with = "container"
    )]
    development: Option<PathBuf>,

    /// An export of Production.
    #[arg(long, value_name = "FILE", requires = "development")]
    production: Option<PathBuf>,

    /// Print JSON for agents and CI.
    #[arg(long)]
    json: bool,
}

/// Production comes from `--container` or a `--production` file; the app's side from `--app`, a
/// `--development` file, or the container's Development.
#[derive(Args)]
#[command(group(ArgGroup::new("production_side").required(true).args(["container", "production"])))]
#[command(group(ArgGroup::new("files_app_side").args(["app", "development"])))]
struct CheckArgs {
    /// The iCloud container to read Development and Production from, through `xcrun cktool`. The
    /// token comes from SYNC_BENCH_CKTOOL_TOKEN, or else cktool's keychain.
    #[arg(long, value_name = "ID", requires = "team", value_parser = ids::container_id)]
    container: Option<String>,

    /// The Apple Developer team the container belongs to.
    #[arg(long, value_name = "ID", requires = "container", value_parser = ids::team_id)]
    team: Option<String>,

    /// The schema file the app ships with. What it declares and Production lacks is an error.
    #[arg(long, value_name = "FILE", conflicts_with = "development")]
    app: Option<PathBuf>,

    /// An export of Development, for an app that ships no schema file.
    #[arg(long, value_name = "FILE", conflicts_with = "container")]
    development: Option<PathBuf>,

    /// An export of Production.
    #[arg(long, value_name = "FILE", requires = "files_app_side")]
    production: Option<PathBuf>,

    /// A signed .xcarchive or .app about to be uploaded. Its iCloud environment entitlement must
    /// say Production.
    #[arg(long, value_name = "PATH")]
    build: Option<PathBuf>,

    #[command(flatten)]
    output: OutputArgs,
}

fn main() -> std::process::ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => return print_usage(&error).into(),
    };

    let exit_code = match cli.command {
        Command::Init(args) => init(args),
        Command::Schema {
            command: SchemaCommand::Check(args),
        } => schema_check(args),
        Command::Schema {
            command: SchemaCommand::Plan(args),
        } => schema_plan(args),
        Command::Lint(args) => print_result(
            commands::lint(&Lint { path: args.path }),
            args.output.format(),
        ),
        Command::Doctor(args) => print_result(
            commands::doctor(&Doctor { path: args.path }),
            args.output.format(),
        ),
        Command::Explain(args) => explain(args),
        Command::Lab(args) => lab(args),
        Command::Recording {
            command: RecordingCommand::Summarize(args),
        } => recording_summarize(args),
        Command::Mcp => serve_mcp(),
    };

    exit_code.into()
}

fn schema_check(args: CheckArgs) -> ExitCode {
    let format = args.output.format();
    let result = match (args.container, args.team, args.production) {
        (Some(container), Some(team), _) => {
            let input = ContainerCheck {
                app: args.app,
                build: args.build,
            };

            commands::schema_check_container(&input, &Cktool::from_environment(team, container))
        }
        (_, _, Some(production)) => {
            let app = match (args.app, args.development) {
                (Some(file), _) => AppSchema::File(file),
                (None, Some(development)) => AppSchema::Development(development),
                (None, None) => {
                    unreachable!("clap requires --app or --development with --production")
                }
            };

            commands::schema_check(&SchemaCheck {
                app,
                production,
                build: args.build,
            })
        }
        _ => unreachable!("clap requires --container and --team, or --production"),
    };

    print_result(result, format)
}

fn schema_plan(args: PlanArgs) -> ExitCode {
    let result = match (args.container, args.team, args.development, args.production) {
        (Some(container), Some(team), _, _) => {
            commands::schema_plan_container(&Cktool::from_environment(team, container))
        }
        (_, _, Some(development), Some(production)) => commands::schema_plan(&SchemaPlan {
            development,
            production,
        }),
        _ => {
            unreachable!("clap requires --container and --team, or --development and --production")
        }
    };

    print_result(result, Format::from_json_flag(args.json))
}

fn print_result(result: Result<Report, Error>, format: Format) -> ExitCode {
    match (result, format) {
        (Ok(report), Format::Text) => print_stdout(&report.to_text(), report.exit_code()),
        (Ok(report), Format::Json) => print_stdout(&report.to_json(), report.exit_code()),
        (Ok(report), Format::Xcode) => print_stdout(&report.to_xcode(), report.exit_code()),
        (Ok(report), Format::Github) => print_github(&report),
        (Err(error), Format::Xcode) => print_stdout(&error.to_xcode(), error.exit_code()),
        (Err(error), Format::Github) => print_stdout(&error.to_github(), error.exit_code()),
        (Err(error), format) => print_error(&error, matches!(format, Format::Json)),
    }
}

/// The report for the log and the annotations, and the same report as markdown appended to the
/// job summary when GitHub names its file. A summary that can't be written costs the run its
/// summary and not its result, so it's a warning rather than a failed check.
fn print_github(report: &Report) -> ExitCode {
    let mut output = report.to_github();
    let summary_file = std::env::var_os("GITHUB_STEP_SUMMARY").filter(|path| !path.is_empty());
    if let Some(path) = summary_file {
        let markdown = report.to_github_summary(GithubCommit::from_env().as_ref());
        let appended = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .and_then(|mut file| file.write_all(markdown.as_bytes()));
        if let Err(error) = appended {
            output.push_str(&format!(
                "::warning title=sync-bench couldn't write the job summary::Appending to {} failed: {error}\n",
                PathBuf::from(path).display()
            ));
        }
    }

    print_stdout(&output, report.exit_code())
}

fn init(args: InitArgs) -> ExitCode {
    let input = Init {
        path: args.path,
        force: args.force,
        dry_run: args.dry_run,
    };

    match commands::init(&input) {
        Ok(setup) => {
            let output = if args.json {
                setup.to_json()
            } else {
                setup.to_text()
            };

            print_stdout(&output, setup.exit_code())
        }
        Err(error) => print_error(&error, args.json),
    }
}

fn explain(args: ExplainArgs) -> ExitCode {
    match commands::explain(&Explain { error: args.error }) {
        Ok(explanation) => {
            let output = if args.json {
                explanation.to_json()
            } else {
                explanation.to_text()
            };

            print_stdout(&output, ExitCode::Clean)
        }
        Err(error) => print_error(&error, args.json),
    }
}

fn lab(args: LabArgs) -> ExitCode {
    let tests = match args.scheme {
        Some(scheme) => Tests::Xcode {
            scheme,
            destination: args.destination,
        },
        None => Tests::SwiftPackage,
    };
    let test = LabRun {
        path: args.path,
        tests,
        case: args.case_name,
        seed: args.seed,
    };

    match commands::lab(&test) {
        Ok(report) => {
            let output = if args.json {
                report.to_json()
            } else {
                report.to_text()
            };

            print_stdout(&output, report.exit_code())
        }
        Err(error) => print_error(&error, args.json),
    }
}

fn recording_summarize(args: SummarizeArgs) -> ExitCode {
    match commands::recording_summarize(&RecordingSummarize { path: args.file }) {
        Ok(summary) => {
            let output = if args.json {
                summary.to_json()
            } else {
                summary.to_text()
            };

            print_stdout(&output, ExitCode::Clean)
        }
        Err(error) => print_error(&error, args.json),
    }
}

fn print_stdout(output: &str, exit_code: ExitCode) -> ExitCode {
    match std::io::stdout().write_all(output.as_bytes()) {
        Ok(()) => exit_code,
        Err(_) => ExitCode::CouldNotCheck,
    }
}

/// JSON always goes to stdout, an error included, so a script reads one stream whatever happened.
fn print_error(error: &Error, json: bool) -> ExitCode {
    let written = if json {
        std::io::stdout().write_all(error.to_json().as_bytes())
    } else {
        std::io::stderr().write_all(error.to_text().as_bytes())
    };

    match written {
        Ok(()) => error.exit_code(),
        Err(_) => ExitCode::CouldNotCheck,
    }
}

fn serve_mcp() -> ExitCode {
    match sync_bench_mcp::serve() {
        Ok(()) => ExitCode::Clean,
        Err(error) => {
            let message = format!("error: the MCP server stopped: {error}\n");

            // stdout belongs to the MCP client, and a failed write to stderr has nowhere to go.
            std::io::stderr().write_all(message.as_bytes()).ok();

            ExitCode::CouldNotCheck
        }
    }
}

fn print_usage(error: &clap::Error) -> ExitCode {
    let exit_code = usage_exit_code(error);

    match error.print() {
        Ok(()) => exit_code,
        Err(_) => ExitCode::CouldNotCheck,
    }
}

/// clap exits 2 on bad arguments, which this CLI uses for "couldn't check".
fn usage_exit_code(error: &clap::Error) -> ExitCode {
    let is_help_or_version = !error.use_stderr();

    if is_help_or_version {
        ExitCode::Clean
    } else {
        ExitCode::Usage
    }
}

#[cfg(test)]
mod tests {
    use super::{Cli, usage_exit_code};
    use clap::{CommandFactory, Parser};
    use clap_complete::{Generator, Shell};
    use expect_test::expect_file;
    use serde_json::{Value, json};
    use sync_bench_kit::ExitCode;
    use sync_bench_mcp::SyncBench;

    #[test]
    fn arguments_are_well_formed() {
        Cli::command().debug_assert();
    }

    /// A command's MCP tool is named for its path, `schema check` as `schema_check`.
    fn leaf_command_paths(command: &clap::Command, prefix: &str, paths: &mut Vec<String>) {
        for subcommand in command.get_subcommands() {
            let path = format!("{prefix}{}", subcommand.get_name());
            let is_leaf = subcommand.get_subcommands().next().is_none();

            if is_leaf {
                paths.push(path);
            } else {
                leaf_command_paths(subcommand, &format!("{path}_"), paths);
            }
        }
    }

    #[test]
    fn every_command_is_also_an_mcp_tool() {
        let mut commands = Vec::new();
        leaf_command_paths(&Cli::command(), "", &mut commands);
        commands.retain(|path| path != "mcp" && path != "help");
        commands.sort();

        let mut tools = SyncBench::default().tool_names();
        tools.sort();

        assert_eq!(commands, tools);
    }

    /// A positional argument is listed by its value name, `<PATH>`, with no separate value.
    fn flag_reference(arg: &clap::Arg) -> Value {
        let takes_value = arg.get_action().takes_values();
        let value = arg
            .get_value_names()
            .and_then(|names| names.first())
            .filter(|_| takes_value)
            .map(ToString::to_string);
        let (flag, value) = match (arg.get_long(), value) {
            (Some(long), value) => (format!("--{long}"), value),
            (None, value) => (format!("<{}>", value.unwrap_or_default()), None),
        };

        json!({
            "flag": flag,
            "value": value,
            "help": arg.get_help().map(ToString::to_string),
        })
    }

    fn command_reference(command: &clap::Command, path: &[&str]) -> Value {
        let flags: Vec<Value> = command
            .get_arguments()
            .filter(|arg| arg.get_id() != "help")
            .map(flag_reference)
            .collect();

        json!({
            "command": format!("sync-bench {}", path.join(" ")),
            "about": command.get_about().map(ToString::to_string),
            "mcpTool": path.join("_"),
            "flags": flags,
        })
    }

    /// The Pikos fixture whose Production lacks a field, run as a user would type it. The output
    /// is what `commands::schema_check` returns, which the binary's own tests hold it to.
    fn schema_check_example() -> Value {
        let (app, production) = (
            "../schema-check/fixtures/pikos/checked-in.ckdb",
            "../schema-check/fixtures/pikos/production.ckdb",
        );
        let args = [
            "sync-bench",
            "schema",
            "check",
            "--app",
            app,
            "--production",
            production,
            "--json",
        ];

        assert_eq!(exit_code_for(&args), None);

        let input = commands::SchemaCheck {
            app: commands::AppSchema::File(app.into()),
            production: production.into(),
            build: None,
        };
        let output = commands::schema_check(&input)
            .unwrap_or_else(|error| panic!("the example couldn't check: {}", error.to_text()));
        let json: Value = serde_json::from_str(&output.to_json())
            .unwrap_or_else(|error| panic!("the example's output isn't JSON: {error}"));

        json!({
            "command": "sync-bench schema check --app checked-in.ckdb --production production.ckdb --json",
            "exitCode": output.exit_code() as u8,
            "output": json,
        })
    }

    /// The site's CLI reference page reads this file, so a flag added, renamed or reworded here
    /// fails this test until the file is regenerated with `UPDATE_EXPECT=1`.
    #[test]
    fn the_site_reference_matches_the_cli() {
        let cli = Cli::command();
        let schema_check = cli
            .find_subcommand("schema")
            .and_then(|schema| schema.find_subcommand("check"))
            .unwrap_or_else(|| panic!("sync-bench has no schema check command"));
        let mcp = cli
            .find_subcommand("mcp")
            .unwrap_or_else(|| panic!("sync-bench has no mcp command"));
        let lint = cli
            .find_subcommand("lint")
            .unwrap_or_else(|| panic!("sync-bench has no lint command"));
        let doctor = cli
            .find_subcommand("doctor")
            .unwrap_or_else(|| panic!("sync-bench has no doctor command"));
        let schema_plan = cli
            .find_subcommand("schema")
            .and_then(|schema| schema.find_subcommand("plan"))
            .unwrap_or_else(|| panic!("sync-bench has no schema plan command"));
        let explain = cli
            .find_subcommand("explain")
            .unwrap_or_else(|| panic!("sync-bench has no explain command"));
        let init = cli
            .find_subcommand("init")
            .unwrap_or_else(|| panic!("sync-bench has no init command"));
        let recording_summarize = cli
            .find_subcommand("recording")
            .and_then(|recording| recording.find_subcommand("summarize"))
            .unwrap_or_else(|| panic!("sync-bench has no recording summarize command"));
        let lab = cli
            .find_subcommand("lab")
            .unwrap_or_else(|| panic!("sync-bench has no lab command"));

        let mut commands = Vec::new();
        leaf_command_paths(&cli, "", &mut commands);
        commands.retain(|path| path != "help");
        commands.sort();

        assert_eq!(
            commands,
            [
                "doctor",
                "explain",
                "init",
                "lab",
                "lint",
                "mcp",
                "recording_summarize",
                "schema_check",
                "schema_plan"
            ],
            "a new command needs its entry in the site's CLI reference"
        );

        let mut schema_check = command_reference(schema_check, &["schema", "check"]);
        schema_check["example"] = schema_check_example();

        let schema_plan = command_reference(schema_plan, &["schema", "plan"]);
        let lint = command_reference(lint, &["lint"]);
        let doctor = command_reference(doctor, &["doctor"]);
        let explain = command_reference(explain, &["explain"]);
        let init = command_reference(init, &["init"]);
        let recording_summarize =
            command_reference(recording_summarize, &["recording", "summarize"]);
        let lab = command_reference(lab, &["lab"]);

        let mut mcp = command_reference(mcp, &["mcp"]);
        mcp["mcpTool"] = Value::Null;

        let exit_codes = [
            (ExitCode::Clean, "Nothing found, or notes only."),
            (ExitCode::Findings, "At least one error-level finding."),
            (ExitCode::CouldNotCheck, "The check couldn't run."),
            (ExitCode::Usage, "The arguments were wrong."),
        ]
        .map(|(code, means)| json!({ "code": code as u8, "means": means }));

        let reference = json!({
            "about": cli.get_about().map(ToString::to_string),
            "commands": [init, schema_check, schema_plan, lint, doctor, explain, recording_summarize, lab, mcp],
            "exitCodes": exit_codes,
        });

        expect_file!["../../../site/src/data/cli.json"].assert_eq(&format!("{reference:#}\n"));
    }

    /// A man page per command, named as git names its own, `sync-bench-schema-check.1`.
    fn man_pages(command: &clap::Command, pages: &mut Vec<(String, String)>) {
        let name = command
            .get_display_name()
            .unwrap_or_else(|| command.get_name())
            .to_string();
        let mut page = Vec::new();

        let footer = command
            .clone()
            .name("sync-bench")
            .version(env!("CARGO_PKG_VERSION"));

        clap_mangen::Man::new(footer)
            .title(&name)
            .render(&mut page)
            .unwrap_or_else(|error| panic!("couldn't render the man page for {name}: {error}"));
        pages.push((format!("{name}.1"), utf8(page, &name)));

        for subcommand in command.get_subcommands() {
            let is_help = subcommand.get_name() == "help";

            if !is_help {
                man_pages(subcommand, pages);
            }
        }
    }

    fn utf8(bytes: Vec<u8>, what: &str) -> String {
        String::from_utf8(bytes).unwrap_or_else(|error| panic!("{what} isn't UTF-8: {error}"))
    }

    /// The release tarball ships these files and the Homebrew formula installs them, so a command
    /// or flag added, renamed or reworded, or a version bump, fails this test until they're
    /// regenerated with `UPDATE_EXPECT=1`.
    #[test]
    fn the_shipped_completions_and_man_pages_match_the_cli() {
        for shell in [Shell::Zsh, Shell::Bash, Shell::Fish] {
            let file = shell.file_name("sync-bench");
            let mut script = Vec::new();

            clap_complete::generate(shell, &mut Cli::command(), "sync-bench", &mut script);
            expect_file![format!("../share/completions/{file}")].assert_eq(&utf8(script, &file));
        }

        let mut cli = Cli::command();
        cli.build();
        let mut pages = Vec::new();
        man_pages(&cli, &mut pages);

        for (file, page) in &pages {
            expect_file![format!("../share/man/{file}")].assert_eq(page);
        }

        let mut expected: Vec<&str> = pages.iter().map(|(file, _)| file.as_str()).collect();
        expected.sort_unstable();
        let man_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/share/man");
        let mut shipped: Vec<String> = std::fs::read_dir(man_dir)
            .unwrap_or_else(|error| panic!("couldn't read {man_dir}: {error}"))
            .map(|entry| {
                entry
                    .unwrap_or_else(|error| panic!("couldn't read {man_dir}: {error}"))
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        shipped.sort_unstable();

        assert_eq!(
            shipped, expected,
            "share/man holds a page for a command the CLI no longer has; delete it"
        );
    }

    fn exit_code_for(args: &[&str]) -> Option<ExitCode> {
        Cli::try_parse_from(args)
            .err()
            .map(|error| usage_exit_code(&error))
    }

    #[test]
    fn bad_arguments_exit_with_usage_and_help_exits_clean() {
        let no_app_side = ["sync-bench", "schema", "check", "--production", "p.ckdb"];
        let both_app_sides = [
            "sync-bench",
            "schema",
            "check",
            "--app",
            "a.ckdb",
            "--development",
            "d.ckdb",
            "--production",
            "p.ckdb",
        ];

        assert_eq!(exit_code_for(&no_app_side), Some(ExitCode::Usage));
        assert_eq!(exit_code_for(&both_app_sides), Some(ExitCode::Usage));
        assert_eq!(exit_code_for(&["sync-bench"]), Some(ExitCode::Usage));
        assert_eq!(
            exit_code_for(&["sync-bench", "--help"]),
            Some(ExitCode::Clean)
        );
    }

    #[test]
    fn a_schema_file_or_development_is_enough() {
        let with_app = [
            "sync-bench",
            "schema",
            "check",
            "--app",
            "a.ckdb",
            "--production",
            "p.ckdb",
        ];
        let with_development = [
            "sync-bench",
            "schema",
            "check",
            "--development",
            "d.ckdb",
            "--production",
            "p.ckdb",
            "--json",
        ];

        assert_eq!(exit_code_for(&with_app), None);
        assert_eq!(exit_code_for(&with_development), None);
    }

    #[test]
    fn a_plan_takes_a_container_or_both_exports() {
        let plan = ["sync-bench", "schema", "plan"];
        let container = ["--container", "iCloud.dev.example", "--team", "ABCDE12345"];
        let files = ["--development", "d.ckdb", "--production", "p.ckdb"];
        let with = |extra: &[&'static str]| [&plan[..], extra].concat();

        assert_eq!(exit_code_for(&with(&container)), None);
        assert_eq!(exit_code_for(&with(&files)), None);
        assert_eq!(exit_code_for(&plan), Some(ExitCode::Usage));
        assert_eq!(
            exit_code_for(&with(&["--production", "p.ckdb"])),
            Some(ExitCode::Usage)
        );
        assert_eq!(
            exit_code_for(&with(&[&container[..], &files[..]].concat())),
            Some(ExitCode::Usage)
        );
    }

    #[test]
    fn a_container_or_team_that_isnt_one_is_a_usage_error() {
        for (container, team) in [
            ("iCloud.dev.example", "--token=stolen"),
            ("iCloud.dev.example", "TEAM123"),
            ("--output-file=/tmp/x", "ABCDE12345"),
            ("dev.example", "ABCDE12345"),
        ] {
            let args = [
                "sync-bench",
                "schema",
                "plan",
                "--container",
                container,
                "--team",
                team,
            ];

            assert_eq!(
                exit_code_for(&args),
                Some(ExitCode::Usage),
                "{container} {team}"
            );
        }
    }

    #[test]
    fn a_container_needs_its_team_and_reads_production_itself() {
        let check = ["sync-bench", "schema", "check"];
        let container = ["--container", "iCloud.dev.example", "--team", "ABCDE12345"];
        let with = |extra: &[&'static str]| [&check[..], extra].concat();

        assert_eq!(exit_code_for(&with(&container)), None);
        assert_eq!(
            exit_code_for(&with(&[&container[..], &["--app", "a.ckdb"]].concat())),
            None
        );
        assert_eq!(
            exit_code_for(&with(&["--container", "iCloud.dev.example"])),
            Some(ExitCode::Usage)
        );
        assert_eq!(
            exit_code_for(&with(
                &[&container[..], &["--production", "p.ckdb"]].concat()
            )),
            Some(ExitCode::Usage)
        );
        assert_eq!(
            exit_code_for(&with(
                &[&container[..], &["--development", "d.ckdb"]].concat()
            )),
            Some(ExitCode::Usage)
        );
    }
}
