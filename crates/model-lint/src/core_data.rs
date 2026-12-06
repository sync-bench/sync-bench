use std::collections::HashSet;
use std::path::Path;

use roxmltree::{Document, Node};
use sync_bench_kit::{Error, ErrorCode};

use crate::find::{ModelFile, model_file, unreadable};
use crate::{Model, Property, PropertyKind, Source};

/// Reads one model version's `contents` file. When a configuration is marked for CloudKit, only
/// its entities sync, so only they are returned.
pub(crate) fn read(root: &Path, contents: &Path) -> Result<Vec<Model>, Error> {
    let xml = std::fs::read_to_string(contents).map_err(|cause| unreadable(contents, cause))?;
    let document = Document::parse(&xml).map_err(|cause| {
        Error::new(ErrorCode::LintModelInvalid, contents.display().to_string()).with_cause(cause)
    })?;
    let file = model_file(root, contents);

    let synced = synced_entities(&document);
    let models = elements(document.root_element(), "entity")
        .filter(|entity| {
            synced
                .as_ref()
                .is_none_or(|synced| synced.contains(entity.attribute("name").unwrap_or_default()))
        })
        .map(|entity| model(&document, entity, &file))
        .collect();

    Ok(models)
}

fn synced_entities<'a>(document: &'a Document) -> Option<HashSet<&'a str>> {
    let cloudkit_configurations: Vec<Node> = elements(document.root_element(), "configuration")
        .filter(|configuration| configuration.attribute("usedWithCloudKit") == Some("YES"))
        .collect();

    if cloudkit_configurations.is_empty() {
        return None;
    }

    let entities = cloudkit_configurations
        .iter()
        .flat_map(|configuration| elements(*configuration, "memberEntity"))
        .filter_map(|member| member.attribute("name"))
        .collect();

    Some(entities)
}

fn model(document: &Document, entity: Node, file: &ModelFile) -> Model {
    let unique_constraint_line = elements(entity, "uniquenessConstraints")
        .next()
        .map(|constraints| line(document, constraints));

    let attributes = elements(entity, "attribute")
        .filter(|attribute| !is_yes(*attribute, "transient"))
        .map(|attribute| Property {
            name: name(attribute),
            line: line(document, attribute),
            kind: PropertyKind::Attribute {
                optional: is_yes(attribute, "optional"),
                has_default: attribute.has_attribute("defaultValueString"),
                unique: false,
            },
        });

    let relationships = elements(entity, "relationship").map(|relationship| Property {
        name: name(relationship),
        line: line(document, relationship),
        kind: PropertyKind::Relationship {
            target: relationship
                .attribute("destinationEntity")
                .unwrap_or_default()
                .to_owned(),
            optional: is_yes(relationship, "optional"),
            has_inverse: relationship.has_attribute("inverseName"),
            deny_delete: relationship.attribute("deletionRule") == Some("Deny"),
        },
    });

    Model {
        name: name(entity),
        source: Source::CoreData,
        file: file.clone(),
        unique_constraint_line,
        properties: attributes.chain(relationships).collect(),
    }
}

fn elements<'a, 'input>(
    parent: Node<'a, 'input>,
    tag: &'static str,
) -> impl Iterator<Item = Node<'a, 'input>> {
    parent
        .children()
        .filter(move |child| child.has_tag_name(tag))
}

fn name(node: Node) -> String {
    node.attribute("name").unwrap_or_default().to_owned()
}

/// Xcode writes `optional="YES"` and leaves the attribute out for NO.
fn is_yes(node: Node, attribute: &str) -> bool {
    node.attribute(attribute) == Some("YES")
}

fn line(document: &Document, node: Node) -> usize {
    document.text_pos_at(node.range().start).row as usize
}
