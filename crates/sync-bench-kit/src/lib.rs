//! What every command returns: a report of findings, or an error saying why it couldn't check.
//! Both render as plain sentences for a person and as JSON for agents and CI, from the same
//! value, so the CLI and the MCP server can't say different things.

mod error;
pub mod files;
pub mod ids;
mod report;
pub mod rules;

pub use error::{Error, ErrorCode};
pub use report::{Finding, GithubCommit, Location, Report, Severity};

/// Where every page a command links to lives.
pub const SITE: &str = "https://syncbench.dev";

/// The version of every JSON document a command prints. Raise it when a field changes meaning or
/// goes away, since CI scripts and agents parse these outputs.
pub const SCHEMA_VERSION: u32 = 1;

/// The process exit codes. Scripts branch on them, so the numbers never change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitCode {
    /// Nothing found, or notes only.
    Clean = 0,
    /// At least one error-level finding.
    Findings = 1,
    /// The check couldn't run.
    CouldNotCheck = 2,
    /// The arguments were wrong. 64 is `EX_USAGE` from BSD's `sysexits.h`.
    Usage = 64,
}

impl From<ExitCode> for std::process::ExitCode {
    fn from(code: ExitCode) -> Self {
        Self::from(code as u8)
    }
}
