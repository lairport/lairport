//! The property lists in the Xcode project: `Info.plist` and the entitlements. Tauri, Xcode, and
//! the build scripts of plugins write to them too, so `sync` changes only its own keys.

use std::collections::BTreeMap;

use plist::{Dictionary, Error, Value};

/// `current`, an XML or binary property list, with every key of `wanted`. The keys in `previous`,
/// which `sync` wrote last time, and in `always_owned` leave it when `wanted` lacks them. The bytes
/// stay as they are when no value differs.
pub fn merge(
    current: &[u8],
    wanted: &BTreeMap<String, serde_json::Value>,
    previous: &[String],
    always_owned: &[&str],
) -> Result<Vec<u8>, Error> {
    let before: Dictionary = plist::from_bytes(current)?;
    let mut merged = before.clone();
    let owned = previous.iter().map(String::as_str).chain(always_owned.iter().copied());
    for key in owned.filter(|key| !wanted.contains_key(*key)) {
        merged.remove(key);
    }
    for (key, value) in wanted {
        merged.insert(key.clone(), plist::to_value(value)?);
    }
    if merged == before {
        return Ok(current.to_vec());
    }
    let mut xml = Vec::new();
    Value::Dictionary(merged).to_writer_xml(&mut xml)?;
    xml.push(b'\n');
    Ok(xml)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const INFO: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleVersion</key>
	<string>7</string>
	<key>FromAPlugin</key>
	<array><string>theirs</string></array>
	<key>NSCameraUsageDescription</key>
	<string>Scan receipts.</string>
</dict>
</plist>
"#;

    fn wanted(entries: serde_json::Value) -> BTreeMap<String, serde_json::Value> {
        serde_json::from_value(entries).unwrap()
    }

    fn read(bytes: &[u8]) -> serde_json::Value {
        plist::from_bytes(bytes).unwrap()
    }

    #[test]
    fn merge_changes_only_its_own_keys() {
        let entries = wanted(json!({
            "CFBundleDisplayName": "Acme & Co",
            "UIBackgroundModes": ["audio"],
            "Limits": { "count": 3, "ratio": 1.5, "on": true },
        }));
        let previous = ["NSCameraUsageDescription".to_owned()];
        let merged = merge(INFO.as_bytes(), &entries, &previous, &["NotThere"]).unwrap();
        assert_eq!(
            read(&merged),
            json!({
                "CFBundleVersion": "7",
                "FromAPlugin": ["theirs"],
                "CFBundleDisplayName": "Acme & Co",
                "UIBackgroundModes": ["audio"],
                "Limits": { "count": 3, "ratio": 1.5, "on": true },
            }),
            "a plugin's key stays, and a recorded one that is no longer wanted goes"
        );

        let keys: Vec<String> = entries.keys().cloned().collect();
        assert_eq!(merge(&merged, &entries, &keys, &[]).unwrap(), merged, "a second run changes nothing");
    }

    #[test]
    fn merge_keeps_the_bytes_when_no_value_differs() {
        let same = wanted(json!({ "NSCameraUsageDescription": "Scan receipts." }));
        assert_eq!(merge(INFO.as_bytes(), &same, &[], &[]).unwrap(), INFO.as_bytes());
    }

    #[test]
    fn merge_removes_an_owned_key_it_never_recorded() {
        let merged = merge(INFO.as_bytes(), &BTreeMap::new(), &[], &["NSCameraUsageDescription"]).unwrap();
        assert_eq!(read(&merged), json!({ "CFBundleVersion": "7", "FromAPlugin": ["theirs"] }));
    }

    #[test]
    fn merge_reads_a_binary_plist() {
        let mut binary = Vec::new();
        plist::from_bytes::<Value>(INFO.as_bytes()).unwrap().to_writer_binary(&mut binary).unwrap();
        assert!(binary.starts_with(b"bplist"));
        assert_eq!(merge(&binary, &BTreeMap::new(), &[], &[]).unwrap(), binary);
        let merged = merge(&binary, &wanted(json!({ "CFBundleVersion": "8" })), &[], &[]).unwrap();
        assert_eq!(read(&merged)["CFBundleVersion"], "8");
        assert_eq!(read(&merged)["FromAPlugin"], json!(["theirs"]));
    }

    #[test]
    fn merge_refuses_what_is_not_a_plist() {
        assert!(merge(b"<<<<<<< HEAD", &BTreeMap::new(), &[], &[]).is_err());
    }
}
