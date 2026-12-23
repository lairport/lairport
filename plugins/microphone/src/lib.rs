//! Microphone recording for Lairport apps: start, pause, resume, and stop a recording, with the
//! sound's level for a meter, as AAC in an `.m4a` file.
//!
//! Pages call it through `native.microphone` in `@lairport/core`. The native code under `android/`
//! and `ios/` records, and also reports the level and a phone call or another app taking the
//! microphone. `stop` resolves where the recording was saved, `read` hands its bytes to the page,
//! `recordings` lists what the app still has, and `delete` removes one.
//!
//! The sound goes to an `.aac` file, which a closed app leaves readable, since each piece of sound
//! in it stands alone. `stop` copies it into the `.m4a`, and `recordings` does that for an `.aac`
//! file that a closed app left behind.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::plugin::{Builder, TauriPlugin};
use tauri::Runtime;

#[cfg_attr(not(mobile), allow(dead_code))]
mod folders;

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_lairport_microphone);

/// The plugin, for `tauri::Builder::plugin`. `lairport sync` registers it when `microphone = true`
/// is under `[plugins]` in lairport.toml.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    let builder = Builder::new("lairport-microphone");

    #[cfg(mobile)]
    let builder = builder
        .invoke_handler(tauri::generate_handler![
            phone::start,
            phone::stop,
            phone::read,
            phone::recordings,
            phone::delete
        ])
        .setup(|app, api| {
            use tauri::Manager;

            #[cfg(target_os = "android")]
            let native = api.register_android_plugin("app.lairport.microphone", "MicrophonePlugin")?;
            #[cfg(target_os = "ios")]
            let native = api.register_ios_plugin(init_plugin_lairport_microphone)?;
            app.manage(phone::Native(native));
            Ok(())
        });

    builder.build()
}

/// A finished recording, as the native code saved it.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recording {
    path: PathBuf,
    name: String,
    #[serde(rename = "type")]
    mime_type: String,
    /// Seconds of sound, leaving out the time it was paused.
    duration: f64,
    size: u64,
}

fn refusal(code: &str, message: impl Into<String>) -> Value {
    json!({ "message": message.into(), "code": code })
}

/// Newest first. Each file's name begins with the time its recording started.
#[cfg_attr(not(mobile), allow(dead_code))]
fn newest_first(mut recordings: Vec<Recording>) -> Vec<Recording> {
    recordings.sort_by(|one, other| other.path.cmp(&one.path));
    recordings
}

/// The bytes of the recording at `path`, when it is in `folder`, so a page can't ask for any other
/// file on the phone.
#[cfg_attr(not(mobile), allow(dead_code))]
fn read(path: &Path, folder: PathBuf) -> Result<Vec<u8>, Value> {
    std::fs::read(recording(path, folder)?)
        .map_err(|error| refusal("unavailable", format!("The recording could not be read: {error}")))
}

/// Deletes the recording at `path`, when it is in `folder`.
#[cfg_attr(not(mobile), allow(dead_code))]
fn delete(path: &Path, folder: PathBuf) -> Result<(), Value> {
    std::fs::remove_file(recording(path, folder)?)
        .map_err(|error| refusal("unavailable", format!("The recording could not be deleted: {error}")))
}

fn recording(path: &Path, folder: PathBuf) -> Result<PathBuf, Value> {
    folders::within(path, &[folder]).ok_or_else(|| {
        refusal(
            "notFound",
            format!(
                "There is no recording at \"{}\". Pass the path of one that native.microphone.recordings() lists.",
                path.display()
            ),
        )
    })
}

#[cfg(mobile)]
mod phone {
    use std::path::PathBuf;

    use serde::de::DeserializeOwned;
    use serde::Deserialize;
    use serde_json::{json, Value};
    use tauri::ipc::Response;
    use tauri::plugin::mobile::PluginInvokeError;
    use tauri::plugin::PluginHandle;
    use tauri::{AppHandle, Manager, Runtime};

    use super::{refusal, Recording};

    pub struct Native<R: Runtime>(pub PluginHandle<R>);

    /// Asks for the microphone the first time, then starts recording.
    #[tauri::command]
    pub async fn start<R: Runtime>(app: AppHandle<R>) -> Result<(), Value> {
        let folder = folder(&app)?;
        std::fs::create_dir_all(&folder).map_err(unavailable)?;
        run::<R, Value>(&app, "start", json!({ "folder": folder })).await?;

        Ok(())
    }

    /// Stops the recording, resolving where it was saved.
    #[tauri::command]
    pub async fn stop<R: Runtime>(app: AppHandle<R>) -> Result<Recording, Value> {
        run(&app, "stop", json!({})).await
    }

    /// The bytes of a recording. The file stays where it is, for `native.files.upload`.
    #[tauri::command]
    pub async fn read<R: Runtime>(app: AppHandle<R>, path: PathBuf) -> Result<Response, Value> {
        let folder = folder(&app)?;
        tauri::async_runtime::spawn_blocking(move || super::read(&path, folder).map(Response::new))
            .await
            .map_err(unavailable)?
    }

    #[derive(Deserialize)]
    struct Saved {
        recordings: Vec<Recording>,
    }

    /// The recordings the app has, newest first, with those that a closed app left unfinished.
    #[tauri::command]
    pub async fn recordings<R: Runtime>(app: AppHandle<R>) -> Result<Vec<Recording>, Value> {
        let saved: Saved = run(&app, "recordings", json!({ "folder": folder(&app)? })).await?;

        Ok(super::newest_first(saved.recordings))
    }

    /// Deletes a recording, such as once your app has uploaded it.
    #[tauri::command]
    pub async fn delete<R: Runtime>(app: AppHandle<R>, path: PathBuf) -> Result<(), Value> {
        super::delete(&path, folder(&app)?)
    }

    /// Where recordings are kept until the app deletes them. The system clears the cache and
    /// temporary folders by itself.
    fn folder<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, Value> {
        let data = app.path().app_data_dir().map_err(unavailable)?;

        Ok(data.join("lairport-files").join("recordings"))
    }

    /// Runs a command of the native code. A refusal keeps its `code`, such as `notRecording`.
    async fn run<R: Runtime, T: DeserializeOwned>(app: &AppHandle<R>, command: &str, args: Value) -> Result<T, Value> {
        let native = app.state::<Native<R>>();
        native.0.run_mobile_plugin_async(command, args).await.map_err(|error| match error {
            PluginInvokeError::InvokeRejected(refused) => refusal(
                refused.code.as_deref().unwrap_or("unavailable"),
                refused.message.unwrap_or_else(|| "The microphone failed.".to_owned()),
            ),
            other => unavailable(other),
        })
    }

    fn unavailable(error: impl std::fmt::Display) -> Value {
        refusal("unavailable", format!("The microphone failed: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::{delete, newest_first, read, Recording};

    /// An app's data folder with a recording from an earlier launch, deleted when the test ends.
    struct Data(PathBuf);

    impl Data {
        fn new(test: &str) -> Self {
            let data = std::env::temp_dir().join(format!("lairport-microphone-{test}-{}", std::process::id()));
            fs::create_dir_all(data.join("recordings")).unwrap();
            fs::write(data.join("recordings/1-a.m4a"), b"sound").unwrap();
            fs::write(data.join("cookies.db"), b"secret").unwrap();
            Self(data)
        }

        fn folder(&self) -> PathBuf {
            self.0.join("recordings")
        }
    }

    impl Drop for Data {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn reads_and_deletes_a_recording_from_an_earlier_launch() {
        let data = Data::new("earlier");
        let path = data.folder().join("1-a.m4a");

        assert_eq!(read(&path, data.folder()).unwrap(), b"sound");
        delete(&path, data.folder()).unwrap();
        assert!(!path.exists());
        assert_eq!(read(&path, data.folder()).unwrap_err()["code"], "notFound");
    }

    #[test]
    fn refuses_a_file_that_is_not_a_recording() {
        let data = Data::new("outside");

        for path in [
            data.0.join("cookies.db"),
            data.folder().join("../cookies.db"),
            data.folder(),
            Path::new("1-a.m4a").to_path_buf(),
        ] {
            let error = read(&path, data.folder()).expect_err(&path.to_string_lossy());
            assert_eq!(error["code"], "notFound");
            assert!(error["message"].as_str().unwrap().contains("native.microphone.recordings()"), "{error}");
            assert_eq!(delete(&path, data.folder()).unwrap_err()["code"], "notFound");
        }
        assert!(data.0.join("cookies.db").exists());
    }

    #[test]
    fn lists_the_newest_recording_first() {
        let recordings = ["1766400000000-b", "1766500000000-a", "1766300000000-c"].map(|file| Recording {
            path: format!("/data/recordings/{file}.m4a").into(),
            name: file.to_owned(),
            mime_type: "audio/mp4".to_owned(),
            duration: 5.0,
            size: 9,
        });

        let names: Vec<_> = newest_first(recordings.into()).into_iter().map(|recording| recording.name).collect();

        assert_eq!(names, ["1766500000000-a", "1766400000000-b", "1766300000000-c"]);
    }
}
