use std::ops::Range;
use std::sync::LazyLock;

use miette::NamedSource;
use regex::Regex;
use serde_json::Value;
use toml_edit::{Document, Item, TableLike};

use crate::diagnostic::{ConfigError, Issue, KeyPath, Segment, closest};
use crate::{MobileConfig, validate};

impl MobileConfig {
    /// Parses and validates `mobile.toml`. `name` labels the file in error output.
    ///
    /// The error lists every problem it finds, not only the first: every unknown key, or else
    /// the first type error, or else every rule the values break.
    pub fn parse(source: &str, name: &str) -> Result<Self, ConfigError> {
        let named = NamedSource::new(name, source.to_owned()).with_language("toml");
        let fail = |issues: Vec<Issue>, document: Option<&Document<String>>| {
            let issues = issues
                .into_iter()
                .map(|mut issue| {
                    let span = issue.span.clone().or_else(|| document.and_then(|doc| locate(doc, &issue.path)));
                    issue.locate(span, &named);
                    issue
                })
                .collect();
            ConfigError::new(name, issues)
        };

        let document = match Document::parse(source.to_owned()) {
            Ok(document) => document,
            Err(error) => {
                let mut issue = Issue::new("mobile_toml::syntax", KeyPath::default(), "invalid TOML syntax")
                    .label(error.message().trim().to_owned());
                issue.span = error.span();
                return Err(fail(vec![issue], None));
            }
        };

        let schema = crate::json_schema();
        let mut issues = Vec::new();
        check_keys(document.as_table(), &schema, &schema, &mut KeyPath::default(), &mut issues);
        if !issues.is_empty() {
            return Err(fail(issues, Some(&document)));
        }

        let config: MobileConfig = match toml::from_str(source) {
            Ok(config) => config,
            Err(error) => {
                let mut issue = type_issue(error.message());
                issue.span = error.span();
                return Err(fail(vec![issue], Some(&document)));
            }
        };

        let issues = validate::validate(&config);
        if issues.is_empty() { Ok(config) } else { Err(fail(issues, Some(&document))) }
    }
}

/// Reports keys the schema does not define, with the closest valid key as a suggestion.
fn check_keys(table: &dyn TableLike, node: &Value, root: &Value, path: &mut KeyPath, issues: &mut Vec<Issue>) {
    let node = resolve(node, root);
    let Some(properties) = node.get("properties").and_then(Value::as_object) else {
        return;
    };

    for (key, item) in table.iter() {
        let Some(child) = properties.get(key) else {
            let known: Vec<&str> = properties.keys().map(String::as_str).collect();
            let full = path.clone().key(key);
            let mut issue = Issue::new("mobile_toml::unknown_key", full.clone(), format!("unknown key `{full}`"))
                .label("not a mobile.toml key");
            issue = match closest(key, known.iter().copied()) {
                Some(suggestion) => issue.help(format!("did you mean `{suggestion}`?")),
                None => issue.help(format!("valid keys here: {}", known.join(", "))),
            };
            issue.span = table.get_key_value(key).and_then(|(key, _)| key.span());
            issues.push(issue);
            continue;
        };

        path.0.push(Segment::Key(key.to_owned()));
        check_item(item, child, root, path, issues);
        path.0.pop();
    }
}

fn check_item(item: &Item, node: &Value, root: &Value, path: &mut KeyPath, issues: &mut Vec<Issue>) {
    let node = resolve(node, root);
    if let Some(table) = item.as_table_like() {
        check_keys(table, node, root, path, issues);
        return;
    }
    let Some(items) = node.get("items") else { return };
    let tables: Vec<&dyn TableLike> = match item {
        Item::ArrayOfTables(array) => array.iter().map(|table| table as &dyn TableLike).collect(),
        Item::Value(value) => value
            .as_array()
            .map(|array| {
                array.iter().filter_map(|value| value.as_inline_table()).map(|t| t as &dyn TableLike).collect()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    for (index, table) in tables.into_iter().enumerate() {
        path.0.push(Segment::Index(index));
        check_keys(table, items, root, path, issues);
        path.0.pop();
    }
}

/// Follows a `$ref` to the schema it names.
fn resolve<'a>(node: &'a Value, root: &'a Value) -> &'a Value {
    match node.get("$ref").and_then(Value::as_str).and_then(|r| r.strip_prefix("#/$defs/")) {
        Some(name) => &root["$defs"][name],
        None => node,
    }
}

/// The span of the value at `path`, or of its nearest ancestor that exists in the file.
pub(crate) fn locate(document: &Document<String>, path: &KeyPath) -> Option<Range<usize>> {
    // Array-of-tables entries are `Table`s rather than `Item`s, so walk table-likes and items.
    #[derive(Clone, Copy)]
    enum Node<'a> {
        Item(&'a Item),
        Table(&'a toml_edit::Table),
        Value(&'a toml_edit::Value),
    }

    let mut node = Node::Item(document.as_item());
    let mut found = None;
    for segment in &path.0 {
        let next = match (segment, node) {
            (Segment::Key(key), Node::Item(item)) => {
                item.as_table_like().and_then(|table| table.get(key)).map(Node::Item)
            }
            (Segment::Key(key), Node::Table(table)) => table.get(key).map(Node::Item),
            (Segment::Key(key), Node::Value(value)) => {
                value.as_inline_table().and_then(|table| table.get(key)).map(Node::Value)
            }
            (Segment::Index(index), Node::Item(Item::ArrayOfTables(array))) => array.get(*index).map(Node::Table),
            (Segment::Index(index), Node::Item(Item::Value(value)) | Node::Value(value)) => {
                value.as_array().and_then(|array| array.get(*index)).map(Node::Value)
            }
            _ => None,
        };
        let Some(next) = next else { break };
        let span = match &next {
            Node::Item(item) => item.span(),
            Node::Table(table) => table.span(),
            Node::Value(value) => value.span(),
        };
        found = span.or(found);
        node = next;
    }
    found
}

static UNKNOWN_VARIANT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"unknown variant `([^`]*)`, expected (?:one of )?(.*)").unwrap());

fn type_issue(message: &str) -> Issue {
    let message = message.trim();
    let mut issue = Issue::new("mobile_toml::invalid_type", KeyPath::default(), message).label(message);
    if let Some(captures) = UNKNOWN_VARIANT.captures(message) {
        let expected: Vec<&str> = captures[2].split(", ").map(|v| v.trim_matches(|c| c == '`' || c == ' ')).collect();
        issue = issue.label(format!("`{}` is not a valid value", &captures[1]));
        issue = match closest(&captures[1], expected.iter().copied()) {
            Some(suggestion) => issue.help(format!("did you mean `{suggestion}`?")),
            None => issue.help(format!("use one of: {}", expected.join(", "))),
        };
    }
    issue
}
