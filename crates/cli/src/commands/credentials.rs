//! `lairport credentials`: creates and checks the keys the stores need, on this machine.

use std::path::{Path, PathBuf};

use miette::{Result, miette};

use crate::app_store::{ApiKey, AppStore};
use crate::process::Process;
use crate::project::{Project, cannot_write};
use crate::{AndroidCredentialsCommand, CredentialsCommand, IosCredentialsCommand, ui};

/// The alias of the key inside the upload keystore.
const ALIAS: &str = "upload";

pub fn run(cwd: &Path, command: CredentialsCommand) -> Result<u8> {
    match command {
        CredentialsCommand::Android(AndroidCredentialsCommand::Create { cloud: true, .. }) => {
            crate::cloud::create_android_key(&Project::find(cwd)?.config()?)
        }
        CredentialsCommand::Android(AndroidCredentialsCommand::Create { dry_run, .. }) => create_android(cwd, dry_run),
        CredentialsCommand::Android(AndroidCredentialsCommand::Setup { project, separate, dry_run }) => {
            crate::commands::play_setup::run(cwd, project, separate, dry_run)
        }
        CredentialsCommand::Android(AndroidCredentialsCommand::Push) => {
            crate::cloud::push_credentials(&Project::find(cwd)?.config()?)
        }
        CredentialsCommand::Ios(IosCredentialsCommand::Check) => check_ios(cwd),
    }
}

/// Checks what `submit ios` needs from App Store Connect, without changing anything: the key signs
/// in, app.id is registered to the team, and the app has a record to upload builds to.
fn check_ios(cwd: &Path) -> Result<u8> {
    let project = Project::find(cwd)?;
    let config = project.config()?;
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
    ui::next_steps(&[
        ("lairport build ios --release", "build a signed .ipa on a Mac"),
        ("lairport submit ios", "upload it to TestFlight"),
    ]);
    Ok(0)
}

fn hint(fix: &str) {
    eprintln!("  {}", ui::dim(fix));
}

/// Creates the Android upload key that release builds are signed with: a keystore and the
/// properties file the Gradle block `sync` writes reads, both outside the repository.
fn create_android(cwd: &Path, dry_run: bool) -> Result<u8> {
    let project = Project::find(cwd)?;
    let config = project.config()?;
    let home = home()?;
    let properties = home.join(config.android_key_file());
    let keystore = properties.with_extension("jks");
    let shown = |path: &Path| format!("~/{}", path.strip_prefix(&home).unwrap_or(path).display());

    // Google Play pins the first upload key it sees; a new one needs a reset through Play support.
    for existing in [&properties, &keystore] {
        if existing.exists() {
            return Err(miette!(
                code = "credentials::exists",
                help = format!(
                    "keep using it: `lairport build android --release` signs with it. To replace a key Google \
                     Play has never seen, move {} and {} somewhere safe first",
                    shown(&properties),
                    shown(&keystore)
                ),
                "{} already has an upload key at {}",
                config.app.id,
                shown(existing)
            ));
        }
    }

    let keytool = keytool();
    let name = config.app.name.replace(['\\', ',', '"', '=', '+', '<', '>', ';', '#'], " ");
    let process = Process::new(
        "keytool",
        &keytool.display().to_string(),
        &[
            "-genkeypair",
            "-noprompt",
            "-keystore",
            &keystore.display().to_string(),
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
        let steps = [process.display(), format!("write {} with a new random password", shown(&properties))];
        ui::plan("lairport credentials android create would:", &steps);
        return Ok(0);
    }

    let password = password()?;
    let dir = properties.parent().expect("the key file is inside a directory");
    std::fs::create_dir_all(dir).map_err(cannot_write(dir))?;
    restrict(dir, 0o700)?;
    // Not through `Process::run`, which shows the command with its environment.
    ui::step(format!("Running {}...", ui::cyan(process.display())));
    let output =
        process.command(&project).env("LAIRPORT_KEYSTORE_PASSWORD", &password).output().map_err(|error| match error
            .kind()
        {
            std::io::ErrorKind::NotFound => miette!(
                code = "credentials::no_keytool",
                help = "install JDK 17, such as the one bundled with Android Studio, and set JAVA_HOME",
                "keytool, which creates the key, is not installed"
            ),
            _ => miette!(code = "credentials::no_keytool", help = "install a JDK, such as the one Android Studio ships; `lairport doctor --platform android` checks it", "cannot run keytool: {error}"),
        })?;
    if !output.status.success() {
        eprint!("{}", String::from_utf8_lossy(&[output.stdout, output.stderr].concat()));
        return Err(miette!(
            code = "credentials::keytool_failed",
            help = "the output above shows why",
            "keytool could not create the upload key ({})",
            output.status
        ));
    }
    restrict(&keystore, 0o600)?;

    let contents = format!(
        "# The Android upload key for {id}, created by `lairport credentials android create`.\n\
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

    ui::data("keystore", keystore.display().to_string());
    ui::data("password_file", properties.display().to_string());
    ui::success(format!("Created the upload key for {} in {}.", config.app.id, shown(&keystore)));
    ui::success(format!("Saved its password in {}, readable only by you.", shown(&properties)));
    ui::warn(format!(
        "Back up both files somewhere safe. Google Play needs this key for every update of {}, and replacing a lost one takes a request to Play support.",
        config.app.name
    ));
    ui::next_steps(&[
        ("lairport build android --release", "build a signed AAB for Google Play on this machine"),
        ("lairport credentials android push", "or send the key to Lairport Cloud, for cloud builds"),
    ]);
    Ok(0)
}

fn home() -> Result<PathBuf> {
    // `HOME`, or `USERPROFILE` on Windows, where Gradle's `user.home` also looks for the key.
    std::env::home_dir().filter(|home| !home.as_os_str().is_empty()).ok_or_else(|| {
        miette!(
            code = "credentials::no_home",
            help = "set HOME (USERPROFILE on Windows) to your home folder",
            "this computer has no home folder set, so there is nowhere outside the project to keep the key"
        )
    })
}

/// `$JAVA_HOME/bin/keytool` when JAVA_HOME is set, as Gradle uses that JDK, else `keytool`.
fn keytool() -> PathBuf {
    std::env::var_os("JAVA_HOME")
        .map(|java| PathBuf::from(java).join("bin").join(if cfg!(windows) { "keytool.exe" } else { "keytool" }))
        .filter(|path| path.exists())
        .unwrap_or_else(|| "keytool".into())
}

/// 32 random letters and digits: about 190 bits, and safe in a properties file and Gradle.
fn password() -> Result<String> {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|error| miette!(code = "credentials::no_randomness", "cannot generate a password: {error}"))?;
    Ok(bytes.iter().map(|byte| ALPHABET[usize::from(*byte) % ALPHABET.len()] as char).collect())
}

fn restrict(path: &Path, mode: u32) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).map_err(cannot_write(path))?;
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
    Ok(())
}
