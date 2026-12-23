//! Push notifications, sent as a notification channel.
//!
//! The app registers for push with `native.push.register()` and posts the token and platform it
//! returns to your server. Store them in a `devices` table with a unique `token`, then tell Laravel
//! which phones a user has by mapping your rows to [`Device`]:
//!
//! ```no_run
//! use lairport::push::{self, Push, PushMessage};
//! use laravel::notification;
//! use laravel::notification::Receives;
//!
//! # struct Device { token: String, platform: String }
//! # struct User { devices: Vec<Device> }
//! # struct ReceiptApproved { id: u64, merchant: String }
//! impl Receives<Push> for User {
//!     fn route(&self) -> Option<Vec<push::Device>> {
//!         let devices = self.devices.iter().filter_map(|device| {
//!             let platform = device.platform.parse().ok()?;
//!             Some(push::Device::new(&device.token, platform))
//!         });
//!         Some(devices.collect())
//!     }
//! }
//!
//! #[notification]
//! impl ReceiptApproved {
//!     #[via(Push)]
//!     fn push(&self, _user: &User) -> PushMessage {
//!         PushMessage::new("Receipt approved")
//!             .body(format!("{} was approved.", self.merchant))
//!             .url(format!("/receipts/{}", self.id))
//!     }
//! }
//! ```
//!
//! The handler that stores a phone deletes any row with its token before the insert. A session can
//! end without a logout, so the row may still belong to the last person who used the phone, and
//! their notifications would go to the next one.
//!
//! When Firebase or Apple says a device is gone, the channel skips it and dispatches
//! [`DeviceGone`]. Its example is a listener that deletes the row.
//!
//! Send from the queue with `notification::to(&user).queue(ReceiptApproved { .. })`, so that a
//! failed push is tried again. The default cache store remembers for an hour which phones a message
//! reached, and another try skips them. When several workers send push, give them a store they
//! share, such as `database` or `redis`.
//!
//! Android devices receive push through Firebase Cloud Messaging and iPhones through the Apple
//! Push Notification service. Set the credentials in `.env`; each takes a file path, relative to
//! the application, or the file's contents:
//!
//! - `FIREBASE_CREDENTIALS`: the Firebase service account's JSON key.
//! - `APNS_KEY`, `APNS_KEY_ID`: the `.p8` key from Apple, and its ID.
//! - `APNS_TEAM_ID` and `APNS_TOPIC` default to `ios.team_id` and `app.id` in `lairport.toml`.
//! - `APNS_PRODUCTION=true` sends to App Store and TestFlight builds rather than development
//!   builds.
//!
//! An iPhone's token works in one of Apple's two push environments. When Apple refuses a token in
//! the one `APNS_PRODUCTION` picks, the channel tries the other. If the push arrives there, it logs
//! a warning, once per process, that the setting doesn't match the build. Only a token that both
//! refuse is reported as gone.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::{LazyLock, Mutex, Once};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::stream::{self, StreamExt};
use laravel::cache;
use laravel::config::{Config, Env, Section};
use laravel::http::client::{self, Client, PendingRequest};
use laravel::notification;
use laravel::task;
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub use crate::request::Platform;

/// The most an Apple or Firebase push payload may hold.
const PAYLOAD_LIMIT: usize = 4096;

/// The most bytes Apple accepts in a collapse key.
const COLLAPSE_KEY_LIMIT: usize = 64;

/// How many phones are sent to at the same time.
const SENDS_AT_ONCE: usize = 8;

/// How long Google or Apple may take to answer. A queued job has 60 seconds for all its phones.
const TIME_LIMIT: Duration = Duration::from_secs(10);

/// How long the cache may take to answer, so that one that hangs doesn't use up the job's time.
const CACHE_TIME_LIMIT: Duration = Duration::from_secs(2);

const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";

/// Where Apple takes pushes for App Store and TestFlight builds.
const APNS_PRODUCTION_URL: &str = "https://api.push.apple.com";

/// Where Apple takes pushes for development builds.
const APNS_DEVELOPMENT_URL: &str = "https://api.sandbox.push.apple.com";

/// The push channel. Notifiables implement `Receives<Push>` with the devices they use.
#[derive(Debug, Clone, Copy)]
pub struct Push;

/// A phone that registered for push, as `native.push.register()` returns it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Device {
    /// The token Firebase or Apple gave the app.
    pub token: String,
    pub platform: Platform,
}

impl Device {
    pub fn new(token: impl Into<String>, platform: Platform) -> Self {
        Self { token: token.into(), platform }
    }
}

/// Dispatched when Firebase or Apple says a device no longer exists: the app was uninstalled, or
/// the phone got a new token. Listen for it to forget the device:
///
/// ```no_run
/// use lairport::push::DeviceGone;
/// use laravel::event::{Event, listener};
///
/// # // Stands in for the app's model, which needs the `database` feature of `laravel-rust`.
/// # struct Device;
/// # struct Token;
/// # struct Query;
/// # impl Device {
/// #     const token: Token = Token;
/// #     fn query() -> Query { Query }
/// # }
/// # impl Token {
/// #     fn eq(&self, _token: &str) -> bool { true }
/// # }
/// # impl Query {
/// #     fn filter(self, _matches: bool) -> Self { self }
/// #     async fn delete(self) -> laravel::Result<u64> { Ok(1) }
/// # }
/// #[listener]
/// pub async fn forget_device(event: Event<DeviceGone>) -> laravel::Result<()> {
///     Device::query().filter(Device::token.eq(&event.device.token)).delete().await?;
///     Ok(())
/// }
/// ```
#[derive(Debug, Clone, laravel::event::Event)]
#[non_exhaustive]
pub struct DeviceGone {
    pub device: Device,
}

/// What a push notification says. Tapping it opens the app at [`url`](Self::url).
///
/// Each message from [`new`](Self::new) is a push of its own, and a phone gets it once: sending the
/// same message, or a clone of it, again within an hour skips the phones it reached.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PushMessage {
    pub title: String,
    pub body: Option<String>,
    /// A path in the app to open when the notification is tapped, such as `/receipts/42`.
    pub url: Option<String>,
    /// Extra values the app receives with the notification.
    pub data: BTreeMap<String, String>,
    /// The number on the app's icon, such as unread messages. `0` clears it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge: Option<u32>,
    /// How long Firebase and Apple keep the push for a phone they can't reach.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ttl: Option<Duration>,
    /// The key of the pushes that replace each other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collapse: Option<String>,
    /// The Android notification channel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// The sound to play, in place of the phone's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
    /// What to change in the payload for Apple.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub apns: Option<Value>,
    /// What to change in the message for Firebase.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fcm: Option<Value>,
    /// Stays the same on each try of a queued send, to skip the phones that were served. Empty for
    /// a message that an older version queued, which is sent to every phone.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    id: String,
}

/// Messages are equal when they say the same, whichever push they belong to.
impl PartialEq for PushMessage {
    fn eq(&self, other: &Self) -> bool {
        let Self { title, body, url, data, badge, ttl, collapse, channel, sound, apns, fcm, id: _ } = self;
        *title == other.title
            && *body == other.body
            && *url == other.url
            && *data == other.data
            && *badge == other.badge
            && *ttl == other.ttl
            && *collapse == other.collapse
            && *channel == other.channel
            && *sound == other.sound
            && *apns == other.apns
            && *fcm == other.fcm
    }
}

impl Eq for PushMessage {}

impl PushMessage {
    pub fn new(title: impl Into<String>) -> Self {
        Self { title: title.into(), id: laravel::str::random(40), ..Self::default() }
    }

    #[must_use]
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.body = Some(body.into());
        self
    }

    #[must_use]
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    /// Sets the number on the app's icon: on iOS the badge, and on Android the count launchers
    /// that show one display.
    #[must_use]
    pub fn badge(mut self, count: u32) -> Self {
        self.badge = Some(count);
        self
    }

    /// Adds a value the app receives with the notification. Apple and Firebase keep `aps`, `from`,
    /// `message_type` and keys that start with `google.` or `gcm.` for themselves, so a message
    /// with one of them isn't sent.
    #[must_use]
    pub fn data(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.data.insert(key.into(), value.into());
        self
    }

    /// Drops the push when a phone can't be reached for this long, such as a phone that is off.
    /// `Duration::ZERO` tries once. Firebase accepts at most 28 days.
    #[must_use]
    pub fn ttl(mut self, ttl: Duration) -> Self {
        self.ttl = Some(ttl);
        self
    }

    /// Replaces an earlier push with the same key, such as `score-42`, so a phone that was off gets
    /// only the last one. An iPhone also replaces a notification it already shows. The key holds at
    /// most 64 bytes.
    #[must_use]
    pub fn collapse(mut self, key: impl Into<String>) -> Self {
        self.collapse = Some(key.into());
        self
    }

    /// Sets the Android notification channel. The app must have created a channel with this ID.
    /// iPhones have no channels and ignore it.
    #[must_use]
    pub fn channel(mut self, id: impl Into<String>) -> Self {
        self.channel = Some(id.into());
        self
    }

    /// Plays a sound file that is part of the app. Give the iOS file's name with its extension, such
    /// as `goal.wav`. Android 7 plays the file in `res/raw` with that name and any extension. From
    /// Android 8 on, the notification's channel picks the sound instead.
    #[must_use]
    pub fn sound(mut self, name: impl Into<String>) -> Self {
        self.sound = Some(name.into());
        self
    }

    /// Merges a JSON object over the payload for Apple, for a setting that has no method here, such
    /// as `json!({ "aps": { "interruption-level": "time-sensitive" } })`.
    #[must_use]
    pub fn apns(mut self, payload: Value) -> Self {
        self.apns = Some(payload);
        self
    }

    /// Merges a JSON object over Firebase's `message`, for a setting that has no method here, such
    /// as `json!({ "android": { "priority": "high" } })`.
    #[must_use]
    pub fn fcm(mut self, message: Value) -> Self {
        self.fcm = Some(message);
        self
    }

    /// The values the app receives, with the tap's `url` among them.
    fn values(&self) -> BTreeMap<String, String> {
        let mut values = self.data.clone();
        if let Some(url) = &self.url {
            values.insert("url".into(), url.clone());
        }
        values
    }
}

impl From<&str> for PushMessage {
    fn from(title: &str) -> Self {
        Self::new(title)
    }
}

impl From<String> for PushMessage {
    fn from(title: String) -> Self {
        Self::new(title)
    }
}

/// The push credentials, read from `.env`.
#[derive(Clone, Section)]
#[non_exhaustive]
pub struct PushSettings {
    /// The Firebase service account's JSON key: a path, or the JSON itself.
    #[env("FIREBASE_CREDENTIALS")]
    pub firebase_credentials: Option<String>,
    /// Apple's `.p8` push key: a path, or the key itself.
    #[env("APNS_KEY")]
    pub apns_key: Option<String>,
    #[env("APNS_KEY_ID")]
    pub apns_key_id: Option<String>,
    /// Defaults to `ios.team_id` in `lairport.toml`.
    #[env("APNS_TEAM_ID")]
    pub apns_team_id: Option<String>,
    /// Defaults to `app.id` in `lairport.toml`.
    #[env("APNS_TOPIC")]
    pub apns_topic: Option<String>,
    /// Which of Apple's push environments to try first: `true` for App Store and TestFlight
    /// builds, `false` for development builds. A token that belongs to the other one is sent
    /// there, with a warning in the log.
    #[env("APNS_PRODUCTION", default = false)]
    pub apns_production: bool,
}

/// Hides the two keys, so a logged configuration doesn't hold them.
impl fmt::Debug for PushSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let redacted = |key: &Option<String>| key.as_ref().map(|_| format_args!("[redacted]"));
        f.debug_struct("PushSettings")
            .field("firebase_credentials", &redacted(&self.firebase_credentials))
            .field("apns_key", &redacted(&self.apns_key))
            .field("apns_key_id", &self.apns_key_id)
            .field("apns_team_id", &self.apns_team_id)
            .field("apns_topic", &self.apns_topic)
            .field("apns_production", &self.apns_production)
            .finish()
    }
}

/// Reads the settings from `.env`, with the APNs team and topic from `lairport.toml`.
pub(crate) fn configure(config: &mut Config, env: &Env, manifest: Option<&lairport_config::Config>) {
    config.discover(env!("CARGO_CRATE_NAME"), env);
    let Some(manifest) = manifest else { return };
    let settings = config.section_mut::<PushSettings>();
    settings.apns_topic.get_or_insert_with(|| manifest.app.id.clone());
    if settings.apns_team_id.is_none() {
        settings.apns_team_id.clone_from(&manifest.ios.team_id);
    }
}

#[notification::channel(name = "push")]
impl Push {
    async fn send(devices: Vec<Device>, message: PushMessage) -> laravel::Result<()> {
        let settings = laravel::config().section::<PushSettings>().clone();
        let phones = devices.len();
        let waiting = not_served(devices, &message).await;
        let mut served = waiting.len() < phones;

        let mut problems = Problems::default();
        let firebase = if waiting.iter().any(|device| device.platform == Platform::Android) {
            problems.signed_in(Firebase::sign_in(&settings).await)
        } else {
            None
        };
        let apple = if waiting.iter().any(|device| device.platform == Platform::Ios && is_apns_token(&device.token)) {
            problems.signed_in(Apple::sign_in(&settings))
        } else {
            None
        };

        let sends = waiting.into_iter().map(|device| async {
            let sent = deliver(firebase.as_ref(), apple.as_ref(), &device, &message).await;
            (device, sent)
        });
        let sent: Vec<_> = stream::iter(sends).buffered(SENDS_AT_ONCE).collect().await;

        // One device's failure doesn't keep the others from their push; it is returned after.
        for (device, sent) in sent {
            match sent {
                None => {}
                Some(Ok(())) => served = true,
                // The app was uninstalled, or the token replaced.
                Some(Err(SendError::BadToken)) => forget(device).await,
                Some(Err(SendError::Provider(error))) if gone(&error) => forget(device).await,
                Some(Err(SendError::Provider(error))) => problems.failures.push(error.into()),
                Some(Err(SendError::Environment(error))) => problems.failures.push(error),
            }
        }
        problems.settle(served)
    }

    fn check(message: &PushMessage) -> laravel::Result<()> {
        if message.title.trim().is_empty() {
            return Err(laravel::Error::msg("a push notification needs a title"));
        }
        if let Some(key) = message.data.keys().find(|key| is_reserved(key)) {
            return Err(laravel::Error::msg(format!(
                "the push notification's data key `{key}` is reserved by Apple or Firebase; use another name"
            )));
        }
        if let Some(key) = message.collapse.as_ref().filter(|key| key.len() > COLLAPSE_KEY_LIMIT) {
            return Err(laravel::Error::msg(format!(
                "the push notification's collapse key `{key}` is {} bytes; Apple accepts at most {COLLAPSE_KEY_LIMIT}",
                key.len()
            )));
        }
        for (method, changes) in [("apns", &message.apns), ("fcm", &message.fcm)] {
            if changes.as_ref().is_some_and(|changes| !changes.is_object()) {
                return Err(laravel::Error::msg(format!(
                    "the push notification's `{method}` value must be a JSON object, such as `json!({{ .. }})`"
                )));
            }
        }
        for (provider, payload) in [("Apple", apns_payload(message)), ("Firebase", fcm_message(message))] {
            let size = payload.to_string().len();
            if size > PAYLOAD_LIMIT {
                return Err(laravel::Error::msg(format!(
                    "the push notification for {provider} is {size} bytes; phones accept at most {PAYLOAD_LIMIT}"
                )));
            }
        }
        Ok(())
    }
}

/// Whether Apple or Firebase keeps this data key for itself.
fn is_reserved(key: &str) -> bool {
    matches!(key, "aps" | "from" | "message_type") || key.starts_with("google.") || key.starts_with("gcm.")
}

/// The body of a push for Apple.
fn apns_payload(message: &PushMessage) -> Value {
    let mut alert = json!({ "title": message.title });
    if let Some(body) = &message.body {
        alert["body"] = json!(body);
    }
    let sound = message.sound.as_deref().unwrap_or("default");
    let mut payload = json!({ "aps": { "alert": alert, "sound": sound } });
    if let Some(count) = message.badge {
        payload["aps"]["badge"] = json!(count);
    }
    for (key, value) in message.values() {
        payload[key] = json!(value);
    }
    if let Some(changes) = &message.apns {
        merge(&mut payload, changes);
    }
    payload
}

/// Firebase's `message`, without the token of the phone it goes to.
fn fcm_message(message: &PushMessage) -> Value {
    let mut fcm = json!({ "notification": { "title": message.title }, "data": message.values() });
    if let Some(body) = &message.body {
        fcm["notification"]["body"] = json!(body);
    }
    if let Some(count) = message.badge {
        fcm["android"]["notification"]["notification_count"] = json!(count);
    }
    if let Some(ttl) = message.ttl {
        fcm["android"]["ttl"] = json!(format!("{}s", ttl.as_secs()));
    }
    if let Some(key) = &message.collapse {
        fcm["android"]["collapse_key"] = json!(key);
    }
    if let Some(id) = &message.channel {
        fcm["android"]["notification"]["channel_id"] = json!(id);
    }
    if let Some(name) = &message.sound {
        // Firebase looks for a resource in `res/raw`, and those are named without the extension.
        let resource = name.rsplit_once('.').map_or(name.as_str(), |(resource, _)| resource);
        fcm["android"]["notification"]["sound"] = json!(resource);
    }
    if let Some(changes) = &message.fcm {
        merge(&mut fcm, changes);
    }
    fcm
}

/// Writes `changes` over `payload`, object by object.
fn merge(payload: &mut Value, changes: &Value) {
    match (payload, changes) {
        (Value::Object(payload), Value::Object(changes)) => {
            for (key, change) in changes {
                merge(payload.entry(key).or_insert(Value::Null), change);
            }
        }
        (payload, change) => *payload = change.clone(),
    }
}

/// Sends the push to one device, and remembers that it arrived. `None` when its platform isn't
/// signed in.
async fn deliver(
    firebase: Option<&Firebase>,
    apple: Option<&Apple>,
    device: &Device,
    message: &PushMessage,
) -> Option<Result<(), SendError>> {
    let sent = match device.platform {
        Platform::Android => firebase?.send(&device.token, message).await,
        // An APNs token is hex. Anything else would change the request's path, so it is
        // never sent and the device is forgotten, as both of Apple's hosts would refuse it.
        Platform::Ios if !is_apns_token(&device.token) => Err(SendError::BadToken),
        Platform::Ios => apple?.send(&device.token, message).await,
        // The desktop app has no push, so a desktop device is never sent one.
        Platform::Macos | Platform::Windows | Platform::Linux => Err(SendError::BadToken),
    };
    if sent.is_ok() {
        remember_served(device, message).await;
    }
    Some(sent)
}

/// Tells the application that a device is gone.
async fn forget(device: Device) {
    if let Err(error) = (DeviceGone { device }).dispatch().await {
        laravel::report(error);
    }
}

/// Where the cache remembers that a device got a message. `None` for a message without an ID.
fn served_key(device: &Device, message: &PushMessage) -> Option<String> {
    if message.id.is_empty() {
        return None;
    }
    let token: String = Sha256::digest(&device.token).iter().map(|byte| format!("{byte:02x}")).collect();
    Some(format!("lairport:push:{}:{token}", message.id))
}

/// The devices no earlier try reached. A cache that can't be read, or doesn't answer in time,
/// doesn't stop the push.
async fn not_served(devices: Vec<Device>, message: &PushMessage) -> Vec<Device> {
    let Some(keys) = devices.iter().map(|device| served_key(device, message)).collect::<Option<Vec<_>>>() else {
        return devices;
    };
    let Ok(Ok(served)) = task::timeout(CACHE_TIME_LIMIT, cache::many::<bool>(keys)).await else {
        return devices;
    };
    devices.into_iter().zip(served).filter(|(_, served)| served.is_none()).map(|(device, _)| device).collect()
}

async fn remember_served(device: &Device, message: &PushMessage) {
    if let Some(key) = served_key(device, message) {
        // The phone has its push, so a cache that is down is no reason to fail the send.
        let _ = task::timeout(CACHE_TIME_LIMIT, cache::put(&key, true, 1.hour())).await;
    }
}

/// What went wrong in a send.
#[derive(Default)]
struct Problems {
    /// Platforms without usable credentials, whose phones were skipped.
    setup: Vec<laravel::Error>,
    failures: Vec<laravel::Error>,
}

impl Problems {
    /// The signed-in provider, or `None` after noting why there is none.
    fn signed_in<T>(&mut self, provider: Result<T, SignInError>) -> Option<T> {
        match provider {
            Ok(provider) => return Some(provider),
            Err(SignInError::Setup(message)) => self.setup.push(laravel::Error::msg(message)),
            Err(SignInError::Failed(error)) => self.failures.push(error),
        }
        None
    }

    /// The send's result. The queue ends a job for good when the error is permanent, so a failure
    /// that another try can fix comes first. Missing credentials are the result only when no phone
    /// could be sent to. Every other problem is reported, once for all the phones that had it.
    fn settle(mut self, served: bool) -> laravel::Result<()> {
        let retryable = self.failures.iter().position(|error| !is_permanent(error)).unwrap_or(0);
        let result = if !self.failures.is_empty() {
            Err(self.failures.swap_remove(retryable).context("couldn't send the push notification"))
        } else if !served && !self.setup.is_empty() {
            Err(self.setup.remove(0))
        } else {
            Ok(())
        };
        let failures = self.failures.into_iter().map(|error| error.context("couldn't send the push notification"));
        let mut known: Vec<_> = result.as_ref().err().map(|error| format!("{error:#}")).into_iter().collect();
        for error in self.setup.into_iter().chain(failures) {
            let problem = format!("{error:#}");
            if !known.contains(&problem) {
                known.push(problem);
                laravel::report(error);
            }
        }
        result
    }
}

/// Whether the provider refused the push for good, by the rule `laravel-rust`'s queue uses.
fn is_permanent(error: &laravel::Error) -> bool {
    error.chain().any(|source| {
        source.downcast_ref::<client::Error>().and_then(client::Error::response).is_some_and(|response| {
            let status = response.status().as_u16();
            (400..500).contains(&status) && !matches!(status, 408 | 409 | 429)
        })
    })
}

static CLIENT: LazyLock<Client> = LazyLock::new(|| {
    Client::new().configure_transport(|transport| {
        transport.redirect(reqwest::redirect::Policy::none()).retry(reqwest::retry::never())
    })
});

/// Bearer tokens by credential, with the second they expire, so each send doesn't sign in again.
static TOKENS: LazyLock<Mutex<HashMap<String, (String, u64)>>> = LazyLock::new(Mutex::default);

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn cached(key: &str) -> Option<String> {
    let tokens = TOKENS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    tokens.get(key).filter(|(_, expires)| *expires > now() + 60).map(|(token, _)| token.clone())
}

fn remember(key: String, token: &str, lifetime: u64) {
    let mut tokens = TOKENS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    tokens.insert(key, (token.to_owned(), now() + lifetime));
}

/// A credential's contents: the value itself, or the file it names, relative to the application. The
/// error repeats the value only when it is a file's name, because it may be a key in a wrong format.
fn contents(value: &str, name: &str, looks_inline: impl Fn(&str) -> bool) -> Result<String, String> {
    if looks_inline(value) {
        return Ok(value.to_owned());
    }
    let path = laravel::config().app.base_path.join(value);
    std::fs::read_to_string(&path).map_err(|error| {
        if value.ends_with(".json") || value.ends_with(".p8") {
            format!("`{name}` names {}, which can't be read: {error}", path.display())
        } else {
            format!("`{name}` is neither the key file's contents nor the path of a file that can be read: {error}")
        }
    })
}

/// Whether the provider said the device no longer exists.
fn gone(error: &client::Error) -> bool {
    error.response().is_some_and(|response| {
        let status = response.status().as_u16();
        let reason = response.json::<Value>().unwrap_or_default();
        status == 410
            || reason["error"]["status"] == "UNREGISTERED"
            // Firebase answers a token it has never heard of, or has forgotten, with NOT_FOUND.
            || reason["error"]["status"] == "NOT_FOUND"
            || reason["reason"] == "Unregistered"
    })
}

/// Whether Apple refused the push for `reason`.
fn refused_for(error: &client::Error, reason: &str) -> bool {
    error.response().is_some_and(|response| response.json::<Value>().unwrap_or_default()["reason"] == reason)
}

#[derive(Deserialize)]
struct ServiceAccount {
    project_id: String,
    client_email: String,
    private_key: String,
}

/// Firebase, signed in to send to Android phones.
struct Firebase {
    project_id: String,
    bearer: String,
}

impl Firebase {
    async fn sign_in(settings: &PushSettings) -> Result<Self, SignInError> {
        let credentials = settings
            .firebase_credentials
            .as_deref()
            .ok_or("Android push needs `FIREBASE_CREDENTIALS`, the Firebase service account's JSON key")?;
        let account: ServiceAccount = serde_json::from_str(&contents(credentials, "FIREBASE_CREDENTIALS", |value| {
            value.trim_start().starts_with('{')
        })?)
        .map_err(|error| format!("`FIREBASE_CREDENTIALS` isn't a service account's JSON key: {error}"))?;
        let bearer = google_token(&account).await?;
        Ok(Self { project_id: account.project_id, bearer })
    }

    async fn send(&self, token: &str, message: &PushMessage) -> Result<(), SendError> {
        let mut fcm = fcm_message(message);
        fcm["token"] = json!(token);
        CLIENT
            .post(format!("https://fcm.googleapis.com/v1/projects/{}/messages:send", self.project_id))
            .token(&self.bearer)
            .json(json!({ "message": fcm }))
            .timeout(TIME_LIMIT)
            .ensure_successful()
            .send()
            .await?;
        Ok(())
    }
}

async fn google_token(account: &ServiceAccount) -> Result<String, SignInError> {
    if let Some(token) = cached(&account.client_email) {
        return Ok(token);
    }
    let issued = now();
    let claims = json!({
        "iss": account.client_email,
        "scope": "https://www.googleapis.com/auth/firebase.messaging",
        "aud": GOOGLE_TOKEN_URL,
        "iat": issued,
        "exp": issued + 3600,
    });
    let key = jsonwebtoken::EncodingKey::from_rsa_pem(account.private_key.as_bytes())
        .map_err(|error| format!("the Firebase service account's private_key isn't usable: {error}"))?;
    let assertion = jsonwebtoken::encode(&jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256), &claims, &key)
        .map_err(|error| format!("couldn't sign in to Firebase: {error}"))?;
    let failed = |error: laravel::Error| SignInError::Failed(error.context("couldn't sign in to Firebase"));
    let response = CLIENT
        .post(GOOGLE_TOKEN_URL)
        .form([("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"), ("assertion", assertion.as_str())])
        .timeout(TIME_LIMIT)
        .ensure_successful()
        .send()
        .await
        .map_err(|error| failed(error.into()))?;
    let answer: Value = response
        .json()
        .map_err(|error| failed(laravel::Error::msg(format!("Google's sign-in answer isn't JSON: {error}"))))?;
    let token = answer["access_token"]
        .as_str()
        .ok_or_else(|| failed(laravel::Error::msg("Google's sign-in answer has no access token")))?;
    remember(account.client_email.clone(), token, answer["expires_in"].as_u64().unwrap_or(3600));
    Ok(token.to_owned())
}

/// Apple's push service, signed in to send to iPhones.
struct Apple {
    bearer: String,
    topic: String,
    production: bool,
}

impl Apple {
    fn sign_in(settings: &PushSettings) -> Result<Self, SignInError> {
        let missing = |name: &str| format!("iPhone push needs {name}");
        let key = settings.apns_key.as_deref().ok_or_else(|| missing("`APNS_KEY`"))?;
        let key_id = settings.apns_key_id.as_deref().ok_or_else(|| missing("`APNS_KEY_ID`"))?;
        let team_id = settings
            .apns_team_id
            .as_deref()
            .ok_or_else(|| missing("`APNS_TEAM_ID`, or `ios.team_id` in `lairport.toml`"))?;
        let topic =
            settings.apns_topic.clone().ok_or_else(|| missing("`APNS_TOPIC`, or `app.id` in `lairport.toml`"))?;
        // A one-line key in `.env` writes its line breaks as `\n`.
        let key = contents(key, "APNS_KEY", |value| value.contains("-----BEGIN"))?.replace("\\n", "\n");
        Ok(Self { bearer: apple_token(&key, key_id, team_id)?, topic, production: settings.apns_production })
    }

    /// Sends to the environment `APNS_PRODUCTION` picks, and once to the other when Apple doesn't
    /// know the token there: Apple gives a token of the other environment and a wrong one the same
    /// answer.
    async fn send(&self, token: &str, message: &PushMessage) -> Result<(), SendError> {
        static MISMATCH: Once = Once::new();

        let (picked, other) = if self.production {
            (APNS_PRODUCTION_URL, APNS_DEVELOPMENT_URL)
        } else {
            (APNS_DEVELOPMENT_URL, APNS_PRODUCTION_URL)
        };
        match self.request(picked, token, message).send().await {
            Ok(_) => return Ok(()),
            Err(error) if refused_for(&error, "BadDeviceToken") => {}
            Err(error) if refused_for(&error, "BadEnvironmentKeyIdInToken") => {
                return Err(SendError::Environment(laravel::Error::from(error).context(
                    "`APNS_KEY` doesn't work in the environment `APNS_PRODUCTION` picks. Use a key for both of Apple's \
                     push environments, or change `APNS_PRODUCTION` to match the key",
                )));
            }
            Err(error) => return Err(error.into()),
        }
        match self.request(other, token, message).send().await {
            Ok(_) => {
                MISMATCH.call_once(|| {
                    tracing::warn!(
                        "an iPhone's token belongs to Apple's other push environment. Set `APNS_PRODUCTION=true` for \
                         App Store and TestFlight builds, or remove it for development builds."
                    );
                });
                Ok(())
            }
            Err(error) if gone(&error) || refused_for(&error, "BadDeviceToken") => Err(SendError::BadToken),
            Err(error) => Err(SendError::Environment(laravel::Error::from(error).context(
                "Apple refused the token in the environment `APNS_PRODUCTION` picks, and the other one could not be \
                 checked",
            ))),
        }
    }

    /// The push to one device, for one of Apple's hosts.
    fn request(&self, host: &str, token: &str, message: &PushMessage) -> PendingRequest {
        let mut request = CLIENT
            .post(format!("{host}/3/device/{token}"))
            .header("authorization", format!("bearer {}", self.bearer))
            .header("apns-topic", &self.topic)
            .header("apns-push-type", "alert")
            .json(apns_payload(message))
            .timeout(TIME_LIMIT)
            .ensure_successful();
        if let Some(ttl) = message.ttl {
            // Apple reads 0 as "try once", and any other number as the second the push expires.
            let expires = if ttl.is_zero() { 0 } else { now().saturating_add(ttl.as_secs()) };
            request = request.header("apns-expiration", expires.to_string());
        }
        if let Some(key) = &message.collapse {
            request = request.header("apns-collapse-id", key);
        }
        request
    }
}

/// Apple's provider token, which Apple asks to be reused for up to an hour.
fn apple_token(key: &str, key_id: &str, team_id: &str) -> Result<String, String> {
    let cache = format!("{team_id}.{key_id}");
    if let Some(token) = cached(&cache) {
        return Ok(token);
    }
    let encoding = jsonwebtoken::EncodingKey::from_ec_pem(key.as_bytes())
        .map_err(|error| format!("`APNS_KEY` isn't a .p8 key from Apple: {error}"))?;
    let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::ES256);
    header.kid = Some(key_id.to_owned());
    let token = jsonwebtoken::encode(&header, &json!({ "iss": team_id, "iat": now() }), &encoding)
        .map_err(|error| format!("couldn't sign the Apple push token: {error}"))?;
    remember(cache, &token, 50 * 60);
    Ok(token)
}

/// Why a platform's phones can't be sent to.
enum SignInError {
    /// The credentials are missing or can't be used. The message names the `.env` key.
    Setup(String),
    /// Google didn't sign in the account.
    Failed(laravel::Error),
}

impl From<String> for SignInError {
    fn from(message: String) -> Self {
        Self::Setup(message)
    }
}

impl From<&str> for SignInError {
    fn from(message: &str) -> Self {
        Self::Setup(message.into())
    }
}

#[derive(Debug)]
enum SendError {
    Provider(client::Error),
    /// The push failed because of Apple's environments, which says nothing about the device.
    Environment(laravel::Error),
    BadToken,
}

/// Whether `token` looks like an APNs device token: 64 or more hex digits.
fn is_apns_token(token: &str) -> bool {
    (64..=200).contains(&token.len()) && token.bytes().all(|byte| byte.is_ascii_hexdigit())
}

impl From<client::Error> for SendError {
    fn from(error: client::Error) -> Self {
        Self::Provider(error)
    }
}

#[cfg(test)]
mod tests {
    use super::{PushSettings, is_apns_token};

    #[test]
    fn debug_hides_the_keys() {
        let mut settings = PushSettings {
            firebase_credentials: Some("firebase-secret".into()),
            apns_key: Some("apple-secret".into()),
            apns_key_id: Some("TEST123456".into()),
            apns_team_id: None,
            apns_topic: Some("com.acme.app".into()),
            apns_production: true,
        };
        assert_eq!(
            format!("{settings:?}"),
            "PushSettings { firebase_credentials: Some([redacted]), apns_key: Some([redacted]), \
             apns_key_id: Some(\"TEST123456\"), apns_team_id: None, apns_topic: Some(\"com.acme.app\"), \
             apns_production: true }"
        );

        settings.firebase_credentials = None;
        settings.apns_key = None;
        assert!(format!("{settings:?}").contains("firebase_credentials: None, apns_key: None"));
    }

    #[test]
    fn only_hex_apns_tokens_reach_the_request_path() {
        assert!(is_apns_token(&"a1".repeat(32)));
        assert!(is_apns_token(&"A1".repeat(50)));
        assert!(!is_apns_token(&format!("{}/../3/device", "a1".repeat(32))));
        assert!(!is_apns_token(&"a1".repeat(31)), "too short to be a device token");
        assert!(!is_apns_token(&format!("{}?x=1", "a1".repeat(32))));
    }
}
