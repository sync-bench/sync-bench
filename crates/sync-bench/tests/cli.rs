//! The built binary run as a user runs it: which stream each output lands on, and the exit code
//! the shell sees. Output is held to the same golden files as the command's own tests.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use expect_test::expect_file;
use serde_json::{Value, json};

const FIXTURES: &str = "../schema-check/fixtures";

fn sync_bench(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sync-bench"))
        .args(args)
        .output()
        .unwrap_or_else(|error| panic!("couldn't run the built sync-bench: {error}"))
}

fn fixture(name: &str) -> String {
    Path::new(FIXTURES).join(name).display().to_string()
}

/// The MCP server runs from `crates`, since its tools refuse a path outside the folder it was
/// started in and the fixtures sit beside this crate.
const MCP_FOLDER: &str = "..";

fn mcp_fixture(name: &str) -> String {
    Path::new("schema-check/fixtures")
        .join(name)
        .display()
        .to_string()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec())
        .unwrap_or_else(|error| panic!("sync-bench printed bytes that aren't UTF-8: {error}"))
}

fn check_files(app_flag: &str, app: &str, production: &str, json: bool) -> Output {
    let (app, production) = (fixture(app), fixture(production));
    let mut args = vec![
        "schema",
        "check",
        app_flag,
        &app,
        "--production",
        &production,
    ];

    if json {
        args.push("--json");
    }

    sync_bench(&args)
}

#[test]
fn findings_print_to_stdout_and_exit_1() {
    let output = check_files(
        "--app",
        "pikos/checked-in.ckdb",
        "pikos/production.ckdb",
        false,
    );

    assert_eq!(output.status.code(), Some(1));
    expect_file!["../../schema-check/fixtures/pikos/checked-in.check.txt"]
        .assert_eq(&text(&output.stdout));
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn a_clean_check_prints_json_to_stdout_and_exits_0() {
    let output = check_files(
        "--development",
        "pikos/development.ckdb",
        "pikos/production.ckdb",
        true,
    );

    assert_eq!(output.status.code(), Some(0));
    expect_file!["../../schema-check/fixtures/pikos/development.check.json"]
        .assert_eq(&text(&output.stdout));
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn could_not_check_prints_text_to_stderr_and_exits_2() {
    let output = check_files("--app", "pikos/checked-in.ckdb", "missing.ckdb", false);

    assert_eq!(output.status.code(), Some(2));
    assert_eq!(text(&output.stdout), "");
    expect_file!["../../schema-check/fixtures/missing.check.txt"].assert_eq(&text(&output.stderr));
}

#[test]
fn could_not_check_with_json_prints_to_stdout_and_exits_2() {
    let output = check_files("--app", "pikos/checked-in.ckdb", "missing.ckdb", true);

    assert_eq!(output.status.code(), Some(2));
    expect_file!["../../schema-check/fixtures/missing.check.json"].assert_eq(&text(&output.stdout));
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn lint_findings_print_to_stdout_and_exit_1() {
    let output = sync_bench(&["lint", "../model-lint/fixtures/broken"]);

    assert_eq!(output.status.code(), Some(1));
    expect_file!["../../model-lint/fixtures/broken.lint.txt"].assert_eq(&text(&output.stdout));
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn doctor_findings_print_to_stdout_and_exit_1() {
    let output = sync_bench(&["doctor", "../project-doctor/fixtures/broken"]);

    assert_eq!(output.status.code(), Some(1));
    expect_file!["../../project-doctor/fixtures/broken.doctor.txt"]
        .assert_eq(&text(&output.stdout));
    assert_eq!(text(&output.stderr), "");
}

/// Xcode output names files by absolute path, so the golden file holds `$CRATE` for this crate's
/// folder, which the binary runs in. The binary prints paths with symlinks resolved, so the folder
/// is resolved too, or a clone under macOS's `/tmp` would print `/private/tmp` and never match.
fn xcode_output(output: &Output) -> String {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .canonicalize()
        .unwrap_or_else(|error| panic!("couldn't resolve this crate's folder: {error}"));

    text(&output.stdout).replace(&crate_dir.display().to_string(), "$CRATE")
}

#[test]
fn lint_for_xcode_prints_a_line_per_finding_and_exits_1() {
    let output = sync_bench(&["lint", "../model-lint/fixtures/broken", "--format", "xcode"]);

    assert_eq!(output.status.code(), Some(1));
    expect_file!["../../model-lint/fixtures/broken.lint.xcode.txt"]
        .assert_eq(&xcode_output(&output));
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn doctor_for_xcode_prints_a_line_per_finding_and_exits_1() {
    let output = sync_bench(&[
        "doctor",
        "../project-doctor/fixtures/broken",
        "--format",
        "xcode",
    ]);

    assert_eq!(output.status.code(), Some(1));
    expect_file!["../../project-doctor/fixtures/broken.doctor.xcode.txt"]
        .assert_eq(&xcode_output(&output));
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn a_schema_check_for_xcode_that_could_not_check_prints_one_error_line_and_exits_2() {
    let (app, production) = (fixture("pikos/checked-in.ckdb"), fixture("missing.ckdb"));
    let output = sync_bench(&[
        "schema",
        "check",
        "--app",
        &app,
        "--production",
        &production,
        "--format",
        "xcode",
    ]);

    assert_eq!(output.status.code(), Some(2));
    expect_file!["../../schema-check/fixtures/missing.check.xcode.txt"]
        .assert_eq(&text(&output.stdout));
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn lint_for_github_prints_the_report_then_an_annotation_per_finding_and_exits_1() {
    let output = sync_bench(&[
        "lint",
        "../model-lint/fixtures/broken",
        "--format",
        "github",
    ]);

    assert_eq!(output.status.code(), Some(1));
    expect_file!["../../model-lint/fixtures/broken.lint.github.txt"]
        .assert_eq(&text(&output.stdout));
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn a_schema_check_for_github_that_could_not_check_prints_one_annotation_and_exits_2() {
    let (app, production) = (fixture("pikos/checked-in.ckdb"), fixture("missing.ckdb"));
    let output = sync_bench(&[
        "schema",
        "check",
        "--app",
        &app,
        "--production",
        &production,
        "--format",
        "github",
    ]);

    assert_eq!(output.status.code(), Some(2));
    expect_file!["../../schema-check/fixtures/missing.check.github.txt"]
        .assert_eq(&text(&output.stdout));
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn json_and_a_format_together_are_bad_arguments() {
    let output = sync_bench(&["lint", ".", "--json", "--format", "xcode"]);

    assert_eq!(output.status.code(), Some(64));
}

#[test]
fn bad_arguments_print_usage_to_stderr_and_exit_64() {
    let output = sync_bench(&["schema", "check", "--production", "p.ckdb"]);

    assert_eq!(output.status.code(), Some(64));
    assert_eq!(text(&output.stdout), "");
    assert!(text(&output.stderr).contains("Usage: sync-bench schema check"));
}

#[test]
fn help_prints_to_stdout_and_exits_0() {
    let output = sync_bench(&["--help"]);

    assert_eq!(output.status.code(), Some(0));
    assert!(text(&output.stdout).contains("Usage: sync-bench"));
}

/// Each request is one line of JSON-RPC. Stdin closes after the last, which ends the server once
/// it has answered.
fn sync_bench_mcp(requests: &[Value]) -> Vec<Value> {
    let mut server = Command::new(env!("CARGO_BIN_EXE_sync-bench"))
        .arg("mcp")
        .current_dir(MCP_FOLDER)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("couldn't start the built sync-bench mcp: {error}"));
    let mut stdin = server
        .stdin
        .take()
        .unwrap_or_else(|| panic!("sync-bench mcp has no stdin"));

    for request in requests {
        writeln!(stdin, "{request}")
            .unwrap_or_else(|error| panic!("couldn't write to sync-bench mcp: {error}"));
    }

    drop(stdin);

    let output = server
        .wait_with_output()
        .unwrap_or_else(|error| panic!("sync-bench mcp didn't exit: {error}"));

    assert_eq!(output.status.code(), Some(0));

    text(&output.stdout)
        .lines()
        .map(|line| {
            serde_json::from_str(line).unwrap_or_else(|error| {
                panic!("sync-bench mcp printed a line that isn't JSON: {error}")
            })
        })
        .collect()
}

fn tool_over_mcp(tool: &str, arguments: Value) -> Vec<Value> {
    sync_bench_mcp(&[
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "cli-test", "version": "1" }
            }
        }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": { "name": tool, "arguments": arguments }
        }),
    ])
}

fn schema_check_over_mcp(arguments: Value) -> Vec<Value> {
    tool_over_mcp("schema_check", arguments)
}

fn tool_call_response(responses: &[Value]) -> &Value {
    responses
        .iter()
        .find(|response| response["id"] == 2)
        .unwrap_or_else(|| panic!("sync-bench mcp didn't answer the tool call: {responses:?}"))
}

#[test]
fn the_mcp_server_names_itself() {
    let responses = schema_check_over_mcp(json!({}));

    assert_eq!(responses[0]["result"]["serverInfo"]["name"], "sync-bench");
}

#[test]
fn the_mcp_tool_answers_with_the_cli_json() {
    let responses = schema_check_over_mcp(json!({
        "app": mcp_fixture("pikos/checked-in.ckdb"),
        "production": mcp_fixture("pikos/production.ckdb"),
    }));
    let result = &tool_call_response(&responses)["result"];

    assert_eq!(result["isError"], false);
    expect_file!["../../schema-check/fixtures/pikos/checked-in.check.json"]
        .assert_eq(result["content"][0]["text"].as_str().unwrap_or_default());
}

#[test]
fn could_not_check_over_mcp_is_a_tool_error_with_the_cli_json() {
    // The golden names the missing file as the CLI's test passes it. Nothing is at that path from
    // the server's folder either, so it's passed on and the check says it couldn't read it.
    let responses = schema_check_over_mcp(json!({
        "app": mcp_fixture("pikos/checked-in.ckdb"),
        "production": fixture("missing.ckdb"),
    }));
    let result = &tool_call_response(&responses)["result"];

    assert_eq!(result["isError"], true);
    expect_file!["../../schema-check/fixtures/missing.check.json"]
        .assert_eq(result["content"][0]["text"].as_str().unwrap_or_default());
}

#[test]
fn bad_arguments_over_mcp_are_invalid_params() {
    let responses =
        schema_check_over_mcp(json!({ "production": mcp_fixture("pikos/production.ckdb") }));
    let error = &tool_call_response(&responses)["error"];

    assert_eq!(error["code"], -32602);
}

#[test]
fn the_lint_tool_answers_with_the_cli_json() {
    let responses = tool_over_mcp("lint", json!({ "path": "model-lint/fixtures/broken" }));
    let result = &tool_call_response(&responses)["result"];

    assert_eq!(result["isError"], false);
    expect_file!["../../model-lint/fixtures/broken.lint.json"]
        .assert_eq(result["content"][0]["text"].as_str().unwrap_or_default());
}

#[test]
fn the_doctor_tool_answers_with_the_cli_json() {
    let responses = tool_over_mcp(
        "doctor",
        json!({ "path": "project-doctor/fixtures/broken" }),
    );
    let result = &tool_call_response(&responses)["result"];

    assert_eq!(result["isError"], false);
    expect_file!["../../project-doctor/fixtures/broken.doctor.json"]
        .assert_eq(result["content"][0]["text"].as_str().unwrap_or_default());
}

#[test]
fn explain_prints_to_stdout_and_exits_0() {
    let output = sync_bench(&["explain", "(25/2035)"]);

    assert_eq!(output.status.code(), Some(0));
    assert!(text(&output.stdout).starts_with("CKError.Code.quotaExceeded (25): "));
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn an_unknown_error_prints_to_stderr_and_exits_2() {
    let output = sync_bench(&["explain", "999"]);

    assert_eq!(output.status.code(), Some(2));
    assert_eq!(text(&output.stdout), "");
    assert!(text(&output.stderr).starts_with("error[explain.unknown-error]: "));
}

#[test]
fn the_explain_tool_answers_with_the_cli_json() {
    let cli = sync_bench(&["explain", "quotaExceeded", "--json"]);
    let responses = tool_over_mcp("explain", json!({ "error": "quotaExceeded" }));
    let result = &tool_call_response(&responses)["result"];

    assert_eq!(result["isError"], false);
    assert_eq!(
        result["content"][0]["text"].as_str().unwrap_or_default(),
        text(&cli.stdout)
    );
}
