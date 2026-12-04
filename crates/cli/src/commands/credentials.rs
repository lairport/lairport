//! `laravel-mobile credentials`: creates and checks the keys the stores need, on this machine.

use std::path::{Path, PathBuf};

use miette::{IntoDiagnostic, Result, miette};

use crate::process::Process;
use crate::project::Project;
use crate::{AndroidCredentialsCommand, CredentialsCommand, ui};

/// The alias of the key inside the upload keystore.
const ALIAS: &str = "upload";

pub fn run(cwd: &Path, command: CredentialsCommand) -> Result<u8> {
    match command {
        CredentialsCommand::Android(AndroidCredentialsCommand::Create { dry_run }) => create_android(cwd, dry_run),
    }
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
                    "keep using it: `laravel-mobile build android --release` signs with it. To replace a key Google \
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
            "LARAVEL_MOBILE_KEYSTORE_PASSWORD",
            "-keypass:env",
            "LARAVEL_MOBILE_KEYSTORE_PASSWORD",
        ],
        "",
    );

    if dry_run {
        ui::heading("laravel-mobile credentials android create would:");
        eprintln!("  {}", process.display());
        eprintln!("  write {} with a new random password", shown(&properties));
        return Ok(0);
    }

    let password = password()?;
    let dir = properties.parent().expect("the key file is inside a directory");
    std::fs::create_dir_all(dir).into_diagnostic()?;
    restrict(dir, 0o700)?;
    // Not through `Process::run`, which shows the command with its environment.
    ui::step(format!("Running {}...", ui::cyan(process.display())));
    let output =
        process.command(&project).env("LARAVEL_MOBILE_KEYSTORE_PASSWORD", &password).output().map_err(|error| {
            match error.kind() {
                std::io::ErrorKind::NotFound => miette!(
                    code = "credentials::no_keytool",
                    help = "install JDK 17, such as the one bundled with Android Studio, and set JAVA_HOME",
                    "keytool, which creates the key, is not installed"
                ),
                _ => miette!("cannot run keytool: {error}"),
            }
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
        "# The Android upload key for {id}, created by `laravel-mobile credentials android create`.\n\
         # Back up this file and {keystore}: Google Play needs the same key for every update.\n\
         storeFile={store}\nstorePassword={password}\nkeyAlias={ALIAS}\nkeyPassword={password}\n",
        id = config.app.id,
        keystore = keystore.file_name().expect("named").to_string_lossy(),
        // Properties files treat `\` as an escape, as in a Windows path.
        store = keystore.display().to_string().replace('\\', "\\\\"),
    );
    std::fs::write(&properties, contents).into_diagnostic()?;
    restrict(&properties, 0o600)?;

    ui::success(format!("Created the upload key for {} in {}.", config.app.id, shown(&keystore)));
    ui::success(format!("Saved its password in {}, readable only by you.", shown(&properties)));
    ui::warn(format!(
        "Back up both files somewhere safe. Google Play needs this key for every update of {}, and replacing a lost one takes a request to Play support.",
        config.app.name
    ));
    ui::next_steps(&[("laravel-mobile build android --release", "build a signed AAB for Google Play")]);
    Ok(0)
}

fn home() -> Result<PathBuf> {
    std::env::var_os("HOME").filter(|home| !home.is_empty()).map(PathBuf::from).ok_or_else(|| {
        miette!(
            code = "credentials::no_home",
            help = "set HOME to your home directory",
            "HOME is not set, so there is nowhere outside the project to keep the key"
        )
    })
}

/// `$JAVA_HOME/bin/keytool` when JAVA_HOME is set, as Gradle uses that JDK, else `keytool`.
fn keytool() -> PathBuf {
    std::env::var_os("JAVA_HOME")
        .map(|java| PathBuf::from(java).join("bin/keytool"))
        .filter(|path| path.exists())
        .unwrap_or_else(|| "keytool".into())
}

/// 32 random letters and digits: about 190 bits, and safe in a properties file and Gradle.
fn password() -> Result<String> {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| miette!("cannot generate a password: {error}"))?;
    Ok(bytes.iter().map(|byte| ALPHABET[usize::from(*byte) % ALPHABET.len()] as char).collect())
}

fn restrict(path: &Path, mode: u32) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).into_diagnostic()?;
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
    Ok(())
}
