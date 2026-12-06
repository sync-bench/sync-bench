//! Every command as a function from its input to a report, so the CLI and the MCP server only
//! parse arguments and render what comes back.

#[cfg(test)]
mod broken_sync;
mod doctor;
mod explain;
mod lab;
mod lint;
mod recording_summarize;
mod schema_check;
mod schema_plan;

pub use doctor::{Doctor, doctor};
pub use explain::{Explain, Explanation, explain};
pub use lab::{LabReport, lab};
pub use lab_runner::{LabRun, Tests};
pub use lint::{Lint, lint};
pub use project_init::{Init, Setup, init};
pub use recording_summarize::{RecordingSummarize, Summary, recording_summarize};
pub use schema_check::{
    AppSchema, ContainerCheck, SchemaCheck, schema_check, schema_check_container,
};
pub use schema_plan::{SchemaPlan, schema_plan, schema_plan_container};
