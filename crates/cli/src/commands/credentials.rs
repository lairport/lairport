//! `lairport credentials`: creates and checks the keys the stores need, on this machine.

use std::path::{Path, PathBuf};

use lairport_config::Config;
use miette::{Report, Result, miette};

use crate::app_store::{ApiKey, AppStore};
use crate::process::Process;
use crate::project::{PRODUCTION, Project, cannot_remove, cannot_write};
use crate::{AndroidCredentialsCommand, CredentialsCommand, IosCredentialsCommand, signals, ui};

/// The alias of the key inside the upload keystore.
const ALIAS: &str = "upload";

pub fn run(cwd: &Path, command: CredentialsCommand) -> Result<u8> {
    match command {
        CredentialsCommand::Android(AndroidCredentialsCommand::Create { profile, cloud: true, .. }) => {
            crate::cloud::create_android_key(&app(cwd, profile.as_deref())?.1)
        }
        CredentialsCommand::Android(AndroidCredentialsCommand::Create { profile, dry_run, .. }) => {
            create_android(cwd, profile.as_deref(), dry_run)
        }
        CredentialsCommand::Android(AndroidCredentialsCommand::Setup { profile, project, separate, dry_run }) => {
            crate::commands::play_setup::run(cwd, profile.as_deref(), project, separate, dry_run)
        }
        CredentialsCommand::Android(AndroidCredentialsCommand::Push { profile }) => {
            crate::cloud::push_credentials(&app(cwd, profile.as_deref())?.1, profile.as_deref())
        }
        CredentialsCommand::Ios(IosCredentialsCommand::Check { profile }) => check_ios(cwd, profile.as_deref()),
    }
}

/// The project, and the config of the app that `profile` makes, after saying which app that is.
pub(crate) fn app(cwd: &Path, profile: Option<&str>) -> Result<(Project, Config)> {
    let project = Project::find(cwd)?;
    let config = project.config_with(profile)?;
    ui::info(format!("The app ID is {}, from the {} profile.", config.app.id, profile.unwrap_or(PRODUCTION)));
    Ok((project, config))
}

/// ` --profile staging`, to end a command that a message suggests, or nothing without a profile.
pub(crate) fn profile_flag(profile: Option<&str>) -> String {
    profile.map(|name| format!(" --profile {name}")).unwrap_or_default()
}

/// Checks what `submit ios` needs from App Store Connect, without changing anything: the key signs
/// in, app.id is registered to the team, and the app has a record to upload builds to.
fn check_ios(cwd: &Path, profile: Option<&str>) -> Result<u8> {
    let (project, config) = app(cwd, profile)?;
    let id = &config.app.id;
    let key = ApiKey::find()?;

    ui::step(format!("Signing in to App Store Connect with key {}...", key.id));
    let store = AppStore::sign_in(&key)?;
    let bundle = store.bundle_id(id)?;
    ui::success(format!("The key {} works.", key.id));

    let mut failed = 0;
    let team = config.ios.team_id.clone().or_else(|| std::env::var("APPLE_DEVELOPMENT_TEAM").ok());
    match (&bundle, &team) {
        (None, _) => {
            failed += 1;
            ui::error(format!("{id} is not registered in your Apple developer account."));
            hint(
                "register it at https://developer.apple.com/account/resources/identifiers/add/bundleId as an explicit App ID",
            );
        }
        (Some(bundle), Some(team)) if &bundle.team != team => {
            failed += 1;
            ui::error(format!(
                "{id} belongs to team {}, but ios.team_id in {} is {team}.",
                bundle.team,
                project.config_file()
            ));
            hint(&format!("set team_id = \"{}\" under [ios] in {}", bundle.team, project.config_file()));
        }
        (Some(bundle), _) => {
            ui::success(format!("{id} is registered to team {}.", bundle.team));
            if team.is_none() {
                ui::warn(format!(
                    "ios.team_id is not set, so device and release builds cannot be signed. Add team_id = \"{}\" under [ios] in {}.",
                    bundle.team,
                    project.config_file()
                ));
            }
        }
    }

    match store.app_name(id)? {
        Some(name) => {
            ui::success(format!("App Store Connect has the app {name}, so TestFlight builds have somewhere to go."))
        }
        None => {
            failed += 1;
            ui::error(format!("App Store Connect has no app for {id}."));
            hint(
                "create it at https://appstoreconnect.apple.com/apps (New App) with this bundle ID; the API cannot create apps",
            );
        }
    }

    if failed > 0 {
        return Ok(1);
    }
    let flag = profile_flag(profile);
    ui::next_steps(&[
        (&format!("lairport build ios --release{flag}"), "build a signed .ipa on a Mac"),
        (&format!("lairport submit ios{flag}"), "upload it to TestFlight"),
    ]);
    Ok(0)
}

fn hint(fix: &str) {
    ui::err_line(format_args!("  {}", ui::dim(fix)));
}

/// Creates the Android upload key that release builds are signed with: a keystore and the
/// properties file the Gradle block `sync` writes reads, both outside the repository.
fn create_android(cwd: &Path, profile: Option<&str>, dry_run: bool) -> Result<u8> {
    let (project, config) = app(cwd, profile)?;
    let flag = profile_flag(profile);
    let home = home()?;
    let properties = home.join(config.android_key_file());
    let keystore = properties.with_extension("jks");
    let shown = |path: &Path| match path.strip_prefix(&home) {
        Ok(path) => format!("~/{}", path.display()),
        Err(_) => path.display().to_string(),
    };

    // Release builds sign with the keystore that storeFile names, which can be anywhere.
    let store = std::fs::read_to_string(&properties)
        .ok()
        .and_then(|text| lairport_config::parse_properties(&text).into_iter().rfind(|(key, _)| key == "storeFile"))
        // Gradle reads a relative path from the app module.
        .map_or_else(|| keystore.clone(), |(_, file)| project.path("apps/native/gen/android/app").join(file));

    // Google Play pins the first upload key it sees; a new one needs a reset through Play support.
    match (store.exists(), properties.exists()) {
        (true, true) => {
            return Err(miette!(
                code = "credentials::exists",
                help = format!(
                    "keep using it: `lairport build android --release{flag}` signs with it. To replace a key Google \
                     Play has never seen, move {} and {} somewhere safe first",
                    shown(&properties),
                    shown(&store)
                ),
                "{} already has an upload key at {}",
                config.app.id,
                shown(&store)
            ));
        }
        (true, false) => return Err(incomplete(&config.app.id, &shown(&keystore), &shown(&properties), "", &flag)),
        (false, true) => {
            let moved = ", set storeFile to where the key is now";
            return Err(incomplete(&config.app.id, &shown(&properties), &shown(&store), moved, &flag));
        }
        (false, false) => {}
    }

    // Made under another name, so the key exists only once it is whole and its password is saved.
    let unfinished = keystore.with_extension("jks.tmp");
    let keytool = crate::android::keytool();
    let name = config.app.name.replace(['\\', ',', '"', '=', '+', '<', '>', ';', '#'], " ");
    let process = Process::new(
        "keytool",
        &keytool.display().to_string(),
        &[
            "-genkeypair",
            "-noprompt",
            "-keystore",
            &unfinished.display().to_string(),
            "-storetype",
            "PKCS12",
            "-alias",
            ALIAS,
            "-keyalg",
            "RSA",
            "-keysize",
            "2048",
            "-validity",
            "10000",
            "-dname",
            &format!("CN={name}"),
            // From the environment, so the password never appears in the process list.
            "-storepass:env",
            "LAIRPORT_KEYSTORE_PASSWORD",
            "-keypass:env",
            "LAIRPORT_KEYSTORE_PASSWORD",
        ],
        "",
    );

    if dry_run {
        let steps = [
            format!("write {} with a new random password", shown(&properties)),
            process.display(),
            format!("rename {} to {}", shown(&unfinished), shown(&keystore)),
        ];
        ui::plan("lairport credentials android create would:", &steps);
        return Ok(0);
    }

    let password = password()?;
    let dir = properties.parent().expect("the key file is inside a directory");
    std::fs::create_dir_all(dir).map_err(cannot_write(dir))?;
    restrict(dir, 0o700)?;
    // A failure or an interrupt before the rename leaves neither file. Never removes a finished key.
    let undo = signals::on_exit({
        let (keystore, properties, unfinished) = (keystore.clone(), properties.clone(), unfinished.clone());
        move || {
            if !keystore.exists() {
                std::fs::remove_file(unfinished).ok();
                std::fs::remove_file(properties).ok();
            }
        }
    })?;
    let create = || -> Result<()> {
        // One left by a run that was killed: keytool would try to open it with the new password.
        if unfinished.exists() {
            std::fs::remove_file(&unfinished).map_err(cannot_remove(&unfinished))?;
        }
        let contents = format!(
            "# The Android upload key for {id}, created by `lairport credentials android create{flag}`.\n\
             # Back up this file and {keystore}: Google Play needs the same key for every update.\n\
             storeFile={store}\nstorePassword={password}\nkeyAlias={ALIAS}\nkeyPassword={password}\n",
            id = config.app.id,
            keystore = keystore.file_name().expect("named").to_string_lossy(),
            // Properties files treat `\` as an escape, as in a Windows path.
            store = keystore.display().to_string().replace('\\', "\\\\"),
        );
        // Created readable only by you, so the password is never readable by others, even briefly.
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options
            .open(&properties)
            .and_then(|mut file| std::io::Write::write_all(&mut file, contents.as_bytes()))
            .map_err(cannot_write(&properties))?;
        restrict(&properties, 0o600)?;
        // Not through `Process::run`, which shows the command with its environment.
        ui::step(format!("Running {}...", ui::cyan(process.display())));
        let output = process.command(&project).env("LAIRPORT_KEYSTORE_PASSWORD", &password).output().map_err(
            |error| match error.kind() {
                std::io::ErrorKind::NotFound => miette!(
                    code = "credentials::no_keytool",
                    help = "install JDK 17, such as the one bundled with Android Studio, and set JAVA_HOME",
                    "keytool, which creates the key, is not installed"
                ),
                _ => miette!(
                    code = "credentials::no_keytool",
                    help = "install a JDK, such as the one Android Studio ships; `lairport doctor android` checks it",
                    "cannot run keytool: {error}"
                ),
            },
        )?;
        if !output.status.success() {
            ui::err_line(String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).trim_end());
            return Err(miette!(
                code = "credentials::keytool_failed",
                help = "the output above shows why",
                "keytool could not create the upload key ({})",
                output.status
            ));
        }
        restrict(&unfinished, 0o600)?;
        let _whole = signals::hold();
        std::fs::rename(&unfinished, &keystore).map_err(cannot_write(&keystore))
    };
    if let Err(error) = create() {
        undo.run();
        return Err(error);
    }

    ui::data("keystore", keystore.display().to_string());
    ui::data("password_file", properties.display().to_string());
    ui::success(format!("Created the upload key for {} in {}.", config.app.id, shown(&keystore)));
    ui::success(format!("Saved its password in {}, readable only by you.", shown(&properties)));
    ui::warn(format!(
        "Back up both files somewhere safe. Google Play needs this key for every update of {}, and replacing a lost one takes a request to Play support.",
        config.app.name
    ));
    ui::next_steps(&[
        (&format!("lairport build android --release{flag}"), "build a signed AAB for Google Play on this machine"),
        (&format!("lairport credentials android push{flag}"), "or send the key to Lairport Cloud, for cloud builds"),
    ]);
    Ok(0)
}

/// The error for an upload key with only one of its two files. `or` is one more way to fix it, and
/// `flag` is the profile's.
fn incomplete(app: &str, found: &str, missing: &str, or: &str, flag: &str) -> Report {
    miette!(
        code = "credentials::incomplete",
        help = format!(
            "restore {missing} from a backup{or}, or move {found} away if Google Play has never seen the key, \
             then run `lairport credentials android create{flag}`"
        ),
        "{app} has {found} but not {missing}"
    )
}

pub(crate) fn home() -> Result<PathBuf> {
    // `HOME`, or `USERPROFILE` on Windows, where Gradle's `user.home` also looks for the key.
    std::env::home_dir().filter(|home| !home.as_os_str().is_empty()).ok_or_else(|| {
        miette!(
            code = "credentials::no_home",
            help = "set HOME (USERPROFILE on Windows) to your home folder",
            "this computer has no home folder set, so there is nowhere outside the project to keep the key"
        )
    })
}

/// 32 random letters and digits: about 190 bits, and safe in a properties file and Gradle.
fn password() -> Result<String> {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|error| miette!(code = "credentials::no_randomness", "cannot generate a password: {error}"))?;
    Ok(bytes.iter().map(|byte| ALPHABET[usize::from(*byte) % ALPHABET.len()] as char).collect())
}

pub(crate) fn restrict(path: &Path, mode: u32) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).map_err(cannot_write(path))?;
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
    Ok(())
}
