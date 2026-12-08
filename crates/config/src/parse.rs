use std::ops::Range;
use std::sync::LazyLock;

use miette::NamedSource;
use regex::Regex;
use serde_json::Value;
use toml_edit::{Document, Item, TableLike};

use crate::diagnostic::{ConfigError, Issue, KeyPath, Segment, closest};
use crate::{Config, validate};

impl Config {
    /// Parses and validates `lairport.toml`. `name` labels the file in error output.
    ///
    /// The error lists every problem it finds, not only the first: every unknown key, or else
    /// the first type error, or else every rule the values break.
    pub fn parse(source: &str, name: &str) -> Result<Self, ConfigError> {
        Self::parse_profile(source, name, None)
    }

    /// Parses and validates `lairport.toml` with the keys of `[profiles.<profile>]` laid over it.
    /// Every profile is checked for unknown keys, whichever one is used. The result has no
    /// profiles left.
    pub fn parse_profile(source: &str, name: &str, profile: Option<&str>) -> Result<Self, ConfigError> {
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
                let mut issue = Issue::new("lairport_toml::syntax", KeyPath::default(), "invalid TOML syntax")
                    .label(error.message().trim().to_owned());
                issue.span = error.span();
                return Err(fail(vec![issue], None));
            }
        };

        let schema = crate::json_schema();
        let mut issues = Vec::new();
        check_keys(document.as_table(), &schema, &schema, &mut KeyPath::default(), &mut issues);
        check_profiles(&document, &schema, &mut issues);
        if !issues.is_empty() {
            return Err(fail(issues, Some(&document)));
        }

        let config: Config = match toml::from_str(source) {
            Ok(config) => config,
            Err(error) => {
                let mut issue = type_issue(error.message());
                issue.span = error.span();
                return Err(fail(vec![issue], Some(&document)));
            }
        };

        let issues = validate::validate(&config);
        if !issues.is_empty() {
            return Err(fail(issues, Some(&document)));
        }
        let Some(profile) = profile else { return Ok(config) };
        let Some(overrides) = config.profiles.get(profile) else {
            let known: Vec<&str> = config.profiles.keys().map(String::as_str).collect();
            let mut issue = Issue::new(
                "lairport_toml::unknown_profile",
                KeyPath::default().key("profiles"),
                format!("there is no profile named `{profile}`"),
            )
            .label("profiles are defined here");
            issue = match (closest(profile, known.iter().copied()), known.is_empty()) {
                (Some(suggestion), _) => issue.help(format!("did you mean `{suggestion}`?")),
                (None, true) => issue.help(format!("add `[profiles.{profile}]` with the keys it changes")),
                (None, false) => issue.help(format!("this file defines {}", known.join(", "))),
            };
            return Err(fail(vec![issue], Some(&document)));
        };

        // The profile's keys over the file's own, then the same checks as the file.
        let at = KeyPath::default().key("profiles").key(profile);
        let mut merged: toml::Table = toml::from_str(source).expect("parsed above");
        merged.remove("profiles");
        overlay(&mut merged, overrides);
        let config: Config = match merged.try_into() {
            Ok(config) => config,
            Err(error) => {
                let message = format!("profile `{profile}`: {}", error.message().trim());
                let issue = Issue::new("lairport_toml::invalid_type", at, message.clone()).label(message);
                return Err(fail(vec![issue], Some(&document)));
            }
        };
        let issues: Vec<Issue> = validate::validate(&config)
            .into_iter()
            .map(|mut issue| {
                // Point at the profile's line when the profile set the value.
                if sets(overrides, &issue.path) {
                    issue.path = KeyPath(at.0.iter().chain(&issue.path.0).cloned().collect());
                    issue.message = format!("profile `{profile}`: {}", issue.message);
                }
                issue
            })
            .collect();
        if issues.is_empty() { Ok(config) } else { Err(fail(issues, Some(&document))) }
    }
}

/// Checks each profile's name, and its keys against the file's own keys.
fn check_profiles(document: &Document<String>, schema: &Value, issues: &mut Vec<Issue>) {
    let Some(profiles) = document.get("profiles").and_then(Item::as_table_like) else { return };
    let mut keys = schema.clone();
    // A profile changes how the app builds, not where Lairport Cloud builds it from.
    for key in ["profiles", "cloud"] {
        keys["properties"].as_object_mut().expect("the schema has properties").remove(key);
    }
    for (name, item) in profiles.iter() {
        let mut path = KeyPath::default().key("profiles").key(name);
        if !PROFILE_NAME.is_match(name) {
            let mut issue = Issue::new(
                "lairport_toml::invalid_value",
                path.clone(),
                format!("`{name}` is not a valid profile name"),
            )
            .label("invalid profile name")
            .help("use lowercase letters, digits, and dashes, such as `staging`");
            issue.span = profiles.get_key_value(name).and_then(|(key, _)| key.span());
            issues.push(issue);
        }
        if let Some(table) = item.as_table_like() {
            check_keys(table, &keys, schema, &mut path, issues);
        }
    }
}

static PROFILE_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new("^[a-z0-9][a-z0-9-]{0,39}$").unwrap());

/// Lays `overrides` over `table`: tables merge key by key, and anything else replaces.
fn overlay(table: &mut toml::Table, overrides: &toml::Table) {
    for (key, value) in overrides {
        match (table.get_mut(key), value) {
            (Some(toml::Value::Table(inner)), toml::Value::Table(more)) => overlay(inner, more),
            _ => {
                table.insert(key.clone(), value.clone());
            }
        }
    }
}

/// Whether `overrides` sets the value at `path`, or a table or array that holds it.
fn sets(overrides: &toml::Table, path: &KeyPath) -> bool {
    let mut table = overrides;
    for segment in &path.0 {
        let Segment::Key(key) = segment else { return true };
        match table.get(key) {
            Some(toml::Value::Table(inner)) => table = inner,
            Some(_) => return true,
            None => return false,
        }
    }
    true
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
            let mut issue = Issue::new("lairport_toml::unknown_key", full.clone(), format!("unknown key `{full}`"))
                .label("not a lairport.toml key");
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
    let mut issue = Issue::new("lairport_toml::invalid_type", KeyPath::default(), message).label(message);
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
