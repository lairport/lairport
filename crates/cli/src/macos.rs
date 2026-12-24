//! What a macOS release needs, so that every Mac opens the app: a Developer ID signature and
//! Apple's notarization.

use std::path::Path;

use miette::{Result, miette};

use crate::BuildArgs;

/// The kind of certificate that signs an app for Macs outside the App Store. Apple starts the
/// certificate's name with it.
pub const DEVELOPER_ID: &str = "Developer ID Application";

pub const IDENTITY: &str = "APPLE_SIGNING_IDENTITY";
const CERTIFICATE: &str = "APPLE_CERTIFICATE";
const CERTIFICATE_PASSWORD: &str = "APPLE_CERTIFICATE_PASSWORD";

/// How the names of Apple's other certificates start. Apple doesn't notarize an app signed with one.
const OTHER_CERTIFICATES: [&str; 7] = [
    "Apple Development",
    "Apple Distribution",
    "Mac Developer",
    "3rd Party Mac Developer",
    "iPhone Developer",
    "iPhone Distribution",
    "Developer ID Installer",
];

/// The variables Tauri notarizes the app with.
const NOTARIZATION: [&str; 6] =
    ["APPLE_ID", "APPLE_PASSWORD", "APPLE_TEAM_ID", "APPLE_API_KEY", "APPLE_API_ISSUER", "APPLE_API_KEY_PATH"];

pub const NOTARIZATION_HELP: &str = "set `APPLE_API_ISSUER`, `APPLE_API_KEY`, and `APPLE_API_KEY_PATH`, or \
                                     `APPLE_ID`, `APPLE_PASSWORD`, and `APPLE_TEAM_ID`";

/// Reads a variable, also an empty one.
pub type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

pub fn env(name: &str) -> Option<String> {
    std::env::var_os(name).map(|value| value.to_string_lossy().into_owned())
}

/// Reads a variable. An empty one counts as unset, as a secret that GitHub Actions doesn't have is.
fn filled(env: Env, name: &str) -> Option<String> {
    env(name).filter(|value| !value.is_empty())
}

/// Whether the variables hold the certificate itself, as in CI. Its password may be empty when the
/// identity is named too; without one, an empty password is a missing secret.
pub fn has_certificate(env: Env) -> bool {
    let password = env(CERTIFICATE_PASSWORD);
    filled(env, CERTIFICATE).is_some()
        && password.is_some_and(|password| !password.is_empty() || filled(env, IDENTITY).is_some())
}

/// The identity, when its name says that it is not a Developer ID. `codesign` also takes part of a
/// name, or the certificate's hash, which don't tell.
pub fn other_certificate(env: Env) -> Option<String> {
    filled(env, IDENTITY).filter(|identity| OTHER_CERTIFICATES.iter().any(|kind| identity.starts_with(kind)))
}

/// Whether Tauri signs the app with the generated ad-hoc identity, `-`, because the variables name
/// no other. It ignores a certificate without its password.
pub fn signs_ad_hoc(env: Env) -> bool {
    match filled(env, IDENTITY) {
        Some(identity) => identity == "-",
        None => !has_certificate(env),
    }
}

/// What Tauri notarizes the app with, or why it can't. `native` is the native app's folder, where
/// Tauri runs. This follows `notarize_auth` in tauri-bundler.
pub fn notarization(env: Env, native: &Path) -> Result<String, String> {
    let env = |name: &str| filled(env, name);
    match (env("APPLE_ID"), env("APPLE_PASSWORD"), env("APPLE_TEAM_ID")) {
        (Some(id), Some(_), Some(_)) => return Ok(format!("Apple ID {id}")),
        // Tauri stops here, even when the API key is set too.
        (Some(_), Some(_), None) => return Err("APPLE_TEAM_ID is not set".into()),
        _ => {}
    }
    let key = match (env("APPLE_API_KEY"), env("APPLE_API_ISSUER")) {
        (Some(key), Some(_)) => key,
        (Some(_), None) => return Err("APPLE_API_ISSUER is not set".into()),
        (None, Some(_)) => return Err("APPLE_API_KEY is not set".into()),
        (None, None) => return Err("the notarization key is not set".into()),
    };
    if let Some(path) = env("APPLE_API_KEY_PATH") {
        return match native.join(&path).is_file() {
            true => Ok(format!("API key {key}")),
            false => Err(format!("APPLE_API_KEY_PATH is {path}, which does not exist")),
        };
    }
    let file = format!("AuthKey_{key}.p8");
    let home = env("HOME").unwrap_or_default();
    let found = native.join("private_keys").join(&file).is_file()
        || ["private_keys", ".private_keys", ".appstoreconnect/private_keys"]
            .iter()
            .any(|folder| Path::new(&home).join(folder).join(&file).is_file());
    match found {
        true => Ok(format!("API key {key}")),
        false => Err(format!("APPLE_API_KEY_PATH is not set and {file} is not in ~/.appstoreconnect/private_keys")),
    }
}

/// Refuses a release that other Macs would not open, before the long build.
pub fn check_release(args: &BuildArgs, env: Env, native: &Path) -> Result<()> {
    const TEST_BUILD: &str = "run `lairport build desktop` for a test build";
    if args.tauri_args.iter().any(|arg| arg == "--no-sign") {
        return Err(miette!(
            code = "build::invalid_flags",
            help = format!("drop --no-sign, or {TEST_BUILD}"),
            "--release makes a signed app on a Mac, and --no-sign skips signing"
        ));
    }
    let why = match other_certificate(env) {
        Some(identity) => Some(format!("{IDENTITY} is {identity}, which is not a Developer ID")),
        None => signs_ad_hoc(env).then(|| "this Mac has no Developer ID to sign the app with".to_owned()),
    };
    if let Some(why) = why {
        return Err(miette!(
            code = "build::ad_hoc_signature",
            help = format!(
                "set `{IDENTITY}` to the name of your {DEVELOPER_ID} certificate, or `{CERTIFICATE}` and \
                 `{CERTIFICATE_PASSWORD}` to the certificate itself, or {TEST_BUILD}"
            ),
            "{why}, so other Macs would refuse to open it"
        ));
    }
    notarization(env, native).map(drop).map_err(|why| {
        miette!(
            code = "build::not_notarized",
            help = format!("{NOTARIZATION_HELP}, or {TEST_BUILD}"),
            "Apple cannot check this app, because {why}"
        )
    })
}

/// The variables to set and to remove for Tauri's build.
///
/// Tauri notarizes whenever it finds a key, such as the one that `submit ios` uses, and Apple
/// notarizes only a Developer ID's signature. It also takes an empty variable as set.
pub fn tauri_env(env: Env) -> (Vec<(String, String)>, Vec<String>) {
    let ad_hoc = signs_ad_hoc(env);
    let other = other_certificate(env).is_some();
    // Tauri ignores a certificate whose password is not set, so an empty one stays.
    let useless = |name: &str| filled(env, name).is_none() && !(name == CERTIFICATE_PASSWORD && has_certificate(env));
    let unset = [IDENTITY, CERTIFICATE, CERTIFICATE_PASSWORD]
        .into_iter()
        .chain(NOTARIZATION)
        .filter(|name| env(name).is_some() && (ad_hoc || useless(name) || (other && NOTARIZATION.contains(name))))
        .map(str::to_owned)
        .collect();
    // Tauri requires the certificate's name to contain the identity, which tauri.conf.json sets to
    // `-` for test builds.
    let set = match !ad_hoc && filled(env, IDENTITY).is_none() {
        true => vec![(IDENTITY.to_owned(), DEVELOPER_ID.to_owned())],
        false => Vec::new(),
    };
    (set, unset)
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;
    use crate::process::Process;
    use crate::project::Project;
    use crate::{Cli, Command};

    const SIGNED: (&str, &str) = (IDENTITY, "Developer ID Application: Acme (ABCDE12345)");

    fn refusal(args: &str, vars: &[(&str, &str)], native: &Path) -> Option<(String, String)> {
        let line = format!("lairport build desktop --release {args}");
        let Command::Build(args) = Cli::parse_from(line.split_whitespace()).command else { unreachable!() };
        let error = check_release(&args, &reader(vars), native).err()?;
        Some((error.code().unwrap().to_string(), error.to_string()))
    }

    fn reader(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let vars: Vec<(String, String)> = vars.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        move |name| vars.iter().find(|(key, _)| key == name).map(|(_, value)| value.clone())
    }

    #[test]
    fn a_release_needs_a_developer_id() {
        let native = tempfile::tempdir().unwrap();
        for vars in [
            &[][..],
            &[(IDENTITY, "")],
            &[(IDENTITY, "-")],
            &[(CERTIFICATE, "MIIK")],
            &[(CERTIFICATE, "MIIK"), (CERTIFICATE_PASSWORD, "")],
            &[("APPLE_ID", "a@acme.com"), ("APPLE_PASSWORD", "x"), ("APPLE_TEAM_ID", "ABCDE12345")],
        ] {
            let (code, message) = refusal("", vars, native.path()).unwrap();
            assert_eq!(code, "build::ad_hoc_signature", "{vars:?}");
            assert_eq!(
                message,
                "this Mac has no Developer ID to sign the app with, so other Macs would refuse to open it"
            );
        }
        for signed in [&[SIGNED][..], &[(CERTIFICATE, "MIIK"), (CERTIFICATE_PASSWORD, "secret")]] {
            assert_eq!(refusal("", signed, native.path()).unwrap().0, "build::not_notarized", "{signed:?}");
        }
        // Apple notarizes no other certificate's signature.
        for identity in ["Apple Development: Meir (XYZ)", "Apple Distribution: Acme (ABCDE12345)", "Mac Developer"] {
            let (code, message) = refusal("", &[(IDENTITY, identity)], native.path()).unwrap();
            assert_eq!(code, "build::ad_hoc_signature");
            assert_eq!(
                message,
                format!(
                    "APPLE_SIGNING_IDENTITY is {identity}, which is not a Developer ID, so other Macs would refuse to \
                     open it"
                )
            );
        }
        // `codesign` takes a hash or part of the name too.
        for identity in ["3D4E5F", "Acme"] {
            assert_eq!(refusal("", &[(IDENTITY, identity)], native.path()).unwrap().0, "build::not_notarized");
        }
        assert_eq!(refusal("-- --no-sign", &[SIGNED], native.path()).unwrap().0, "build::invalid_flags");
    }

    #[test]
    fn a_release_needs_a_full_set_of_notarization_variables() {
        let native = tempfile::tempdir().unwrap();
        std::fs::write(native.path().join("key.p8"), "").unwrap();
        let home = native.path().to_str().unwrap();
        let refusal = |vars: &[(&str, &str)]| {
            let vars: Vec<_> = [SIGNED, ("HOME", home)].into_iter().chain(vars.iter().copied()).collect();
            refusal("", &vars, native.path())
        };
        let account = [("APPLE_ID", "a@acme.com"), ("APPLE_PASSWORD", "x"), ("APPLE_TEAM_ID", "ABCDE12345")];
        let key = [("APPLE_API_KEY", "K1"), ("APPLE_API_ISSUER", "i"), ("APPLE_API_KEY_PATH", "key.p8")];
        assert_eq!(refusal(&account), None);
        assert_eq!(refusal(&key), None);

        for (vars, why) in [
            (&[][..], "the notarization key is not set"),
            (&account[..1], "the notarization key is not set"),
            (&account[..2], "APPLE_TEAM_ID is not set"),
            (&[account[0], account[1], key[0], key[1], key[2]], "APPLE_TEAM_ID is not set"),
            (&key[..1], "APPLE_API_ISSUER is not set"),
            (&key[1..], "APPLE_API_KEY is not set"),
            (
                &[key[0], key[1], ("APPLE_API_KEY_PATH", "gone.p8")],
                "APPLE_API_KEY_PATH is gone.p8, which does not exist",
            ),
            (&key[..2], "APPLE_API_KEY_PATH is not set and AuthKey_K1.p8 is not in ~/.appstoreconnect/private_keys"),
        ] {
            let (code, message) = refusal(vars).unwrap();
            assert_eq!(code, "build::not_notarized", "{vars:?}");
            assert_eq!(message, format!("Apple cannot check this app, because {why}"));
        }

        // Tauri finds the key by its ID where `submit ios` keeps it.
        let keys = native.path().join(".appstoreconnect/private_keys");
        std::fs::create_dir_all(&keys).unwrap();
        std::fs::write(keys.join("AuthKey_K1.p8"), "").unwrap();
        assert_eq!(refusal(&key[..2]), None);
    }

    #[test]
    fn tauri_gets_only_the_variables_it_can_use() {
        let env = |vars: &[(&str, &str)]| tauri_env(&reader(vars));
        assert_eq!(env(&[]), (vec![], vec![]));
        // An ad-hoc signature is never sent to Apple.
        assert_eq!(
            env(&[(CERTIFICATE, "MIIK"), ("APPLE_API_KEY", "K1")]),
            (vec![], vec![CERTIFICATE.into(), "APPLE_API_KEY".into()])
        );
        // An empty variable would hide the full set.
        assert_eq!(env(&[SIGNED, ("APPLE_ID", ""), ("APPLE_API_KEY", "K1")]), (vec![], vec!["APPLE_ID".into()]));
        // A certificate alone names the identity it must be.
        assert_eq!(
            env(&[(CERTIFICATE, "MIIK"), (CERTIFICATE_PASSWORD, "secret")]),
            (vec![(IDENTITY.into(), DEVELOPER_ID.into())], vec![])
        );
        // Tauri ignores a certificate without its password, and a named identity says that the empty
        // one is meant.
        assert_eq!(env(&[SIGNED, (CERTIFICATE, "MIIK"), (CERTIFICATE_PASSWORD, "")]), (vec![], vec![]));
        assert_eq!(
            env(&[SIGNED, (CERTIFICATE, ""), (CERTIFICATE_PASSWORD, "")]),
            (vec![], vec![CERTIFICATE.into(), CERTIFICATE_PASSWORD.into()])
        );
        // A test build with another certificate is signed, and never sent to Apple.
        assert_eq!(
            env(&[(IDENTITY, "Apple Development: Meir (XYZ)"), ("APPLE_API_KEY", "K1")]),
            (vec![], vec!["APPLE_API_KEY".into()])
        );
    }

    #[test]
    fn a_certificate_signs_when_the_identity_is_an_empty_secret() {
        let vars = [(IDENTITY, ""), (CERTIFICATE, "MIIK"), (CERTIFICATE_PASSWORD, "secret")];
        let mut tauri = Process::new("tauri", "tauri", &["build"], "");
        (tauri.env, tauri.unset) = tauri_env(&reader(&vars));
        let command = tauri.command(&Project { root: "/nowhere".into(), package_name: "app".into() });
        let envs: Vec<_> = command.get_envs().collect();
        assert_eq!(envs, [(IDENTITY.as_ref(), Some(DEVELOPER_ID.as_ref()))]);
    }
}
