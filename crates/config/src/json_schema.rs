//! The JSON Schema of `lairport.toml`, which editors complete from and the parser checks keys and
//! types against.

use serde_json::{Value, json};

use crate::Config;

/// The JSON Schema of `lairport.toml`, for editor completion through Taplo or Even Better TOML.
pub fn json_schema() -> Value {
    let mut schema = schemars::schema_for!(Config).to_value();
    let profile = profile(&schema);
    schema["$defs"]["Profile"] = profile;
    refuse_unknown_keys(&mut schema);
    schema
}

/// Follows a `$ref` to the schema it names, and an optional key to the schema of its value.
pub(crate) fn resolve<'a>(node: &'a Value, root: &'a Value) -> &'a Value {
    if let Some(name) = node["$ref"].as_str().and_then(|r| r.strip_prefix("#/$defs/")) {
        return &root["$defs"][name];
    }
    match node["anyOf"].as_array().and_then(|options| options.iter().find(|option| option["type"] != "null")) {
        Some(option) => resolve(option, root),
        None => node,
    }
}

/// The keys of `[profiles.<name>]`: the file's own, with none of them required. A profile changes
/// how the app builds, not where Lairport Cloud builds it from.
fn profile(root: &Value) -> Value {
    let mut properties = root["properties"].clone();
    for key in ["profiles", "cloud"] {
        properties.as_object_mut().expect("the schema has properties").remove(key);
    }
    let keys = json!({
        "description": "The keys this profile changes, written as in the rest of lairport.toml, such as `server.url = \"https://staging.acme.com\"`.",
        "type": "object",
        "properties": properties,
    });
    without_required(&keys, root)
}

/// `node` with no required keys in it or in the tables under it. Entries of a list keep theirs,
/// because a profile replaces the whole list.
fn without_required(node: &Value, root: &Value) -> Value {
    let table = resolve(node, root);
    let mut partial = table.clone();
    let Some(fields) = partial.as_object_mut() else { return node.clone() };
    fields.remove("required");
    for child in
        fields.get_mut("properties").and_then(Value::as_object_mut).into_iter().flat_map(|all| all.values_mut())
    {
        *child = without_required(child, root);
    }
    if let Some(child) = fields.get_mut("additionalProperties") {
        *child = without_required(child, root);
    }
    if partial == *table {
        return node.clone();
    }
    // The key's own description, over its table's.
    if let Some(description) = node.get("description") {
        partial["description"] = description.clone();
    }
    partial
}

/// Makes editors flag a key that a table does not have. Maps, such as `ios.info_plist`, stay open.
fn refuse_unknown_keys(node: &mut Value) {
    match node {
        Value::Object(fields) => {
            fields.values_mut().for_each(refuse_unknown_keys);
            if fields.get("properties").is_some_and(Value::is_object) {
                fields.insert("additionalProperties".into(), false.into());
            }
        }
        Value::Array(items) => items.iter_mut().for_each(refuse_unknown_keys),
        _ => {}
    }
}
