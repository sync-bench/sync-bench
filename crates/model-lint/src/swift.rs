//! Finds SwiftData `@Model` classes in Swift source by scanning it, not by compiling it. A model's
//! stored properties are the statements directly in its body; anything inside a nested block, like
//! a computed property, a function or an initializer, is skipped. A property is a relationship when
//! its type names another model found in the same scan.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use sync_bench_kit::Error;

use crate::find::{ModelFile, model_file, unreadable};
use crate::{Model, Property, PropertyKind, Source};

/// A model as written, before the other models are known.
struct ScannedModel {
    name: String,
    file: ModelFile,
    unique_constraint_line: Option<usize>,
    properties: Vec<ScannedProperty>,
}

struct ScannedProperty {
    name: String,
    line: usize,
    type_name: Option<String>,
    has_default: bool,
    attributes: String,
}

/// What `@Relationship(inverse: \Type.property)` names.
struct Inverse {
    model: String,
    property: String,
}

/// The app's Swift: its SwiftData models, and how it sets up sync for them and for Core Data.
pub(crate) struct Swift {
    pub(crate) models: Vec<Model>,
    /// False when every `ModelConfiguration` passes `cloudKitDatabase: .none`. A configuration
    /// that leaves it out gets `.automatic`, which syncs.
    pub(crate) syncs_swiftdata: bool,
    pub(crate) creates_cloudkit_container: bool,
}

pub(crate) fn read(root: &Path, files: &[PathBuf]) -> Result<Swift, Error> {
    let mut scanned = Vec::new();
    let mut turns_swiftdata_sync_off = false;
    let mut turns_swiftdata_sync_on = false;
    let mut creates_cloudkit_container = false;

    for file in files {
        let source =
            sync_bench_kit::files::read_text(file).map_err(|cause| unreadable(file, cause))?;
        let source = without_comments(&source);

        for (at, _) in source.match_indices("cloudKitDatabase:") {
            let value = source[at + "cloudKitDatabase:".len()..].trim_start();
            let is_none = find_word(value, ".none") == Some(0);

            turns_swiftdata_sync_off |= is_none;
            turns_swiftdata_sync_on |= !is_none;
        }

        creates_cloudkit_container |= contains_word(&source, "NSPersistentCloudKitContainer");
        scanned.extend(scan(&source, &model_file(root, file)));
    }

    Ok(Swift {
        models: resolve(&scanned),
        syncs_swiftdata: turns_swiftdata_sync_on || !turns_swiftdata_sync_off,
        creates_cloudkit_container,
    })
}

#[cfg(test)]
pub(crate) fn models_in(source: &str) -> Vec<Model> {
    let file = model_file(Path::new("."), Path::new("Models.swift"));

    resolve(&scan(&without_comments(source), &file))
}

fn resolve(scanned: &[ScannedModel]) -> Vec<Model> {
    let names: HashSet<&str> = scanned.iter().map(|model| model.name.as_str()).collect();
    let backs = Backs::of(scanned);

    scanned
        .iter()
        .map(|model| Model {
            name: model.name.clone(),
            source: Source::SwiftData,
            file: model.file.clone(),
            unique_constraint_line: model.unique_constraint_line,
            properties: model
                .properties
                .iter()
                .map(|property| Property {
                    name: property.name.clone(),
                    line: property.line,
                    kind: kind(model, property, &names, &backs),
                })
                .collect(),
        })
        .collect()
}

/// What each model's properties point back to, gathered once, so finding a relationship's inverse
/// doesn't read every property of its target again for each relationship.
#[derive(Default)]
struct Backs {
    /// A model, and a model one of its properties has as its type.
    points_to: HashSet<(String, String)>,
    /// A model, and the model and property one of its properties names with `inverse:`.
    names: HashSet<(String, String, String)>,
}

impl Backs {
    fn of(scanned: &[ScannedModel]) -> Self {
        let mut backs = Self::default();

        for model in scanned {
            for property in &model.properties {
                if let Some(type_name) = &property.type_name {
                    let element = DeclaredType::parse(type_name).element;
                    backs.points_to.insert((model.name.clone(), element));
                }

                if let Some(inverse) = inverse(&property.attributes) {
                    backs
                        .names
                        .insert((model.name.clone(), inverse.model, inverse.property));
                }
            }
        }

        backs
    }
}

fn kind(
    model: &ScannedModel,
    property: &ScannedProperty,
    names: &HashSet<&str>,
    backs: &Backs,
) -> PropertyKind {
    let declared = property
        .type_name
        .as_deref()
        .map(DeclaredType::parse)
        .unwrap_or_default();
    let is_relationship = names.contains(declared.element.as_str());

    if !is_relationship {
        return PropertyKind::Attribute {
            optional: declared.optional,
            has_default: property.has_default,
            unique: is_attribute_with(&property.attributes, "@Attribute", ".unique"),
        };
    }

    PropertyKind::Relationship {
        has_inverse: has_inverse(model, property, &declared.element, backs),
        target: declared.element,
        optional: declared.optional,
        deny_delete: is_attribute_with(&property.attributes, "@Relationship", ".deny"),
    }
}

/// Reported only when nothing could pair with it: neither side names the other with `inverse:`,
/// and the target has no relationship back at all.
fn has_inverse(
    model: &ScannedModel,
    property: &ScannedProperty,
    target: &str,
    backs: &Backs,
) -> bool {
    let named_back = (target.to_owned(), model.name.clone(), property.name.clone());
    let points_back = (target.to_owned(), model.name.clone());

    inverse(&property.attributes).is_some()
        || backs.names.contains(&named_back)
        || backs.points_to.contains(&points_back)
}

fn inverse(attributes: &str) -> Option<Inverse> {
    let (_, after) = attributes.split_once("inverse:")?;
    let (_, path) = after.split_once('\\')?;
    let path: String = path
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '.')
        .collect();
    let (model, property) = path.split_once('.')?;

    Some(Inverse {
        model: model.to_owned(),
        property: property.to_owned(),
    })
}

fn is_attribute_with(attributes: &str, attribute: &str, argument: &str) -> bool {
    attributes.split('@').any(|part| {
        let part = format!("@{part}");
        let is_that_attribute = part.starts_with(&format!("{attribute}("));

        is_that_attribute && contains_word(&part, argument)
    })
}

#[derive(Debug, Default, PartialEq, Eq)]
struct DeclaredType {
    /// The model or value type, with any optional or collection around it taken off.
    element: String,
    optional: bool,
}

impl DeclaredType {
    fn parse(type_name: &str) -> Self {
        let type_name = type_name.trim();
        let (inner, optional) = match type_name.strip_suffix(['?', '!']) {
            Some(inner) => (inner, true),
            None => match unwrap_generic(type_name, "Optional") {
                Some(inner) => (inner, true),
                None => (type_name, false),
            },
        };

        let element = inner
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
            .filter(|element| !element.contains(':'))
            .or_else(|| unwrap_generic(inner, "Array"))
            .or_else(|| unwrap_generic(inner, "Set"))
            .unwrap_or(inner);

        Self {
            element: element.trim().trim_end_matches(['?', '!']).to_owned(),
            optional,
        }
    }
}

fn unwrap_generic<'a>(type_name: &'a str, generic: &str) -> Option<&'a str> {
    type_name
        .strip_prefix(generic)?
        .strip_prefix('<')?
        .strip_suffix('>')
}

/// Scans source that `without_comments` has already blanked.
fn scan(source: &str, file: &ModelFile) -> Vec<ScannedModel> {
    let lines = LineIndex::new(source);
    let mut models = Vec::new();
    let mut from = 0;

    while let Some(found) = find_word(&source[from..], "@Model") {
        let at = from + found + "@Model".len();

        // Every later `@Model` would search a shorter stretch of the same text and find no class
        // either, and searching again from each one is quadratic in the source.
        let Some((name, body_start)) = class_after(source, at) else {
            break;
        };
        let body_end = matching_brace(source, body_start);

        models.push(model(source, &lines, file, name, body_start + 1, body_end));
        from = body_end;
    }

    models
}

/// The class name and the offset of the `{` opening its body.
fn class_after(source: &str, at: usize) -> Option<(String, usize)> {
    let rest = &source[at..];
    let class = find_word(rest, "class")?;
    let after_class = &rest[class + "class".len()..];
    let name: String = after_class
        .trim_start()
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    let brace = rest[class..].find('{')?;

    Some((name, at + class + brace))
}

fn model(
    source: &str,
    lines: &LineIndex,
    file: &ModelFile,
    name: String,
    start: usize,
    end: usize,
) -> ScannedModel {
    let mut unique_constraint_line = None;
    let mut properties = Vec::new();
    let mut attributes = String::new();

    for statement in statements(source, start, end) {
        let text = &source[statement.start..statement.end];

        if text.starts_with("#Unique") {
            unique_constraint_line = Some(lines.line(statement.start));
            continue;
        }

        let Some(keyword) = find_word(text, "var").or_else(|| find_word(text, "let")) else {
            let is_attribute_alone = text.starts_with('@');
            if is_attribute_alone {
                attributes.push_str(text);
            } else {
                attributes.clear();
            }

            continue;
        };

        attributes.push_str(&text[..keyword]);
        let declaration = &text[keyword + "var".len()..];
        let is_stored = !statement.has_block || declaration.contains('=');
        let is_static = contains_word(&attributes, "static") || contains_word(&attributes, "class");
        let is_transient = attributes.contains("@Transient");

        if is_stored && !is_static && !is_transient {
            properties.push(property(
                declaration,
                lines.line(statement.start + keyword),
                &attributes,
            ));
        }

        attributes.clear();
    }

    ScannedModel {
        name,
        file: file.clone(),
        unique_constraint_line,
        properties,
    }
}

fn property(declaration: &str, line: usize, attributes: &str) -> ScannedProperty {
    let (before_default, default) = match declaration.split_once('=') {
        Some((before, default)) => (before, Some(default)),
        None => (declaration, None),
    };
    let (name, type_name) = match before_default.split_once(':') {
        Some((name, type_name)) => (name, Some(type_name.trim().to_owned())),
        None => (before_default, None),
    };

    ScannedProperty {
        name: name.trim().to_owned(),
        line,
        type_name,
        has_default: default.is_some(),
        attributes: attributes.to_owned(),
    }
}

/// A statement directly in a body: its text runs from `start` to `end`, up to a nested block when
/// `has_block`.
struct Statement {
    start: usize,
    end: usize,
    has_block: bool,
}

/// Splits a body into statements at newlines and semicolons outside brackets, skipping nested
/// blocks and strings.
fn statements(source: &str, start: usize, end: usize) -> Vec<Statement> {
    let bytes = source.as_bytes();
    let mut statements = Vec::new();
    let mut statement_start: Option<usize> = None;
    let mut statement_end: Option<usize> = None;
    let mut has_block = false;
    let mut brackets = 0usize;
    let mut at = start;

    while at < end {
        let byte = bytes[at];
        let ends_statement = brackets == 0 && (byte == b'\n' || byte == b';');

        if ends_statement {
            if let Some(start) = statement_start.take() {
                let end = statement_end.take().unwrap_or(at);
                statements.push(Statement {
                    start,
                    end: start + source[start..end].trim_end().len(),
                    has_block,
                });
            }

            has_block = false;
            at += 1;
            continue;
        }

        let is_text = !byte.is_ascii_whitespace();
        if is_text && statement_start.is_none() {
            statement_start = Some(at);
        }

        match byte {
            b'"' => at = string_end(bytes, at) - 1,
            b'(' | b'[' => brackets += 1,
            b')' | b']' => brackets = brackets.saturating_sub(1),
            b'{' if brackets == 0 => {
                statement_end.get_or_insert(at);
                has_block = true;
                at = matching_brace(source, at);
            }
            _ => {}
        }

        at += 1;
    }

    statements
}

/// The offset of the `}` closing the `{` at `open`, or the end of the source if it never closes.
fn matching_brace(source: &str, open: usize) -> usize {
    let bytes = source.as_bytes();
    let mut depth = 0usize;
    let mut at = open;

    while at < bytes.len() {
        match bytes[at] {
            b'"' => {
                at = string_end(bytes, at);
                continue;
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return at;
                }
            }
            _ => {}
        }

        at += 1;
    }

    bytes.len()
}

/// The offset just past the string literal opening at `open`, multi-line ones included.
fn string_end(bytes: &[u8], open: usize) -> usize {
    let is_multiline = bytes.get(open..open + 3) == Some(b"\"\"\"");
    let delimiter: &[u8] = if is_multiline { b"\"\"\"" } else { b"\"" };
    let mut at = open + delimiter.len();

    while at < bytes.len() {
        if bytes[at] == b'\\' {
            at += 2;
            continue;
        }

        if bytes[at..].starts_with(delimiter) {
            return at + delimiter.len();
        }

        at += 1;
    }

    bytes.len()
}

/// The source with each comment blanked to spaces, keeping newlines so offsets and lines still
/// match the file.
fn without_comments(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut out = bytes.to_vec();
    let mut at = 0;

    while at < bytes.len() {
        if bytes[at] == b'"' {
            at = string_end(bytes, at);
            continue;
        }

        let comment_end = if bytes[at..].starts_with(b"//") {
            bytes[at..]
                .iter()
                .position(|byte| *byte == b'\n')
                .map_or(bytes.len(), |newline| at + newline)
        } else if bytes[at..].starts_with(b"/*") {
            bytes[at + 2..]
                .windows(2)
                .position(|pair| pair == b"*/")
                .map_or(bytes.len(), |close| at + 2 + close + 2)
        } else {
            at += 1;
            continue;
        };

        for byte in &mut out[at..comment_end] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }

        at = comment_end;
    }

    String::from_utf8_lossy(&out).into_owned()
}

fn find_word(text: &str, word: &str) -> Option<usize> {
    let is_identifier = |c: char| c.is_alphanumeric() || c == '_';

    text.match_indices(word).map(|(at, _)| at).find(|&at| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();

        !before.is_some_and(is_identifier) && !after.is_some_and(is_identifier)
    })
}

fn contains_word(text: &str, word: &str) -> bool {
    find_word(text, word).is_some()
}

struct LineIndex {
    starts: Vec<usize>,
}

impl LineIndex {
    fn new(source: &str) -> Self {
        let newlines = source.match_indices('\n').map(|(at, _)| at + 1);

        Self {
            starts: std::iter::once(0).chain(newlines).collect(),
        }
    }

    /// One-based, as editors count.
    fn line(&self, offset: usize) -> usize {
        self.starts.partition_point(|&start| start <= offset)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{DeclaredType, model_file, scan, without_comments};

    fn declared(type_name: &str) -> (String, bool) {
        let declared = DeclaredType::parse(type_name);

        (declared.element, declared.optional)
    }

    #[test]
    fn optionals_and_collections_come_off_the_type() {
        assert_eq!(declared("Note"), ("Note".into(), false));
        assert_eq!(declared("Note?"), ("Note".into(), true));
        assert_eq!(declared("[Note]"), ("Note".into(), false));
        assert_eq!(declared("[Note]?"), ("Note".into(), true));
        assert_eq!(declared("Optional<Note>"), ("Note".into(), true));
        assert_eq!(declared("Set<Note>"), ("Note".into(), false));
        assert_eq!(declared("[String: Int]"), ("[String: Int]".into(), false));
    }

    #[test]
    fn computed_properties_functions_and_comments_are_not_stored_properties() {
        let source = r#"
            @Model
            final class Note {
                // var commented: String
                var title: String = "a // not a comment"
                var body: String?
                var summary: String { title }
                static var sample: String = ""
                @Transient var cached: String
                init(title: String) {
                    let local: String
                    self.title = title
                }
                func rename() { }
            }
        "#;

        let file = model_file(Path::new("."), Path::new("Note.swift"));
        let models = scan(&without_comments(source), &file);
        let names: Vec<&str> = models[0]
            .properties
            .iter()
            .map(|property| property.name.as_str())
            .collect();

        assert_eq!(models[0].name, "Note");
        assert_eq!(names, ["title", "body"]);
        assert_eq!(models[0].properties[1].line, 6);
    }

    #[test]
    fn attributes_on_their_own_lines_belong_to_the_next_property() {
        let source = "@Model class Folder {\n    @Relationship(deleteRule: .deny,\n        inverse: \\Note.folder)\n    var notes: [Note]?\n    var name: String?\n}\n";

        let file = model_file(Path::new("."), Path::new("Folder.swift"));
        let models = scan(source, &file);
        let properties = &models[0].properties;

        assert!(properties[0].attributes.contains(".deny"));
        assert_eq!(properties[0].line, 4);
        assert_eq!(properties[1].attributes, "");
    }
}
