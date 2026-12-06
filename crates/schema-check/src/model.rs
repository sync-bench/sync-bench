use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// A container environment's schema, or the one an app's schema file declares. Maps and sets
/// rather than lists, because an export sorts its types and fields and a hand-written file
/// doesn't, and the two must compare equal when they say the same thing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Schema {
    pub record_types: BTreeMap<String, RecordType>,
    /// Roles the schema creates with `CREATE ROLE`. The built-in `_creator`, `_icloud` and
    /// `_world` are granted to without being created, so they never appear here.
    pub roles: BTreeSet<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordType {
    /// Every field the type lists, the `___`-prefixed system fields included.
    pub fields: BTreeMap<String, Field>,
    pub grants: BTreeSet<Grant>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub field_type: FieldType,
    pub encrypted: bool,
    pub queryable: bool,
    pub sortable: bool,
    pub searchable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldType {
    Asset,
    Bytes,
    Double,
    Int64,
    Location,
    Reference,
    String,
    Timestamp,
    List(Box<FieldType>),
}

/// Written the way a schema file spells it, so a finding reads like the file it came from.
impl fmt::Display for FieldType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Asset => f.write_str("ASSET"),
            Self::Bytes => f.write_str("BYTES"),
            Self::Double => f.write_str("DOUBLE"),
            Self::Int64 => f.write_str("INT64"),
            Self::Location => f.write_str("LOCATION"),
            Self::Reference => f.write_str("REFERENCE"),
            Self::String => f.write_str("STRING"),
            Self::Timestamp => f.write_str("TIMESTAMP"),
            Self::List(item) => write!(f, "LIST<{item}>"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Grant {
    pub permission: Permission,
    pub role: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Permission {
    Create,
    Read,
    Write,
}
