use std::{borrow::Cow, collections::HashSet, ops::Range, str::FromStr};

use chrono::DateTime;
use ficus::event_log::{
    core::event::lifecycle::{
        braf_lifecycle::XesBrafLifecycle, standard_lifecycle::XesStandardLifecycle,
    },
    xes::{reader::file_xes_log_reader::read_event_log_from_bytes, xes_event_log::XesEventLogImpl},
};
use roxmltree::{Document, Node};

use super::{Error, error::upstream};

const NAME: &str = "concept:name";
const TIME: &str = "time:timestamp";

/// Ficus can silently skip malformed or unsupported elements. Check the
/// supported XES structure before passing it to the upstream parser.
pub(super) fn read(bytes: &[u8]) -> Result<XesEventLogImpl, Error> {
    let source = std::str::from_utf8(bytes).map_err(|error| Error::Xes(error.to_string()))?;
    let document = Document::parse(source).map_err(|error| Error::Xes(error.to_string()))?;
    let root = document.root_element();
    if root.tag_name().name() != "log" {
        return Err(invalid(root, "expected a <log> root"));
    }

    for node in root.descendants().filter(Node::is_element) {
        let raw = &source[node.range().start + 1..];
        if !raw
            .strip_prefix(node.tag_name().name())
            .is_some_and(|rest| rest.starts_with([' ', '\t', '\r', '\n', '>', '/']))
        {
            return Err(invalid(node, "prefixed XES element names are unsupported"));
        }
    }

    let mut replacements = Vec::new();
    let mut scopes = HashSet::new();
    let mut properties = HashSet::new();
    let mut event_defaults = HashSet::new();
    let mut saw_trace = false;
    for node in children(root)? {
        match node.tag_name().name() {
            "trace" => {
                saw_trace = true;
                expand_empty(node, source, &mut replacements);
                for event in children(node)? {
                    if event.tag_name().name() != "event" {
                        return Err(invalid(
                            event,
                            "only events are supported inside traces; trace attributes cannot be converted",
                        ));
                    }
                    expand_empty(event, source, &mut replacements);
                    let keys = validate_payload(event, source, &mut replacements, true)?;
                    for key in [NAME, TIME] {
                        if !keys.contains(key) && !event_defaults.contains(key) {
                            return Err(invalid(
                                event,
                                format!("event requires {key} or an event global default"),
                            ));
                        }
                    }
                }
            }
            "global" => {
                let scope = required(node, "scope")?;
                if !matches!(scope, "event" | "trace" | "log") || !scopes.insert(scope) || saw_trace
                {
                    return Err(invalid(
                        node,
                        "global scopes must be unique, valid and precede the traces",
                    ));
                }
                expand_empty(node, source, &mut replacements);
                let keys = validate_payload(node, source, &mut replacements, scope == "event")?;
                if scope == "event" {
                    event_defaults = keys;
                }
            }
            "extension" | "classifier" => {
                for key in if node.tag_name().name() == "extension" {
                    &["name", "prefix", "uri"][..]
                } else {
                    &["name", "keys"][..]
                } {
                    required(node, key)?;
                }
                if node.tag_name().name() == "classifier" && required(node, "keys")?.contains('\'')
                {
                    return Err(invalid(node, "quoted classifier keys are unsupported"));
                }
                make_empty(node, source, &mut replacements)?;
            }
            _ => {
                let key = validate_attribute(node, source, &mut replacements, false)?;
                if !properties.insert(key) {
                    return Err(invalid(node, format!("duplicate log attribute {key}")));
                }
            }
        }
    }

    let normalized = apply_replacements(source, replacements);
    let mut log = upstream("parse XES with Ficus", || {
        read_event_log_from_bytes(normalized.as_bytes()).ok_or("could not parse log")
    })?;

    // Ficus unescapes payloads but leaves extension and classifier attributes
    // escaped. Use the already validated XML values for those fields.
    let extensions = root
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "extension");
    for (extension, node) in log.extensions_mut().iter_mut().zip(extensions) {
        extension.name = required(node, "name")?.into();
        extension.prefix = required(node, "prefix")?.into();
        extension.uri = required(node, "uri")?.into();
    }
    let classifiers = root
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "classifier");
    for (classifier, node) in log.classifiers_mut().iter_mut().zip(classifiers) {
        classifier.name = required(node, "name")?.into();
        classifier.keys = required(node, "keys")?
            .split_whitespace()
            .map(Into::into)
            .collect();
    }
    Ok(log)
}

fn children<'a, 'input>(
    node: Node<'a, 'input>,
) -> Result<impl Iterator<Item = Node<'a, 'input>>, Error> {
    if node
        .children()
        .any(|child| child.is_text() && child.text().is_some_and(|text| !text.trim().is_empty()))
    {
        return Err(invalid(node, "unexpected text content"));
    }
    for child in node.children().filter(Node::is_element) {
        if child.tag_name().namespace() != node.tag_name().namespace() {
            return Err(invalid(child, "mixed element namespaces are unsupported"));
        }
    }
    Ok(node.children().filter(Node::is_element))
}

fn required<'a>(node: Node<'a, '_>, field: &str) -> Result<&'a str, Error> {
    node.attribute(field)
        .ok_or_else(|| invalid(node, format!("missing {field} attribute")))
}

fn validate_payload<'a>(
    node: Node<'a, '_>,
    source: &str,
    replacements: &mut Vec<(Range<usize>, String)>,
    event_fields: bool,
) -> Result<HashSet<&'a str>, Error> {
    let mut keys = HashSet::new();
    for attribute in children(node)? {
        let key = validate_attribute(attribute, source, replacements, event_fields)?;
        if !keys.insert(key) {
            return Err(invalid(attribute, format!("duplicate attribute {key}")));
        }
    }
    Ok(keys)
}

fn validate_attribute<'a>(
    node: Node<'a, '_>,
    source: &str,
    replacements: &mut Vec<(Range<usize>, String)>,
    event_fields: bool,
) -> Result<&'a str, Error> {
    let key = required(node, "key")?;
    let value = required(node, "value")?;
    let kind = node.tag_name().name();
    if event_fields && ((key == NAME && kind != "string") || (key == TIME && kind != "date")) {
        return Err(invalid(node, format!("wrong attribute type for {key}")));
    }
    let valid = match kind {
        "string" if key == "lifecycle:transition" => is_lifecycle(value),
        "string" => true,
        "date" => DateTime::parse_from_rfc3339(value).is_ok_and(|date| {
            date.timestamp_subsec_nanos() < 1_000_000_000 && date.timestamp_nanos_opt().is_some()
        }),
        "int" => value.parse::<i64>().is_ok(),
        "float" => value.parse::<f64>().is_ok_and(f64::is_finite),
        "boolean" => value.parse::<bool>().is_ok(),
        "id" => uuid::Uuid::parse_str(value).is_ok(),
        _ => {
            return Err(invalid(
                node,
                format!("unsupported XES attribute type {kind}"),
            ));
        }
    };
    if !valid {
        return Err(invalid(node, format!("invalid {kind} value for {key}")));
    }
    make_empty(node, source, replacements)?;
    Ok(key)
}

fn make_empty(
    node: Node<'_, '_>,
    source: &str,
    replacements: &mut Vec<(Range<usize>, String)>,
) -> Result<(), Error> {
    if node
        .children()
        .any(|child| !child.is_text() || child.text().is_some_and(|text| !text.trim().is_empty()))
    {
        return Err(invalid(
            node,
            "nested attributes and element content are unsupported",
        ));
    }
    let range = node.range();
    let raw = &source[range.clone()];
    if !raw.ends_with("/>") {
        let (open, _) = raw
            .rsplit_once("</")
            .ok_or_else(|| invalid(node, "missing closing tag"))?;
        let open = open
            .trim_end()
            .strip_suffix('>')
            .ok_or_else(|| invalid(node, "invalid opening tag"))?;
        replacements.push((range, format!("{open}/>")));
    }
    Ok(())
}

fn expand_empty(node: Node<'_, '_>, source: &str, replacements: &mut Vec<(Range<usize>, String)>) {
    let range = node.range();
    if let Some(open) = source[range.clone()].strip_suffix("/>") {
        replacements.push((range, format!("{open}></{}>", node.tag_name().name())));
    }
}

fn apply_replacements(source: &str, replacements: Vec<(Range<usize>, String)>) -> Cow<'_, str> {
    if replacements.is_empty() {
        return Cow::Borrowed(source);
    }
    let mut normalized = String::with_capacity(source.len());
    let mut offset = 0;
    for (range, value) in replacements {
        normalized.push_str(&source[offset..range.start]);
        normalized.push_str(&value);
        offset = range.end;
    }
    normalized.push_str(&source[offset..]);
    Cow::Owned(normalized)
}

pub(super) fn is_lifecycle(value: &str) -> bool {
    XesStandardLifecycle::from_str(value).is_ok() || XesBrafLifecycle::from_str(value).is_ok()
}

fn invalid(node: Node<'_, '_>, message: impl std::fmt::Display) -> Error {
    let position = node.document().text_pos_at(node.range().start);
    Error::Xes(format!(
        "line {}, column {}: {message}",
        position.row, position.col
    ))
}
