//! `lairport submit`: uploads the latest release build to TestFlight or a Google Play track,
//! from this machine.

use std::path::{Path, PathBuf};
use std::process::ExitStatus;

use lairport_config::Config;
use miette::{Report, Result, miette};
use yaml_rust2::{Yaml, YamlLoader};

use crate::app_store::{ApiKey, AppStore};
use crate::artifact::{self, BuildRecord, Ipa};
use crate::commands::credentials::profile_flag;
use crate::commands::profiles::confirm_production;
use crate::commands::upgrade::{repository_root, workflows};
use crate::play::{Play, Release, ServiceAccount};
use crate::process::Process;
use crate::project::{PRODUCTION, Project, cannot_read, cannot_write, local_url};
use crate::{Platform, SubmitArgs, signals, ui};

/// release.play_track from lairport.toml, such as internal.
pub(crate) fn play_track(config: &Config) -> String {
    serde_json::to_value(config.release.play_track)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_else(|| "internal".into())
}

/// Where `submit android` finds the Play service account's JSON key, unless
/// `GOOGLE_APPLICATION_CREDENTIALS` names another file.
pub const PLAY_KEY_FILE: &str = ".lairport/google-play.json";

pub fn run(cwd: &Path, args: SubmitArgs) -> Result<u8> {
    let project = Project::find(cwd)?;
    if args.release.is_set() && args.platform != Platform::Android {
        return Err(miette!(
            code = "submit::release_android_only",
            help = "set what's new and phased release for the version in App Store Connect",
            "--rollout, --notes, and --notes-file go with Google Play releases"
        ));
    }
    if args.no_wait && args.platform == Platform::Android {
        return Err(miette!(
            code = "submit::no_wait_ios_only",
            help = "drop --no-wait; `submit android` has no TestFlight groups to wait for",
            "--no-wait goes with `submit ios`"
        ));
    }
    let release = args.release.release()?;
    if let Some(number) = args.build {
        if args.platform != Platform::Android {
            return Err(miette!(
                code = "submit::build_android_only",
                help = "build on a Mac with `lairport build ios --release`, then run `lairport submit ios`",
                "--build sends Android cloud builds to Google Play; iOS cloud builds are coming soon"
            ));
        }
        return crate::cloud::submit_build(
            &project,
            number,
            args.to.or(args.track),
            args.profile.as_deref(),
            &release,
            args.force,
            args.dry_run,
        );
    }
    let config = project.config_with(args.profile.as_deref())?;
    let extension = match args.platform {
        Platform::Android => "aab",
        Platform::Ios => "ipa",
        Platform::Desktop => {
            return Err(miette!(
                code = "submit::desktop",
                help = "share the installers `lairport build desktop` writes, such as from your website or GitHub Releases",
                "submit uploads to the App Store and Google Play; desktop apps are not uploaded to a store"
            ));
        }
    };
    let profile = args.profile.as_deref().unwrap_or(PRODUCTION);
    let (build, record) = match &args.path {
        Some(path) => {
            let path = std::path::absolute(path).unwrap_or_else(|_| path.clone());
            if !path.exists() {
                return Err(miette!(
                    code = "submit::no_build",
                    help = "check the path, or leave --path out to send the newest store build",
                    "{} does not exist",
                    path.display()
                ));
            }
            let record = BuildRecord::beside(&path);
            (path, record)
        }
        None => {
            let (path, record) = newest(&project, &config, profile, args.platform, extension)?;
            (path, Some(record))
        }
    };
    let shown = ui::relative(&build, &project.root);
    if let Some(record) = &record {
        check(record, &build, &config, profile, args.platform)?;
    }
    let ipa = match args.platform {
        Platform::Ios => {
            let ipa = artifact::read_ipa(&build)?;
            check_ipa(&ipa, &build, &config, profile)?;
            Some(ipa)
        }
        _ => None,
    };
    let tag = if args.tag { Some(ReleaseTag::plan(&project, record.as_ref())?) } else { None };
    let mut about = vec![format!("app ID {}", config.app.id)];
    if let Some(record) = &record {
        about.push(format!("profile {}", record.profile));
        about.push(format!("server {}", record.server_url));
    }
    match (&ipa, &record) {
        (Some(ipa), _) => about.push(format!("version {} (build {})", ipa.version, ipa.build)),
        (None, Some(record)) => about.push(format!("version {} (build {})", record.version, record.build)),
        (None, None) => {}
    }
    if let Some(commit) = record.as_ref().and_then(|record| record.commit.as_ref()) {
        about.push(format!("commit {commit}"));
    }
    if let Some(record) = &record {
        ui::data("bundle", record);
        warn_about_commit(record, &project.root);
        if !record.store {
            let why = unfit_for_stores(record, &config);
            ui::warn(format!("Build {} {why}. You named it with --path, so submit sends it anyway.", record.build));
        }
    } else {
        ui::warn("Lairport has no record of this file, so it can't tell which server it loads.");
    }

    match args.platform {
        Platform::Android => {
            let track = args.track.clone().unwrap_or_else(|| play_track(&config));
            let key = play_key(&config.app.id, args.profile.as_deref())?;
            let account = ServiceAccount::read(&key)?;
            warn_about_media(&config);
            if args.dry_run {
                let mut steps =
                    vec![format!("upload {shown} to the {track} track of {} on Google Play", config.app.id)];
                steps.extend(about);
                steps.extend(release_steps(&release));
                steps.push(format!("signed in as {} from {}", account.client_email, key.display()));
                steps.extend(tag.as_ref().map(ReleaseTag::step));
                ui::plan("lairport submit android would:", &steps);
                return Ok(0);
            }
            about.push(format!("track {track}"));
            about.extend(release_steps(&release));
            ui::info(format!("Submitting {shown}."));
            for line in &about {
                ui::err_line(format_args!("  {line}"));
            }
            if track == PRODUCTION {
                let what = match &record {
                    Some(record) => format!("{} {} (build {})", config.app.name, record.version, record.build),
                    None => shown.clone(),
                };
                if !confirm_release(&what, &release, args.force, &[])? {
                    return Ok(1);
                }
            }
            ui::step(format!("Signing in to Google Play as {}...", account.client_email));
            let play = Play::sign_in(&account)?;
            ui::step(format!("Uploading {shown} to the {track} track..."));
            let upload = play.upload(&config.app.id, &build, &track, &release)?;
            let reach = match release.rollout.filter(|_| upload.status == "inProgress") {
                Some(percent) => format!(", rolling out to {percent}% of users"),
                None => String::new(),
            };
            ui::success(format!(
                "Uploaded {} version code {} to the {track} track on Google Play{reach}.",
                config.app.name, upload.version_code
            ));
            if let Some(tag) = &tag {
                tag.make(&project.root);
            }
            if !upload.sent_for_review {
                ui::warn(
                    "Google Play would not send this change for review on its own. Send it from Play Console \
                     (Publishing overview, then Send changes for review).",
                );
            }
            if upload.status == "draft" {
                ui::warn(
                    "Google Play kept this release as a draft, as it does for some apps never released. Roll this one out in \
                     Play Console (Test and release, then the track), and later uploads go out on their own.",
                );
            }
            Ok(0)
        }
        Platform::Ios => {
            let ipa = ipa.expect("an iOS build is read above");
            let groups = &config.release.testflight_groups;
            for warning in ipa_warnings(&ipa, &build, &config) {
                ui::warn(warning);
            }
            let key = ApiKey::find()?;
            let mut altool = Process::new(
                "altool",
                "xcrun",
                &[
                    "altool",
                    "--upload-app",
                    "--type",
                    "ios",
                    "--file",
                    &build.display().to_string(),
                    "--apiKey",
                    &key.id,
                    "--apiIssuer",
                    &key.issuer,
                ],
                "",
            );
            // altool looks for AuthKey_<id>.p8 in ~/.appstoreconnect/private_keys, or this folder.
            // A key saved under another name is copied, for this upload only, to a private
            // folder under that name.
            let named = format!("AuthKey_{}.p8", key.id);
            let staged = match key.path.file_name().is_some_and(|name| name == named.as_str()) || args.dry_run {
                true => None,
                false => Some(stage_key(&key.path, &named)?),
            };
            if let Some(dir) = staged.as_ref().map(|(dir, _)| dir.as_path()).or_else(|| key.path.parent()) {
                altool.env.push(("API_PRIVATE_KEYS_DIR".into(), dir.display().to_string()));
            }
            if args.dry_run {
                let mut steps = vec![altool.display()];
                steps.extend(about);
                if !groups.is_empty() && !args.no_wait {
                    steps.push(format!("add build {} to {} on TestFlight", ipa.build, groups.join(", ")));
                }
                steps.extend(tag.as_ref().map(ReleaseTag::step));
                ui::plan("lairport submit ios would:", &steps);
                return Ok(0);
            }
            if !cfg!(target_os = "macos") {
                return Err(miette!(
                    code = "submit::needs_macos",
                    help = "run it on the Mac that built the .ipa",
                    "uploading to App Store Connect needs Xcode's altool, which only runs on macOS"
                ));
            }
            ui::info(format!("Submitting {shown}."));
            for line in &about {
                ui::err_line(format_args!("  {line}"));
            }
            // altool can exit 0 when the upload failed, so its output decides (catalog SUB-05).
            let (status, text) = altool.run_captured(&project)?;
            match altool_result(&text, status) {
                Altool::Accepted => {}
                Altool::Rejected(problem) => {
                    return Err(miette!(
                        code = "submit::altool",
                        help = "altool's output above has Apple's full message",
                        "App Store Connect did not accept the upload: {problem}"
                    ));
                }
                Altool::Unknown => {
                    return Err(miette!(
                        code = "submit::altool_unknown",
                        help = "look in App Store Connect under TestFlight before you upload again",
                        "altool did not say whether the upload worked"
                    ));
                }
            }
            drop(staged);
            ui::success(format!(
                "Uploaded {shown} to App Store Connect. It reaches TestFlight once Apple finishes processing it, usually within 30 minutes."
            ));
            if let Some(tag) = &tag {
                tag.make(&project.root);
            }
            if groups.is_empty() {
                return Ok(0);
            }
            if args.no_wait {
                ui::info(format!(
                    "Build {} is not in {} yet. Add it in App Store Connect under TestFlight once Apple finishes \
                     processing it.",
                    ipa.build,
                    groups.join(", ")
                ));
                return Ok(0);
            }
            AppStore::sign_in(&key)
                .and_then(|store| add_to_testflight_groups(&store, &config, &ipa))
                .map_err(|error| groups_failed(&ipa.build, error))?;
            Ok(0)
        }
        Platform::Desktop => unreachable!("desktop is refused above"),
    }
}

/// The Git tag `submit --tag` gives the commit a build is from, which `lairport diff` compares with.
struct ReleaseTag {
    /// `app-v<version>+<build>`.
    name: String,
    commit: String,
    /// Whether the commit has it already, as when the build's other store came first.
    exists: bool,
}

impl ReleaseTag {
    /// Finds everything that would stop the tag, so nothing is uploaded first.
    fn plan(project: &Project, record: Option<&BuildRecord>) -> Result<Self> {
        let cannot_tag = |help: String, problem: String| miette!(code = "submit::cannot_tag", help = help, "{problem}");
        let Some((record, built)) = record.and_then(|record| Some((record, record.commit.as_ref()?))) else {
            return Err(cannot_tag(
                "submit without `--tag`, or tag by hand: `git tag app-v<version>+<build> <commit>`".into(),
                "this build has no recorded commit to tag".into(),
            ));
        };
        if record.dirty {
            return Err(cannot_tag(
                "submit without `--tag`, or commit your changes and build again".into(),
                format!("this build had uncommitted changes, so commit {} is not all of it", short(built)),
            ));
        }
        let name = format!("app-v{}+{}", record.version, record.build);
        let commit_of = |revision: &str| {
            let id = format!("{revision}^{{commit}}");
            let found = crate::cloud::git_output(&project.root, &["rev-parse", "--verify", "--quiet", &id]).ok()?;
            Some(String::from_utf8_lossy(&found).trim().to_owned()).filter(|id| !id.is_empty())
        };
        let Some(commit) = commit_of(built) else {
            return Err(cannot_tag(
                "run `git fetch`, or submit without `--tag`".into(),
                format!("this build is from commit {}, which this checkout doesn't have", short(built)),
            ));
        };
        let tagged = commit_of(&format!("refs/tags/{name}"));
        if let Some(other) = tagged.as_ref().filter(|tagged| **tagged != commit) {
            return Err(cannot_tag(
                format!("submit without `--tag`, or delete the old tag first: `git tag --delete {name}`"),
                format!(
                    "the tag {name} already names another commit, {}, and this build is from {}",
                    short(other),
                    short(&commit)
                ),
            ));
        }
        let root = repository_root(project);
        if let Some((path, _)) = workflows(project).iter().find(|(_, text)| starts_on_tag(text, &name)) {
            return Err(cannot_tag(
                format!(
                    "submit without `--tag`, or push the tag instead: `git tag {name} {commit} && git push origin {name}`"
                ),
                format!(
                    "`{}` starts on `app-v*` tags, so pushing {name} could upload the app again",
                    ui::relative(path, root)
                ),
            ));
        }
        Ok(Self { name, commit, exists: tagged.is_some() })
    }

    /// What a dry run says about it.
    fn step(&self) -> String {
        let Self { name, commit, exists } = self;
        if *exists {
            format!("keep the tag {name} on commit {commit}")
        } else {
            format!("tag commit {commit} as {name}")
        }
    }

    /// Tags the commit. The build is uploaded by now, so a failure is a warning, not a reason to
    /// submit again.
    fn make(&self, root: &Path) {
        let Self { name, commit, exists } = self;
        if *exists {
            return ui::info(format!("The tag {name} already names commit {}.", short(commit)));
        }
        // Neither annotated nor signed, so it is the same tag wherever it is made: the Mac that
        // submits the iOS app and the machine that submits the Android app can both push it.
        match crate::cloud::git_output(root, &["tag", "--no-sign", name, commit]) {
            Ok(_) => {
                ui::success(format!("Tagged commit {} as {name}.", short(commit)));
                ui::next_steps(&[(&format!("git push origin {name}"), "share the tag")]);
            }
            Err(why) => ui::warn(format!(
                "The upload worked, but Git did not make the tag: {why}. Tag it by hand: `git tag {name} {commit}`."
            )),
        }
    }
}

/// Whether pushing `tag` starts this GitHub Actions workflow, by its `on.push.tags` or
/// `on.push.tags-ignore`. As on GitHub, the last pattern that fits decides.
fn starts_on_tag(workflow: &str, tag: &str) -> bool {
    let Ok(documents) = YamlLoader::load_from_str(workflow) else { return false };
    let Some(document) = documents.first() else { return false };
    let push = &document["on"]["push"];
    let fits = |filter: &Yaml| {
        let patterns = filter.as_vec().map_or(std::slice::from_ref(filter), Vec::as_slice);
        patterns.iter().filter_map(Yaml::as_str).fold(false, |fits, pattern| {
            let (fits_here, pattern) = pattern.strip_prefix('!').map_or((true, pattern), |pattern| (false, pattern));
            if matches(pattern, tag) { fits_here } else { fits }
        })
    };
    let ignored = &push["tags-ignore"];
    fits(&push["tags"]) || (!ignored.is_badvalue() && !fits(ignored))
}

/// Whether a GitHub Actions filter pattern fits all of `text`. In it, `?` and `+` say how often the
/// character before them comes, as in a regular expression, and `*` stops at a `/`.
fn matches(pattern: &str, text: &str) -> bool {
    let mut rest = pattern.chars();
    let ends = || text.char_indices().map(|(at, _)| at).chain([text.len()]);
    let one: Box<dyn Fn(char) -> bool> = match rest.next() {
        None => return text.is_empty(),
        Some('*') => {
            return match rest.as_str().strip_prefix('*') {
                Some(rest) => ends().any(|end| matches(rest, &text[end..])),
                None => {
                    ends().take_while(|end| !text[..*end].contains('/')).any(|end| matches(rest.as_str(), &text[end..]))
                }
            };
        }
        Some('[') => {
            let Some((set, after)) = rest.as_str().split_once(']') else { return false };
            rest = after.chars();
            let set: Vec<char> = set.chars().collect();
            Box::new(move |c| {
                set.contains(&c) || set.windows(3).any(|range| range[1] == '-' && (range[0]..=range[2]).contains(&c))
            })
        }
        Some('\\') => {
            let escaped = rest.next();
            Box::new(move |c| Some(c) == escaped)
        }
        Some(literal) => Box::new(move |c| c == literal),
    };
    let (least, most, rest) = match rest.as_str() {
        after if after.starts_with('?') => (0, 1, &after[1..]),
        after if after.starts_with('+') => (1, usize::MAX, &after[1..]),
        after => (1, 1, after),
    };
    let fitting = text.chars().take_while(|c| one(*c)).count().min(most);
    ends().take(fitting + 1).skip(least).any(|end| matches(rest, &text[end..]))
}

/// A commit as people read it.
fn short(sha: &str) -> &str {
    sha.get(..7).unwrap_or(sha)
}

/// Copies the private key to a private folder as `name`. The copy goes when the returned guard is
/// dropped, or when an interrupt ends the command.
fn stage_key(key: &Path, name: &str) -> Result<(PathBuf, signals::Finally)> {
    let folder = tempfile::tempdir().map_err(cannot_write(&std::env::temp_dir()))?;
    let dir = folder.path().to_path_buf();
    let remove = signals::finally(move || drop(folder))?;
    std::fs::copy(key, dir.join(name)).map_err(|error| {
        miette!(
            code = "app_store::no_key_file",
            help = "set APPLE_API_KEY_PATH to the .p8 file App Store Connect downloaded",
            "cannot read the private key at {}: {error}",
            key.display()
        )
    })?;
    Ok((dir, remove))
}

/// The profile's newest store build in `target/lairport/builds`.
fn newest(
    project: &Project,
    config: &Config,
    profile: &str,
    platform: Platform,
    extension: &str,
) -> Result<(PathBuf, BuildRecord)> {
    let mut builds = artifact::builds(project, profile, extension);
    if let Some(at) = builds.iter().position(|(_, record)| record.store) {
        return Ok(builds.swap_remove(at));
    }
    let Some((_, record)) = builds.first() else {
        return Err(miette!(
            code = "submit::no_build",
            help = format!(
                "run `{}` first, or pass --path with the .{extension} to upload",
                build_command(platform, profile)
            ),
            "there is no {profile} store build for {} in {}",
            platform.name(),
            artifact::BUILDS_DIR
        ));
    };
    // A development build never goes to a store, so build with the production server instead.
    let profile = if config.server.connect.is_some() { PRODUCTION } else { profile };
    Err(miette!(
        code = "submit::not_a_store_build",
        help = format!("run `{}`, then submit that build", build_command(platform, profile)),
        "build {} {}",
        record.build,
        unfit_for_stores(record, config)
    ))
}

/// Why no store may get the build, to follow its number.
fn unfit_for_stores(record: &BuildRecord, config: &Config) -> String {
    let url = &record.server_url;
    if config.server.connect.is_some() {
        "is a development build, which picks its server on the phone".into()
    } else if local_url(url) {
        format!("loads {url}, which only this machine or its own network can reach")
    } else if crate::tunnel::is_quick(url) {
        format!("loads {url}, a quick tunnel that stops working when `lairport dev` stops")
    } else if record.platform == Platform::Ios.tauri() {
        "was not built for the App Store".into()
    } else if record.file.ends_with("-unsigned.aab") {
        "is unsigned, so Google Play won't take it".into()
    } else {
        "is a debug build".into()
    }
}

/// The command that makes the profile's store build.
fn build_command(platform: Platform, profile: &str) -> String {
    let command = format!("lairport build {} --release", platform.tauri());
    if profile == PRODUCTION { command } else { format!("{command} --profile {profile}") }
}

/// Stops when the build is another app's or another profile's, or changed since it was built.
fn check(record: &BuildRecord, build: &Path, config: &Config, profile: &str, platform: Platform) -> Result<()> {
    let file = &record.file;
    let problem = if record.app_id != config.app.id {
        format!("{file} was built for `{}`, but this app is `{}`", record.app_id, config.app.id)
    } else if record.profile != profile {
        format!("{file} was built with the `{}` profile, not `{profile}`", record.profile)
    } else if crate::cloud::sha256(build).map_err(cannot_read(build))? != record.sha256 {
        format!("{file} changed after it was built")
    } else {
        return Ok(());
    };
    let again = format!("build again with `{}`", build_command(platform, profile));
    let help =
        if record.profile == profile { again } else { format!("pass `--profile {}`, or {again}", record.profile) };
    Err(miette!(code = "submit::bundle_mismatch", help = help, "{problem}"))
}

/// The oldest iOS SDK App Store Connect takes, since 28 April 2026.
const OLDEST_SDK: u32 = 26;

/// Stops when App Store Connect would refuse the .ipa, or when it is another app's or not for everyone.
fn check_ipa(ipa: &Ipa, build: &Path, config: &Config, profile: &str) -> Result<()> {
    let file = build.file_name().unwrap_or_default().to_string_lossy();
    let command = build_command(Platform::Ios, profile);
    if ipa.app_id != config.app.id {
        return Err(miette!(
            code = "submit::bundle_mismatch",
            help = format!("build again with `{command}`, or pass the `--profile` that has this app ID"),
            "`{file}` was built for `{}`, but this app is `{}`",
            ipa.app_id,
            config.app.id
        ));
    }
    if !ipa.profile.as_ref().is_some_and(|profile| profile.store) {
        return Err(miette!(
            code = "submit::not_a_store_build",
            help = format!("build with `{command}`"),
            "`{file}` is not signed for the App Store"
        ));
    }
    if ipa.sdk.split('.').next().and_then(|major| major.parse().ok()).is_some_and(|major: u32| major < OLDEST_SDK) {
        return Err(miette!(
            code = "submit::old_sdk",
            help = format!("update Xcode, then build again with `{command}`"),
            "`{file}` was built with the iOS {} SDK, and Apple needs iOS {OLDEST_SDK} or later",
            ipa.sdk
        ));
    }
    if !ipa.privacy_manifest {
        return Err(miette!(
            code = "submit::no_privacy_manifest",
            help = format!("run `{command}` again with this version of Lairport"),
            "`{file}` has no privacy manifest, so App Store Connect refuses it"
        ));
    }
    if ipa.arbitrary_loads && !asks_for_arbitrary_loads(config) {
        return Err(miette!(
            code = "submit::insecure_connections",
            help = format!(
                "build with your production profile (`{}`), or remove `NSAllowsArbitraryLoads`",
                build_command(Platform::Ios, PRODUCTION)
            ),
            "`{file}` allows plain http to any server"
        ));
    }
    Ok(())
}

/// Whether lairport.toml lets the app load plain http from any server.
fn asks_for_arbitrary_loads(config: &Config) -> bool {
    let transport = config.ios.info_plist.get("NSAppTransportSecurity");
    config.server.preview || transport.is_some_and(|keys| keys["NSAllowsArbitraryLoads"] == true)
}

/// What an .ipa that App Store Connect takes may still get wrong.
fn ipa_warnings(ipa: &Ipa, build: &Path, config: &Config) -> Vec<String> {
    let file = build.file_name().unwrap_or_default().to_string_lossy();
    let mut warnings = Vec::new();
    if config.push_notifications() && !ipa.profile.as_ref().is_some_and(|profile| profile.push) {
        warnings.push(format!(
            "`{file}` is signed without push notifications, so its iPhones get none. Turn on Push Notifications for \
             `{}` at https://developer.apple.com/account/resources/identifiers, then build again.",
            ipa.app_id
        ));
    }
    if ipa.arbitrary_loads {
        warnings.push(format!(
            "`{file}` allows plain http to any server, as lairport.toml asks. App Review may ask you why."
        ));
    }
    warnings.extend(compliance_warning(ipa).map(str::to_owned));
    warnings
}

/// Warns when the build may not hold the code that is checked out now.
fn warn_about_commit(record: &BuildRecord, root: &Path) {
    let Some(built) = &record.commit else { return };
    if let Some(head) = crate::cloud::commit(root)["sha"].as_str().filter(|head| head != built) {
        ui::warn(format!(
            "This build is from commit {}, and your checkout is at {}. Build again to send the newer code.",
            short(built),
            short(head)
        ));
    }
    if record.dirty {
        return ui::warn(format!("This build had uncommitted changes, so it doesn't match commit {}.", short(built)));
    }
    let status =
        std::process::Command::new("git").args(["status", "--porcelain", "--", "."]).current_dir(root).output();
    if status.is_ok_and(|out| !out.stdout.is_empty()) {
        ui::warn("Your checkout has uncommitted changes, so this build may not match its commit.");
    }
}

/// The rollout and release notes a dry run would send.
pub(crate) fn release_steps(release: &Release) -> Vec<String> {
    let rollout = release.rollout.map(|percent| format!("roll it out to {percent}% of users first"));
    let notes = release.notes.as_ref().map(|notes| format!("with the release notes \"{notes}\""));
    rollout.into_iter().chain(notes).collect()
}

/// What every production release needs where nobody can answer.
pub(crate) const PASS_FORCE: &str = "pass --force to release it without asking";

/// Asks before `what`, such as `Acme 1.4.0 (build 12)`, reaches everyone, or the rollout's percent
/// of users. `about` is shown first, unless the command already has.
pub(crate) fn confirm_release(what: &str, release: &Release, force: bool, about: &[String]) -> Result<bool> {
    match release.rollout {
        Some(percent) => confirm_production(&format!("{what} to {percent}% of users"), PASS_FORCE, force, about),
        None => {
            let help = format!("{PASS_FORCE}. Add `--rollout 10%` to start with fewer people");
            confirm_production(&format!("{what} to everyone"), &help, force, about)
        }
    }
}

/// Waits for Apple to process the uploaded build, then gives it to `release.testflight_groups`.
fn add_to_testflight_groups(store: &AppStore, config: &Config, ipa: &Ipa) -> Result<()> {
    let number = &ipa.build;
    let groups = &config.release.testflight_groups;
    let app = store.app_id(&config.app.id)?.ok_or_else(|| {
        miette!(
            code = "submit::no_app",
            help = "create the app in App Store Connect (Apps, then New App) with this bundle ID",
            "App Store Connect has no app for {}",
            config.app.id
        )
    })?;
    // Checked before waiting, so a misspelled group fails now rather than half an hour later.
    let ids = store.beta_groups(&app, groups)?;
    ui::step(format!(
        "Waiting for Apple to process build {number} before adding it to {}. This usually takes 5 to 30 minutes...",
        groups.join(", ")
    ));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60 * 60);
    let build = loop {
        if let Some(build) = store.processed_build(&app, &ipa.version, number)? {
            break build;
        }
        if std::time::Instant::now() > deadline {
            return Err(miette!(
                code = "submit::still_processing",
                help = "add it to the groups in App Store Connect under TestFlight once it is ready",
                "the upload worked, but App Store Connect did not finish build {number} within an hour"
            ));
        }
        std::thread::sleep(std::time::Duration::from_secs(30));
    };
    store.add_to_groups(&build, &ids)?;
    ui::success(format!("Added build {number} to {} on TestFlight.", groups.join(", ")));
    Ok(())
}

/// What Google Play asks of an app with `media`, whose player is a foreground service. Nothing says
/// whether the form is filled in, so this is shown each time.
pub(crate) const MEDIA_DECLARATION: &str = "Google Play asks you to declare why the app plays media in the background";
pub(crate) const MEDIA_DECLARATION_FIX: &str = "fill in the foreground service permissions form in Play Console under App \
     content, as https://docs.lairport.app/media/#releasing-to-google-play shows";

/// Says so before a build with `media` goes to Google Play.
pub(crate) fn warn_about_media(config: &Config) {
    if config.plugins.media {
        ui::warn(format!("{MEDIA_DECLARATION}: {MEDIA_DECLARATION_FIX}."));
    }
}

/// The warning for an app that leaves Apple's encryption question open. Lairport never answers it, as
/// it is a legal answer that depends on the app.
fn compliance_warning(ipa: &Ipa) -> Option<&'static str> {
    ipa.encryption.is_none().then_some(
        "TestFlight holds each build until you answer Apple's export compliance question in App Store Connect. To \
         answer it in the app, set ITSAppUsesNonExemptEncryption under [ios.info_plist] in lairport.toml, such as \
         `ITSAppUsesNonExemptEncryption = false` when the app only uses exempt encryption, then build again.",
    )
}

/// Says that the upload worked when a step after it fails, so nobody uploads the build again.
fn groups_failed(number: &str, error: Report) -> Report {
    // These already say what became of the build.
    const CLEAR: [&str; 3] = ["submit::missing_compliance", "submit::build_rejected", "submit::still_processing"];
    if error.code().is_some_and(|code| CLEAR.contains(&code.to_string().as_str())) {
        return error;
    }
    let add = "add it in App Store Connect under TestFlight";
    miette!(
        code = "submit::groups_failed",
        help = error.help().map_or_else(|| add.to_owned(), |help| format!("{add}. To fix the cause: {help}")),
        "the upload worked, but build {number} was not added to its TestFlight groups: {error}"
    )
}

/// What altool said about an upload.
#[derive(Debug, PartialEq)]
enum Altool {
    Accepted,
    /// The line that says why, or how altool exited.
    Rejected(String),
    Unknown,
}

/// Reads altool's output, because it has exited 0 after a failed upload. Only a line that says the
/// upload worked counts as accepted.
fn altool_result(output: &str, status: ExitStatus) -> Altool {
    const FAILED: [&str; 4] = ["*** error", "error itms-", "upload failed", "failed to upload"];
    const ACCEPTED: [&str; 3] = ["upload succeeded", "no errors uploading", "delivery uuid:"];
    let line_with = |markers: &[&str]| {
        output.lines().find(|line| markers.iter().any(|marker| line.to_lowercase().contains(marker)))
    };
    if let Some(line) = line_with(&FAILED) {
        Altool::Rejected(line.trim().to_owned())
    } else if !status.success() {
        Altool::Rejected(status.to_string())
    } else if line_with(&ACCEPTED).is_some() {
        Altool::Accepted
    } else {
        Altool::Unknown
    }
}

/// Where an app on its own Play developer account keeps its key: `~/.lairport/google-play/<app.id>.json`.
pub(crate) fn app_play_key_file(app_id: &str) -> String {
    format!(".lairport/google-play/{app_id}.json")
}

/// The service account key: `GOOGLE_APPLICATION_CREDENTIALS`, Google's own variable for it, then
/// this app's own key, then the one every app on this machine shares. `profile` is the one that gives
/// the app its ID, for the command that sets the account up.
pub(crate) fn play_key(app_id: &str, profile: Option<&str>) -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("GOOGLE_APPLICATION_CREDENTIALS").filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    let home = std::env::home_dir().unwrap_or_default();
    for path in [home.join(app_play_key_file(app_id)), home.join(PLAY_KEY_FILE)] {
        if path.exists() {
            return Ok(path);
        }
    }
    Err(miette!(
        code = "submit::no_service_account",
        help = format!(
            "run `lairport credentials android setup{}`, which creates one with the gcloud CLI, saves its key to \
             ~/{PLAY_KEY_FILE}, and shows how to invite it in Play Console. In CI, set \
             GOOGLE_APPLICATION_CREDENTIALS to the key's path instead",
            profile_flag(profile)
        ),
        "Google Play needs a service account to accept uploads"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::artifact::Profile;

    #[test]
    fn a_workflow_starts_on_the_tag_only_through_its_tag_patterns() {
        let starts = |on: &str| starts_on_tag(&format!("name: Release\non:\n  {on}\n"), "app-v1.2.0+42");
        for on in [
            "push: { tags: ['app-v*'] }",
            "push: { tags: 'app-v[0-9]+.*' }",
            "push: { branches: [main], tags: ['v*', '**'] }",
            "push:\n    tags:\n      - app-v*",
            "push: { tags: ['!app-*', 'app-v*'] }",
            "push: { tags: ['app-v*', '!app-v*-rc*'] }",
            "push: { tags: ['app-v[0-9]+.[0-9]+.[0-9]+\\+*'] }",
            "push: { tags: ['apps?-v1.?2*'] }",
            "push: { tags-ignore: ['v*'] }",
            "push: { branches: [main], tags-ignore: 'app-v*-rc*' }",
        ] {
            assert!(starts(on), "{on}");
        }
        for on in [
            "push:",
            "push: { branches: [main] }",
            "push: { tags: ['v*'] }",
            "push: { tags: ['*', '!app-v*'] }",
            "push: { tags: ['app-v*', '!app-v[0-9]*'] }",
            "push: { tags: ['app-v*-rc*'] }",
            "push: { tags: ['app-v[0-9]+.[0-9]+.[0-9]+'] }",
            "push: { tags-ignore: ['v*', 'app-v*'] }",
            "push: { tags-ignore: ['**'] }",
            "push: { branches: [main] } # tags: ['app-v*']",
            "workflow_dispatch:",
        ] {
            assert!(!starts(on), "{on}");
        }
        assert!(!starts_on_tag("on: [push]", "app-v1.2.0+42"));
        assert!(!starts_on_tag("on: [", "app-v1.2.0+42"));
    }

    /// Runs itself again as the command that gets interrupted, since an interrupt ends the process.
    #[cfg(unix)]
    #[test]
    fn an_interrupt_removes_the_copy_of_the_private_key() {
        const KEY: &str = "LAIRPORT_TEST_STAGED_KEY";
        if let Some(key) = std::env::var_os(KEY) {
            let _staged = stage_key(Path::new(&key), "AuthKey_K1.p8").unwrap();
            std::fs::write(Path::new(&key).with_extension("ready"), "").unwrap();
            std::thread::sleep(std::time::Duration::from_secs(60));
            return;
        }
        let root = tempfile::tempdir().unwrap();
        let (key, temp) = (root.path().join("key.p8"), root.path().join("temp"));
        std::fs::write(&key, "private").unwrap();
        std::fs::create_dir(&temp).unwrap();
        let copies = || std::fs::read_dir(&temp).unwrap().count();

        let (dir, staged) = stage_key(&key, "AuthKey_K1.p8").unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("AuthKey_K1.p8")).unwrap(), "private");
        drop(staged);
        assert!(!dir.exists());

        let mut command = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "commands::submit::tests::an_interrupt_removes_the_copy_of_the_private_key"])
            .env(KEY, &key)
            .env("TMPDIR", &temp)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !key.with_extension("ready").exists() {
            assert!(std::time::Instant::now() < deadline, "the key was never copied");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(copies(), 1);
        // SAFETY: the child is not waited for yet, so its ID is its own.
        unsafe { libc::kill(command.id() as i32, libc::SIGTERM) };
        assert_eq!(command.wait().unwrap().code(), Some(130));
        assert_eq!(copies(), 0, "an interrupt left the private key");
    }

    #[test]
    fn altool_output_decides_whether_the_upload_worked() {
        let result = |output| altool_result(output, ExitStatus::default());
        let rejected = "Running altool...\n*** Error: Error uploading 'Acme.ipa'.\n*** Error: ERROR ITMS-90189: \"Redundant Binary Upload.\"\n";
        assert_eq!(result(rejected), Altool::Rejected("*** Error: Error uploading 'Acme.ipa'.".into()));
        assert_eq!(result("UPLOAD FAILED with 1 error.\n"), Altool::Rejected("UPLOAD FAILED with 1 error.".into()));
        assert_eq!(result("UPLOAD SUCCEEDED with no errors\n"), Altool::Accepted);
        assert_eq!(result("Delivery UUID: 1234\n"), Altool::Accepted);
        assert_eq!(result("No errors uploading 'Acme.ipa'\n"), Altool::Accepted);
        assert_eq!(result("Running altool...\n"), Altool::Unknown);
        assert_eq!(result(""), Altool::Unknown);
    }

    #[cfg(unix)]
    #[test]
    fn altool_that_exits_with_an_error_did_not_upload() {
        let failed: ExitStatus = std::os::unix::process::ExitStatusExt::from_raw(1 << 8);
        assert_eq!(altool_result("No errors uploading 'Acme.ipa'\n", failed), Altool::Rejected(failed.to_string()));
    }

    fn config(more: &str) -> Config {
        let app = "[app]\nname = \"Acme\"\nid = \"com.acme.app\"\n[server]\nurl = \"https://acme.com\"\n";
        Config::parse(&format!("{app}{more}"), "lairport.toml").unwrap()
    }

    /// Build 42 of the app, which App Store Connect takes.
    fn ipa() -> Ipa {
        Ipa {
            app_id: "com.acme.app".into(),
            version: "1.2.0".into(),
            build: "42".into(),
            sdk: "26.1".into(),
            privacy_manifest: true,
            encryption: Some(false),
            arbitrary_loads: false,
            profile: Some(Profile { store: true, push: true }),
        }
    }

    #[test]
    fn an_app_without_an_encryption_answer_is_warned() {
        let unanswered = Ipa { encryption: None, ..ipa() };
        assert!(compliance_warning(&unanswered).unwrap().contains("ITSAppUsesNonExemptEncryption = false"));
        for answer in [true, false] {
            assert_eq!(compliance_warning(&Ipa { encryption: Some(answer), ..ipa() }), None);
        }
    }

    #[test]
    fn an_ipa_app_store_connect_would_refuse_stops() {
        let code = |ipa: Ipa, more: &str| {
            let checked = check_ipa(&ipa, Path::new("Acme.ipa"), &config(more), PRODUCTION);
            checked.err().map(|error| error.code().unwrap().to_string())
        };
        assert_eq!(code(ipa(), ""), None);
        for (refused, expected) in [
            (Ipa { app_id: "com.acme.staging".into(), ..ipa() }, "submit::bundle_mismatch"),
            (Ipa { profile: None, ..ipa() }, "submit::not_a_store_build"),
            (Ipa { profile: Some(Profile { store: false, push: true }), ..ipa() }, "submit::not_a_store_build"),
            (Ipa { sdk: "18.5".into(), ..ipa() }, "submit::old_sdk"),
            (Ipa { privacy_manifest: false, ..ipa() }, "submit::no_privacy_manifest"),
            (Ipa { arbitrary_loads: true, ..ipa() }, "submit::insecure_connections"),
        ] {
            assert_eq!(code(refused, "").as_deref(), Some(expected));
        }
    }

    #[test]
    fn plain_http_the_app_asks_for_is_a_warning() {
        let open = Ipa { arbitrary_loads: true, ..ipa() };
        let build = Path::new("Acme.ipa");
        for asks in ["preview = true", "[ios.info_plist.NSAppTransportSecurity]\nNSAllowsArbitraryLoads = true"] {
            let config = config(asks);
            check_ipa(&open, build, &config, PRODUCTION).unwrap();
            let warnings = ipa_warnings(&open, build, &config);
            assert!(matches!(&warnings[..], [one] if one.contains("allows plain http to any server")), "{warnings:?}");
        }
    }

    #[test]
    fn a_profile_without_push_is_a_warning_in_an_app_with_push() {
        let without = Ipa { profile: Some(Profile { store: true, push: false }), ..ipa() };
        let push = config("[plugins]\npush-notifications = true\n[permissions]\nnotifications = true");
        let build = Path::new("Acme.ipa");
        check_ipa(&without, build, &push, PRODUCTION).unwrap();
        assert!(ipa_warnings(&without, build, &push)[0].contains("signed without push notifications"));
        assert_eq!(ipa_warnings(&ipa(), build, &push), [""; 0]);
        assert_eq!(ipa_warnings(&without, build, &config("")), [""; 0]);
    }

    /// Runs the TestFlight step against an App Store Connect whose build has this answer about
    /// encryption, and whose groups answer with `status`. Returns the error, and how often a group
    /// was asked to take the build.
    fn groups_step(encryption: &str, status: usize) -> (Option<Report>, bool) {
        let mut server = mockito::Server::new();
        let mut get = |path: &str, body: String| {
            server.mock("GET", path).match_query(mockito::Matcher::Any).with_body(body).create();
        };
        get("/v1/apps", r#"{"data":[{"id":"app-1","attributes":{"bundleId":"com.acme.app"}}]}"#.into());
        get("/v1/betaGroups", r#"{"data":[{"id":"g-1","attributes":{"name":"Team"}}]}"#.into());
        let build = format!(r#"{{"processingState":"VALID","usesNonExemptEncryption":{encryption}}}"#);
        // Only the .ipa's own version and build find it: lairport.toml has build 7.
        let query = [("filter[version]", "42"), ("filter[preReleaseVersion.version]", "1.2.0")]
            .map(|(key, value)| mockito::Matcher::UrlEncoded(key.into(), value.into()));
        server
            .mock("GET", "/v1/builds")
            .match_query(mockito::Matcher::AllOf(query.into()))
            .with_body(format!(r#"{{"data":[{{"id":"b-42","attributes":{build}}}]}}"#))
            .create();
        let added = server.mock("POST", "/v1/builds/b-42/relationships/betaGroups").with_status(status).create();

        let mut config = config("[release]\ntestflight_groups = [\"Team\"]");
        config.app.build = 7;
        let result = add_to_testflight_groups(&AppStore::at(&server.url()), &config, &ipa());
        (result.err().map(|error| groups_failed("42", error)), added.matched())
    }

    #[test]
    fn app_store_build_without_an_encryption_answer_reaches_no_group() {
        let (error, asked) = groups_step("null", 204);
        let error = error.unwrap();
        assert_eq!(error.code().unwrap().to_string(), "submit::missing_compliance");
        assert!(error.to_string().contains("build 42 waits for an export compliance answer"), "{error}");
        assert!(!asked);

        let (error, asked) = groups_step("false", 204);
        assert!(error.is_none(), "{error:?}");
        assert!(asked);
    }

    #[test]
    fn app_store_groups_that_fail_still_say_the_upload_worked() {
        let (error, asked) = groups_step("true", 409);
        let error = error.unwrap();
        assert_eq!(error.code().unwrap().to_string(), "submit::groups_failed");
        assert!(error.to_string().contains("the upload worked, but build 42 was not added"), "{error}");
        assert!(asked);
    }
}
