//! What a page may ask of the camera and the picker. The options are read here, before any native
//! code runs, so a wrong one is refused in the page's own terms. A key this version doesn't know is
//! ignored, as a page may be newer than the app, and `null` counts as missing.

use serde::Serialize;
use serde_json::Value;

/// The options of `take_photo`.
#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_size: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<f64>,
    pub keep_location: bool,
}

impl PhotoOptions {
    pub fn read(options: &Value) -> Result<Self, String> {
        Ok(Self {
            camera: camera(options)?,
            max_size: at_least_one(options, "maxSize")?,
            quality: quality(options)?,
            keep_location: boolean(options, "keepLocation")?,
        })
    }
}

/// The options of `record_video`.
#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_duration: Option<i32>,
}

impl VideoOptions {
    pub fn read(options: &Value) -> Result<Self, String> {
        Ok(Self { camera: camera(options)?, max_duration: at_least_one(options, "maxDuration")? })
    }
}

/// The options of `pick`.
#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickOptions {
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<i32>,
    pub multiple: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_size: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<f64>,
    pub keep_location: bool,
}

impl PickOptions {
    pub fn read(options: &Value) -> Result<Self, String> {
        Ok(Self {
            kind: one_of(options, "type", &["image", "video", "any"])?,
            limit: at_least_one(options, "limit")?,
            multiple: boolean(options, "multiple")?,
            max_size: at_least_one(options, "maxSize")?,
            quality: quality(options)?,
            keep_location: boolean(options, "keepLocation")?,
        })
    }
}

/// Whether the page wants the files that could not be saved in the list too, as entries with an
/// `error`. A page from before these entries would take one for a file, so it has to ask.
pub fn failures(options: &Value) -> Result<bool, String> {
    boolean(options, "failures")
}

fn boolean(options: &Value, name: &str) -> Result<bool, String> {
    match &options[name] {
        Value::Null => Ok(false),
        Value::Bool(value) => Ok(*value),
        other => Err(format!("The {name} option must be true or false, but it was {other}.")),
    }
}

fn camera(options: &Value) -> Result<Option<&'static str>, String> {
    one_of(options, "camera", &["back", "front"])
}

fn quality(options: &Value) -> Result<Option<f64>, String> {
    match &options["quality"] {
        Value::Null => Ok(None),
        value => match value.as_f64() {
            Some(quality) if (0.0..=1.0).contains(&quality) => Ok(Some(quality)),
            _ => Err(format!("The quality option must be from 0 to 1, but it was {value}.")),
        },
    }
}

/// A number of pixels, items, or seconds. A page may work it out, as from the screen's width, so a
/// fraction is rounded down.
fn at_least_one(options: &Value, name: &str) -> Result<Option<i32>, String> {
    match &options[name] {
        Value::Null => Ok(None),
        value => match value.as_f64() {
            Some(number) if number >= 1.0 => Ok(Some(number as i32)),
            _ => Err(format!("The {name} option must be at least 1, but it was {value}.")),
        },
    }
}

fn one_of(options: &Value, name: &str, known: &[&'static str]) -> Result<Option<&'static str>, String> {
    let value = &options[name];
    if value.is_null() {
        return Ok(None);
    }
    known.iter().find(|known| value == **known).map(|known| Some(*known)).ok_or_else(|| {
        let known: Vec<_> = known.iter().map(|known| format!("\"{known}\"")).collect();
        format!("The {name} option must be one of {}, but it was {value}.", known.join(", "))
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn passes_on_the_options_a_page_gives() {
        let options = json!({ "camera": "front", "maxSize": 2048, "quality": 0.5, "keepLocation": true });
        assert_eq!(json!(PhotoOptions::read(&options).unwrap()), options);

        let video = VideoOptions::read(&json!({ "camera": "back", "maxDuration": 60 })).unwrap();
        assert_eq!(json!(video), json!({ "camera": "back", "maxDuration": 60 }));

        let options = json!({ "type": "any", "limit": 5, "multiple": true, "quality": 1.0, "keepLocation": true });
        assert_eq!(json!(PickOptions::read(&options).unwrap()), options);
    }

    #[test]
    fn leaves_out_null_and_unknown_options() {
        // The phones' own code would fail on a null quality.
        let options = json!({ "camera": null, "maxSize": null, "quality": null, "flash": "auto" });
        // A photo loses its location unless the page asks to keep it.
        assert_eq!(json!(PhotoOptions::read(&options).unwrap()), json!({ "keepLocation": false }));
        let pick = PickOptions::read(&json!({ "multiple": null, "keepLocation": null })).unwrap();
        assert_eq!(json!(pick), json!({ "multiple": false, "keepLocation": false }));
        assert_eq!(VideoOptions::read(&json!(null)), Ok(VideoOptions::default()));
    }

    #[test]
    fn rounds_a_fraction_down_and_caps_a_huge_number() {
        let options = json!({ "maxSize": 1080.75, "limit": 1e12 });
        let pick = PickOptions::read(&options).unwrap();
        assert_eq!((pick.max_size, pick.limit), (Some(1080), Some(i32::MAX)));
    }

    #[test]
    fn refuses_numbers_out_of_range() {
        for (option, value) in
            [("limit", json!(0)), ("limit", json!("5")), ("maxSize", json!(-1)), ("maxSize", json!(0.5))]
        {
            let error = PickOptions::read(&json!({ option: value })).unwrap_err();
            assert_eq!(error, format!("The {option} option must be at least 1, but it was {value}."));
        }
        assert!(VideoOptions::read(&json!({ "maxDuration": 0 })).is_err());
        for quality in [json!(2), json!(-0.1), json!("high")] {
            let error = PhotoOptions::read(&json!({ "quality": quality })).unwrap_err();
            assert_eq!(error, format!("The quality option must be from 0 to 1, but it was {quality}."));
        }
    }

    #[test]
    fn lists_failures_only_for_a_page_that_asks() {
        assert_eq!(failures(&json!({})), Ok(false));
        assert_eq!(failures(&json!({ "failures": true })), Ok(true));
        assert!(failures(&json!({ "failures": "yes" })).is_err());
    }

    #[test]
    fn refuses_a_camera_or_type_it_does_not_know() {
        assert_eq!(
            PhotoOptions::read(&json!({ "camera": "side" })).unwrap_err(),
            r#"The camera option must be one of "back", "front", but it was "side"."#
        );
        assert_eq!(
            PickOptions::read(&json!({ "type": "photo" })).unwrap_err(),
            r#"The type option must be one of "image", "video", "any", but it was "photo"."#
        );
        assert!(VideoOptions::read(&json!({ "camera": 1 })).is_err());
        assert_eq!(
            PickOptions::read(&json!({ "multiple": "yes" })).unwrap_err(),
            r#"The multiple option must be true or false, but it was "yes"."#
        );
        assert!(PhotoOptions::read(&json!({ "keepLocation": 1 })).is_err());
    }
}
