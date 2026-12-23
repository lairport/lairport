use std::collections::BTreeSet;
use std::ops::Range;

use miette::NamedSource;
use regex::Regex;
use serde_json::Value;
use toml_edit::{Document, Item, TableLike};

use crate::diagnostic::{ConfigError, Issue, KeyPath, Segment, closest, path};
use crate::json_schema::resolve;
use crate::validate::PROFILE_NAME;
use crate::{Config, validate};

impl Config {
    /// Parses and validates `lairport.toml`. `name` labels the file in error output.
    ///
    /// The error lists every problem it finds, not only the first: unknown and missing keys, values
    /// of the wrong type, and every rule the other values break.
    pub fn parse(source: &str, name: &str) -> Result<Self, ConfigError> {
        Self::parse_profile(source, name, None)
    }

    /// Parses and validates `lairport.toml` with the keys of `[profiles.<profile>]` laid over it.
    /// Every profile's keys and types are checked, whichever one is used. The result has no
    /// profiles left.
    pub fn parse_profile(source: &str, name: &str, profile: Option<&str>) -> Result<Self, ConfigError> {
        let file = File::read(source, name)?;
        let schema = crate::json_schema();
        let (mut check, readable) = file.check(&schema, false);
        if !check.issues.is_empty() {
            if readable {
                let table = without(file.table(), &check.dropped);
                check.issues.extend(
                    merge(&table, None).map(|config| validate::validate(&config, &check.dropped)).unwrap_or_default(),
                );
            }
            return Err(file.error(check.issues));
        }

        let config: Config = match toml::from_str(source) {
            Ok(config) => config,
            Err(error) => {
                let message = error.message().trim();
                let mut issue = Issue::new("lairport_toml::invalid_type", KeyPath::default(), message).label(message);
                issue.span = error.span();
                return Err(file.error(vec![issue]));
            }
        };

        let issues = validate::validate(&config, &[]);
        if !issues.is_empty() {
            return Err(file.error(issues));
        }
        let Some(profile) = profile else { return Ok(config) };
        let table = file.table();
        if !config.profiles.contains_key(profile) {
            return Err(file.error(vec![unknown_profile(&table, profile)]));
        }

        // The profile's keys over the file's own, then the same checks as the file.
        let mut config =
            merge(&table, Some(profile)).map_err(|error| file.error(vec![unreadable(&error, Some(profile))]))?;
        let issues = validate::validate(&config, &[]);
        if !issues.is_empty() {
            return Err(file.error(issues.into_iter().map(|issue| in_profile(issue, &table, profile)).collect()));
        }
        config.profiles.clear();
        Ok(config)
    }

    /// Parses and validates `lairport.toml`, and then the app that each of its profiles makes.
    ///
    /// The error lists the problems of every profile. When the file itself has a problem, the values
    /// of the profiles wait until it is fixed.
    pub fn parse_all(source: &str, name: &str) -> Result<Self, ConfigError> {
        let parsed = Self::parse(source, name);
        let mut issues = parsed.as_ref().err().map(|error| error.issues().to_vec()).unwrap_or_default();
        if issues.iter().any(|issue| !issue.path.starts_with(&path("profiles"))) {
            return parsed;
        }

        let file = File::read(source, name)?;
        let schema = crate::json_schema();
        let (check, _) = file.check(&schema, false);
        let table = without(file.table(), check.dropped.iter().chain(check.unknown_keys()));
        for profile in table.get("profiles").and_then(toml::Value::as_table).into_iter().flat_map(toml::Table::keys) {
            let at = path("profiles").key(profile);
            // As the profile's app has them, and as the file does, because `[cloud]` names profiles.
            let in_app = check.dropped.iter().filter_map(|key| key.strip_prefix(&at));
            let dropped: Vec<KeyPath> = in_app.chain(check.dropped.iter().cloned()).collect();
            match merge(&table, Some(profile)) {
                Ok(config) => issues.extend(
                    validate::validate(&config, &dropped).into_iter().map(|issue| in_profile(issue, &table, profile)),
                ),
                Err(error) => issues.push(unreadable(&error, Some(profile))),
            }
        }
        if issues.is_empty() { parsed } else { Err(file.error(issues)) }
    }

    /// Parses `lairport.toml` for the server, which reads a file that a newer CLI may have written.
    /// Returns the config and the problems it stepped over.
    ///
    /// It leaves out each key it doesn't know or can't use, and the whole table or list entry, such
    /// as `[[tabs]]`, when that needs the key. Invalid TOML still fails, and so does a problem in
    /// a part the server answers with: `[app]`, `[server]`, `[deep_links]`, `[[rules]]`, and
    /// `ios.team_id`. A problem in a profile that isn't used never fails.
    pub fn parse_lenient(source: &str, name: &str, profile: Option<&str>) -> Result<(Self, Vec<Issue>), ConfigError> {
        let file = File::read(source, name)?;
        let schema = crate::json_schema();
        let (check, readable) = file.check(&schema, true);
        let mut table = file.table();
        if !readable || check.dropped.iter().any(|key| server_needs(key, profile) && get(&table, key).is_some()) {
            // The strict error lists every problem.
            return Self::parse(source, name).map(|config| (config, Vec::new()));
        }
        // Paths as the file has them: `table` has fewer list entries as they are left out.
        let mut dropped: BTreeSet<KeyPath> = check.dropped.iter().chain(check.unknown_keys()).cloned().collect();
        table = without(table, &dropped);
        let mut stepped_over = check.issues;
        if let Some(profile) = profile
            && get(&table, &path("profiles").key(profile)).is_none()
        {
            stepped_over.push(unknown_profile(&table, profile));
            return Err(file.error(stepped_over));
        }

        // The file first, as in `parse_profile`, and then the profile over it.
        for profile in [None, profile] {
            let in_file = |issue: Issue, table: &toml::Table, dropped: &BTreeSet<KeyPath>| {
                let mut issue = match profile {
                    Some(profile) => in_profile(issue, table, profile),
                    None => issue,
                };
                issue.path = before_dropping(&issue.path, dropped);
                issue
            };
            loop {
                let config = match merge(&table, profile) {
                    Ok(config) => config,
                    Err(error) => {
                        // Only a table that the profile adds can still miss a key it needs.
                        let (gaps, left_out) =
                            profile.map(|profile| incomplete(&table, profile, &schema)).unwrap_or_default();
                        let smaller = without(table.clone(), &left_out);
                        let steps_over = !left_out.is_empty()
                            && !left_out.iter().any(|key| server_needs(key, profile))
                            && merge(&smaller, profile).is_ok();
                        if gaps.is_empty() {
                            stepped_over.push(unreadable(&error, profile));
                        }
                        for (mut gap, in_profile) in gaps {
                            let at = [&gap.path, &in_profile].map(|key| before_dropping(key, &dropped));
                            // A key that was left out has its own issue.
                            if !dropped.iter().any(|key| at.iter().any(|at| at.starts_with(key))) {
                                [_, gap.path] = at;
                                stepped_over.push(gap);
                            }
                        }
                        if !steps_over {
                            return Err(file.error(stepped_over));
                        }
                        let left_out: Vec<_> = left_out.iter().map(|key| before_dropping(key, &dropped)).collect();
                        dropped.extend(left_out);
                        table = smaller;
                        continue;
                    }
                };
                let issues = validate::validate(&config, &[]);
                // One at a time, because leaving out a key can solve or cause another problem.
                let Some(issue) = issues.first() else { break };
                let smaller = match issues.iter().any(|issue| server_needs(&issue.path, None)) {
                    true => None,
                    false => leave_out(&table, &issue.path, profile),
                };
                let Some((smaller, key)) = smaller else {
                    stepped_over.extend(issues.into_iter().map(|issue| in_file(issue, &table, &dropped)));
                    return Err(file.error(stepped_over));
                };
                stepped_over.push(in_file(issue.clone(), &table, &dropped));
                dropped.insert(before_dropping(&key, &dropped));
                table = smaller;
            }
        }

        let mut config = merge(&table, profile).map_err(|error| file.error(vec![unreadable(&error, profile)]))?;
        if profile.is_some() {
            config.profiles.clear();
        }
        Ok((config, file.locate(stepped_over)))
    }
}

/// `lairport.toml` as it is written, to point each problem at its line.
struct File {
    name: String,
    source: NamedSource<String>,
    document: Document<String>,
}

impl File {
    fn read(source: &str, name: &str) -> Result<Self, ConfigError> {
        let named = NamedSource::new(name, source.to_owned()).with_language("toml");
        match Document::parse(source.to_owned()) {
            Ok(document) => Ok(Self { name: name.to_owned(), source: named, document }),
            Err(error) => {
                let mut issue = Issue::new("lairport_toml::syntax", KeyPath::default(), "invalid TOML syntax")
                    .label(error.message().trim().to_owned());
                issue.locate(error.span(), &named);
                Err(ConfigError::new(name, vec![issue]))
            }
        }
    }

    /// Checks the file's keys and types, and whether the rest can be read without the dropped keys.
    fn check<'a>(&self, schema: &'a Value, drop_entries: bool) -> (Check<'a>, bool) {
        let mut check = Check { schema, issues: Vec::new(), dropped: Vec::new(), drop_entries };
        let readable = check.table(self.document.as_table(), schema, &mut KeyPath::default());
        check_profile_names(&self.document, &mut check.issues);
        (check, readable)
    }

    fn table(&self) -> toml::Table {
        toml::from_str(self.source.inner()).expect("parsed above")
    }

    fn locate(&self, issues: Vec<Issue>) -> Vec<Issue> {
        issues
            .into_iter()
            .map(|mut issue| {
                let span = issue.span.clone().or_else(|| locate(&self.document, &issue.path));
                issue.locate(span, &self.source);
                issue
            })
            .collect()
    }

    fn error(&self, issues: Vec<Issue>) -> ConfigError {
        ConfigError::new(&self.name, self.locate(issues))
    }
}

/// The parts of the file that the server answers with, so it can't leave out a key in them.
const SERVER_PARTS: [&str; 5] = ["app", "server", "deep_links", "rules", "ios.team_id"];

/// Whether the key at `key` is in, or holds, one of [`SERVER_PARTS`] of the file or of `profile`.
fn server_needs(key: &KeyPath, profile: Option<&str>) -> bool {
    let key = match key.strip_prefix(&path("profiles")) {
        Some(_) => match profile.and_then(|profile| key.strip_prefix(&path("profiles").key(profile))) {
            Some(key) => key,
            None => return false,
        },
        None => key.clone(),
    };
    SERVER_PARTS.iter().map(|part| path(part)).any(|part| key.starts_with(&part) || part.starts_with(&key))
}

/// The config of `file`, with the keys of `profile` over the file's own. It keeps the profiles,
/// because `[cloud]` names them.
fn merge(file: &toml::Table, profile: Option<&str>) -> Result<Config, toml::de::Error> {
    with_profile(file, profile).try_into()
}

/// `file` with the keys of `profile` over its own. A profile on another server doesn't move with
/// the file's, so it takes no `next_url` from there.
fn with_profile(file: &toml::Table, profile: Option<&str>) -> toml::Table {
    let mut merged = file.clone();
    let Some(overrides) = profile.and_then(|profile| overrides(file, profile)) else { return merged };
    overlay(&mut merged, overrides);
    let (url, next_url) = (path("server.url"), path("server.next_url"));
    if get(&merged, &url) != get(file, &url) && !sets(overrides, &next_url) {
        merged = without(merged, [&next_url]);
    }
    merged
}

/// Why [`merge`] could not read the file, or the file with `profile` over it.
fn unreadable(error: &toml::de::Error, profile: Option<&str>) -> Issue {
    let message = error.message().trim();
    let (at, message) = match profile {
        Some(profile) => (path("profiles").key(profile), format!("profile `{profile}`: {message}")),
        None => (KeyPath::default(), message.to_owned()),
    };
    Issue::new("lairport_toml::invalid_type", at, message.clone()).label(message)
}

/// The keys that a table needs and doesn't have once `profile` is over the file, each with its path
/// under the profile, and what to leave out of the profile to read the rest.
fn incomplete(file: &toml::Table, profile: &str, schema: &Value) -> (Vec<(Issue, KeyPath)>, Vec<KeyPath>) {
    let mut merged = with_profile(file, Some(profile));
    // Checked with the file, where none of their keys are required.
    merged.remove("profiles");
    let Ok(merged) = File::read(&merged.to_string(), "") else { return Default::default() };
    let (check, _) = merged.check(schema, true);
    let under = |key: &KeyPath| path("profiles").key(profile).join(&key.0);
    let gaps = check.issues.into_iter().map(|mut issue| {
        issue.message = format!("profile `{profile}`: {}", issue.message);
        let at = under(&issue.path);
        (issue, at)
    });
    (gaps.collect(), check.dropped.iter().map(under).collect())
}

fn overrides<'a>(file: &'a toml::Table, profile: &str) -> Option<&'a toml::Table> {
    file.get("profiles")?.get(profile)?.as_table()
}

/// Names the profile whose app has the problem, and points at the profile's line when the profile
/// set the value.
fn in_profile(mut issue: Issue, file: &toml::Table, profile: &str) -> Issue {
    if overrides(file, profile).is_some_and(|overrides| sets(overrides, &issue.path)) {
        issue.path = path("profiles").key(profile).join(&issue.path.0);
    }
    issue.message = format!("profile `{profile}`: {}", issue.message);
    issue
}

fn unknown_profile(file: &toml::Table, profile: &str) -> Issue {
    let profiles = file.get("profiles").and_then(toml::Value::as_table);
    let known: Vec<&str> = profiles.into_iter().flat_map(toml::Table::keys).map(String::as_str).collect();
    let issue = Issue::new(
        "lairport_toml::unknown_profile",
        path("profiles"),
        format!("there is no profile named `{profile}`"),
    )
    .label("profiles are defined here");
    match (closest(profile, known.iter().copied()), known.is_empty()) {
        (Some(suggestion), _) => issue.help(format!("did you mean `{suggestion}`?")),
        (None, true) => issue.help(format!("add `[profiles.{profile}]` with the keys it changes")),
        (None, false) => issue.help(format!("this file defines {}", known.join(", "))),
    }
}

fn get<'a>(file: &'a toml::Table, path: &KeyPath) -> Option<&'a toml::Value> {
    let (Segment::Key(first), rest) = path.0.split_first()? else { return None };
    rest.iter().try_fold(file.get(first)?, |value, segment| match segment {
        Segment::Key(key) => value.get(key.as_str()),
        Segment::Index(index) => value.get(*index),
    })
}

/// `file` without the keys and list entries at `paths`, where it has them.
fn without<'a>(file: toml::Table, paths: impl IntoIterator<Item = &'a KeyPath>) -> toml::Table {
    let mut file = toml::Value::Table(file);
    // From the last to the first, so that each index still names its own entry.
    for path in paths.into_iter().collect::<BTreeSet<_>>().into_iter().rev() {
        let Some((last, parents)) = path.0.split_last() else { continue };
        let parent = parents.iter().try_fold(&mut file, |value, segment| match segment {
            Segment::Key(key) => value.get_mut(key.as_str()),
            Segment::Index(index) => value.get_mut(*index),
        });
        match (parent, last) {
            (Some(toml::Value::Table(table)), Segment::Key(key)) => {
                table.remove(key);
            }
            (Some(toml::Value::Array(entries)), Segment::Index(index)) if *index < entries.len() => {
                entries.remove(*index);
            }
            _ => {}
        }
    }
    match file {
        toml::Value::Table(file) => file,
        _ => unreachable!("only keys inside the file are removed"),
    }
}

/// `file` without the key at `key`, or without the nearest table or list entry around it that the
/// file can be read without. Also returns what it left out. `profile` is the one over the file.
fn leave_out(file: &toml::Table, key: &KeyPath, profile: Option<&str>) -> Option<(toml::Table, KeyPath)> {
    let mut places: Vec<KeyPath> = profile.map(|profile| path("profiles").key(profile)).into_iter().collect();
    // The file's own value is not in use when the profile sets it.
    if !profile.and_then(|profile| overrides(file, profile)).is_some_and(|overrides| sets(overrides, key)) {
        places.push(KeyPath::default());
    }
    (1..=key.0.len()).rev().find_map(|length| {
        places.iter().find_map(|at| {
            let at = at.clone().join(&key.0[..length]);
            get(file, &at)?;
            let smaller = without(file.clone(), [&at]);
            merge(&smaller, profile).is_ok().then_some((smaller, at))
        })
    })
}

/// The path in the file of what is at `path` once the `dropped` list entries are gone.
fn before_dropping(path: &KeyPath, dropped: &BTreeSet<KeyPath>) -> KeyPath {
    path.0.iter().fold(KeyPath::default(), |at, segment| match segment {
        Segment::Key(key) => at.key(key),
        Segment::Index(index) => {
            let kept = (0..).filter(|entry| !dropped.contains(&at.clone().index(*entry))).nth(*index);
            at.index(kept.unwrap_or(*index))
        }
    })
}

fn check_profile_names(document: &Document<String>, issues: &mut Vec<Issue>) {
    let Some(profiles) = document.get("profiles").and_then(Item::as_table_like) else { return };
    for (name, _) in profiles.iter().filter(|(name, _)| !PROFILE_NAME.is_match(name)) {
        let mut issue = Issue::new(
            "lairport_toml::invalid_value",
            KeyPath::default().key("profiles").key(name),
            format!("`{name}` is not a valid profile name"),
        )
        .label("invalid profile name")
        .help("use lowercase letters, digits, and dashes, such as `staging`");
        issue.span = profiles.get_key_value(name).and_then(|(key, _)| key.span());
        issues.push(issue);
    }
}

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

/// Compares the file with the JSON Schema: its keys, and the type of each value.
struct Check<'a> {
    schema: &'a Value,
    issues: Vec<Issue>,
    /// Keys to leave out to read the rest of the file: each optional one with a value it can't
    /// take, and each one that is missing because its name is misspelled.
    dropped: Vec<KeyPath>,
    /// Whether to drop only the entry of a list that can't be read, not the whole list.
    drop_entries: bool,
}

impl Check<'_> {
    fn unknown_keys(&self) -> impl Iterator<Item = &KeyPath> {
        self.issues.iter().filter(|issue| issue.code == "lairport_toml::unknown_key").map(|issue| &issue.path)
    }

    /// Checks each key of a table. `false` when a required key is missing or can't be read, so the
    /// table can't be read either.
    fn table(&mut self, table: &dyn TableLike, node: &Value, path: &mut KeyPath) -> bool {
        let no_properties = serde_json::Map::new();
        let properties = node["properties"].as_object().unwrap_or(&no_properties);
        let required: Vec<&str> = node["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let mut readable = true;
        let mut misspelled = Vec::new();

        for (key, item) in table.iter() {
            let Some(child) = properties.get(key).or_else(|| node.get("additionalProperties")) else { continue };
            if *child == Value::Bool(false) {
                let known = properties.keys().map(String::as_str);
                let meant = closest(key, known.clone());
                self.unknown_key(table, key, meant, &known.collect::<Vec<_>>(), path);
                misspelled.extend(meant.filter(|meant| !table.contains_key(meant)));
                continue;
            }
            path.0.push(Segment::Key(key.to_owned()));
            if !self.item(item, child, path) {
                match required.contains(&key) {
                    true => readable = false,
                    false => self.dropped.push(path.clone()),
                }
            }
            path.0.pop();
        }

        for key in required.into_iter().filter(|key| !table.contains_key(key)) {
            readable = false;
            if !misspelled.contains(&key) {
                let at = path.clone().key(key);
                let help = missing_help(resolve(&properties[key], self.schema), &at);
                self.issues.push(
                    Issue::new("lairport_toml::invalid_type", at.clone(), format!("`{at}` is missing"))
                        .label(format!("needs `{key}`"))
                        .help(help),
                );
            }
        }
        self.dropped.extend(misspelled.into_iter().map(|key| path.clone().key(key)));
        readable
    }

    fn unknown_key(&mut self, table: &dyn TableLike, key: &str, meant: Option<&str>, known: &[&str], path: &KeyPath) {
        let at = path.clone().key(key);
        let help = match meant {
            Some(meant) => format!("did you mean `{meant}`?"),
            None if known.is_empty() => format!("`[{path}]` takes no keys; remove it"),
            None => format!("valid keys here: {}", known.join(", ")),
        };
        let mut issue = Issue::new("lairport_toml::unknown_key", at.clone(), format!("unknown key `{at}`"))
            .label("not a lairport.toml key")
            .help(help);
        issue.span = table.get_key_value(key).and_then(|(key, _)| key.span());
        self.issues.push(issue);
    }

    /// Checks a value, and the values in it. `false` when the key can't take it.
    fn item(&mut self, item: &Item, node: &Value, path: &mut KeyPath) -> bool {
        let node = resolve(node, self.schema);
        let choices = choices(node);
        if let Some(text) = item.as_str()
            && !choices.is_empty()
        {
            if choices.contains(&text) {
                return true;
            }
            let help = match closest(text, choices.iter().copied()) {
                Some(meant) => format!("did you mean `{meant}`?"),
                None => format!("use one of: {}", choices.join(", ")),
            };
            self.issues.push(
                Issue::new("lairport_toml::invalid_type", path.clone(), format!("`{path}` can't be `{text}`"))
                    .label("not a valid value")
                    .help(help),
            );
            return false;
        }
        if !takes(node, item) {
            let expected = expected(node, self.schema);
            self.issues.push(
                Issue::new("lairport_toml::invalid_type", path.clone(), format!("`{path}` must be {expected}"))
                    .label(format!("expected {expected}"))
                    .help(type_help(node, item, path, self.schema)),
            );
            return false;
        }
        if let Some(table) = item.as_table_like() {
            return self.table(table, node, path);
        }

        let entries: Vec<Item> = match item {
            Item::ArrayOfTables(tables) => tables.iter().cloned().map(Item::Table).collect(),
            Item::Value(toml_edit::Value::Array(values)) => values.iter().cloned().map(Item::Value).collect(),
            _ => Vec::new(),
        };
        // An entry's example is the first one in the list's.
        let mut entry_node = resolve(&node["items"], self.schema).clone();
        if let (Some(fields), Some(example)) = (entry_node.as_object_mut(), node["examples"][0].get(0)) {
            fields.entry("examples").or_insert_with(|| vec![example.clone()].into());
        }
        let mut readable = true;
        for (index, entry) in entries.iter().enumerate() {
            path.0.push(Segment::Index(index));
            if !self.item(entry, &entry_node, path) {
                match self.drop_entries {
                    true => self.dropped.push(path.clone()),
                    false => readable = false,
                }
            }
            path.0.pop();
        }
        readable
    }
}

/// The values an enum key takes, or none for any other key.
fn choices(node: &Value) -> Vec<&str> {
    let options = node["oneOf"].as_array().into_iter().flatten().chain([node]);
    options
        .flat_map(|option| option["enum"].as_array().into_iter().flatten().chain(option.get("const")))
        .filter_map(Value::as_str)
        .collect()
}

/// The JSON types a key takes, or none when it takes any.
fn types_of(node: &Value) -> Vec<&str> {
    match &node["type"] {
        Value::Array(names) => names.iter().filter_map(Value::as_str).filter(|name| *name != "null").collect(),
        _ if node["oneOf"].is_array() => vec!["string"],
        name => name.as_str().into_iter().collect(),
    }
}

/// The first of [`types_of`], or an empty string.
fn type_of(node: &Value) -> &str {
    types_of(node).first().copied().unwrap_or_default()
}

fn takes(node: &Value, item: &Item) -> bool {
    let types = types_of(node);
    types.is_empty() || types.into_iter().any(|name| takes_type(name, node, item))
}

fn takes_type(name: &str, node: &Value, item: &Item) -> bool {
    match name {
        "string" => item.is_str(),
        "boolean" => item.is_bool(),
        // Only what the key can hold: `validate` says why a number such as an old API level is refused.
        "integer" => item.as_integer().is_some_and(|number| match node["format"].as_str() {
            Some("uint16") => u16::try_from(number).is_ok(),
            Some("uint32") => u32::try_from(number).is_ok(),
            _ => true,
        }),
        "number" => item.is_integer() || item.is_float(),
        "array" => item.is_array() || item.is_array_of_tables(),
        "object" => item.is_table_like(),
        _ => true,
    }
}

/// What a key takes, in words, such as `a list of text`.
fn expected(node: &Value, root: &Value) -> String {
    match type_of(node) {
        "string" if types_of(node).contains(&"object") => "text or a table".into(),
        "string" => "text".into(),
        "boolean" => "`true` or `false`".into(),
        "integer" => match (node["minimum"].as_u64(), node["maximum"].as_u64()) {
            (Some(min), Some(max)) => format!("a whole number from {min} to {max}"),
            (Some(min), None) => format!("a whole number of {min} or more"),
            _ => "a whole number".into(),
        },
        "number" => "a number".into(),
        "array" => match type_of(resolve(&node["items"], root)) {
            "string" => "a list of text".into(),
            "object" => "a list of tables".into(),
            _ => "a list".into(),
        },
        _ => "a table".into(),
    }
}

/// How to write the value at `path` so that its key takes it.
fn type_help(node: &Value, item: &Item, path: &KeyPath, root: &Value) -> String {
    use toml_edit::Value::{Datetime, Float, Integer, String};

    let choices = choices(node);
    if !choices.is_empty() {
        return format!("use one of: {}", choices.join(", "));
    }
    let written = item.as_value().map(|value| value.clone().decorated("", "").to_string()).unwrap_or_default();
    let such_as = sample(node).map(|sample| format!(", such as {}", line(path, &sample))).unwrap_or_default();
    match (type_of(node), item.as_value()) {
        ("string", Some(Integer(_) | Float(_) | Datetime(_))) if matches_pattern(node, &written) => {
            format!("write it in quotes, as {}", line(path, &format!("\"{written}\"")))
        }
        ("string", _) => format!("write text in quotes{such_as}"),
        ("boolean", _) => format!("use {} or {}, without quotes", line(path, "true"), line(path, "false")),
        ("integer", Some(String(text)))
            if text.value().parse().is_ok_and(|n: i64| takes(node, &toml_edit::value(n))) =>
        {
            format!("write it without quotes, as {}", line(path, text.value()))
        }
        ("integer", Some(Integer(_) | Float(_))) => format!("use a whole number in that range{such_as}"),
        ("integer" | "number", _) => format!("write a number without quotes{such_as}"),
        ("array", _) if type_of(resolve(&node["items"], root)) == "object" => {
            format!("write each one under its own `[[{path}]]`")
        }
        ("array", Some(String(text)))
            if node["minItems"].as_u64().is_none_or(|least| least <= 1)
                && matches_pattern(resolve(&node["items"], root), text.value()) =>
        {
            format!("write it as a list, as {}", line(path, &format!("[{written}]")))
        }
        ("array", _) => format!("write a list in square brackets{such_as}"),
        _ => match path.0.split_last() {
            Some((Segment::Index(_), list)) => {
                format!("write each one under its own `[[{}]]`", KeyPath(list.to_vec()))
            }
            _ => format!("write it as `[{path}]`, on a line of its own"),
        },
    }
}

/// Whether `text` has the form that the key asks for, when it asks for one.
fn matches_pattern(node: &Value, text: &str) -> bool {
    node["pattern"].as_str().is_none_or(|pattern| Regex::new(pattern).is_ok_and(|pattern| pattern.is_match(text)))
}

/// How to add the missing key at `path`.
fn missing_help(node: &Value, path: &KeyPath) -> String {
    let choices = choices(node);
    match (type_of(node), sample(node)) {
        _ if !choices.is_empty() => format!("add it with one of: {}", choices.join(", ")),
        ("object", _) => format!("add `[{path}]` to lairport.toml"),
        (_, Some(sample)) => format!("add it, such as {}", line(path, &sample)),
        _ => "add it".into(),
    }
}

/// A value the key takes, as TOML: its example, its default, or its lowest number.
fn sample(node: &Value) -> Option<String> {
    let empty = |value: &Value| value.as_array().is_some_and(Vec::is_empty);
    [&node["examples"][0], &node["default"], &node["minimum"]]
        .into_iter()
        .find(|value| !value.is_null() && !empty(value))
        .map(Value::to_string)
}

/// `value` as the line of the file that sets the key at `path`, or alone for an entry of a list.
fn line(path: &KeyPath, value: &str) -> String {
    match path.0.last() {
        Some(Segment::Key(key)) => format!("`{} = {value}`", toml_edit::Key::new(key)),
        _ => format!("`{value}`"),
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
