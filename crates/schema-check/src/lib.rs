//! Reads a CloudKit schema file into a model, compares an app's schema with Production's, and
//! plans a deploy of Development to Production.

mod compare;
mod model;
mod parse;
mod plan;
mod source;

#[cfg(test)]
mod tests;

use std::path::Path;

use sync_bench_kit::{Error, ErrorCode, files};

pub use compare::{compare_development, compare_schema_file};
pub use model::{Field, FieldType, Grant, Permission, RecordType, Schema};
pub use parse::{ParseError, parse};
pub use plan::plan_deploy;
pub use source::{Environment, SchemaSource};

pub fn read(path: &Path) -> Result<Schema, Error> {
    let subject = path.display().to_string();

    let text = files::read_text(path)
        .map_err(|cause| Error::new(ErrorCode::SchemaFileUnreadable, &subject).with_cause(cause))?;

    parse(&text)
        .map_err(|cause| Error::new(ErrorCode::SchemaFileInvalid, subject).with_cause(cause))
}
