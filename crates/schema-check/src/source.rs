use std::fmt;

use sync_bench_kit::Error;

use crate::Schema;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Environment {
    Development,
    Production,
}

impl Environment {
    /// The name `cktool` and the CloudKit Console use.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Development => "development",
            Self::Production => "production",
        }
    }
}

impl fmt::Display for Environment {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// One container's schemas, read per environment. Commands take a source rather than reaching
/// CloudKit themselves, so tests hand them fixture files and only the CLI and the MCP server
/// depend on the crate that runs `cktool`.
pub trait SchemaSource {
    fn schema(&self, environment: Environment) -> Result<Schema, Error>;
}
