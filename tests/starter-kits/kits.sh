# Sourced by make-app, make-released-app and upgrade-app. The first two set `kit`, `dir` and
# `lairport` first, and make-app lists the kits.

laravel="${LARAVEL:-$(command -v laravel || echo "$HOME/.laravel/bin/laravel")}"

# The app before `lairport init`, in $dir. A $skeleton, such as v0.4.0, makes it on that release of
# laravel/rust, as `laravel new` always takes the newest.
new_rust_app() {
    if [[ -z "${skeleton:-}" ]]; then
        (cd "$(dirname "$dir")" && "$laravel" new "$(basename "$dir")" --rust)
        return
    fi
    git -c advice.detachedHead=false clone -q --depth 1 --branch "$skeleton" https://github.com/laravel/rust "$dir"
    rm -rf "$dir/.git" "$dir/CONTRIBUTING.md"
    cp "$dir/.env.example" "$dir/.env"
    (cd "$dir" && cargo run -q -- key:generate)
}

# Makes the kit's app in $dir, in place of what is there, and leaves init's own options in
# $starter_kit.
make_kit() {
    rm -rf "$dir"
    mkdir -p "$(dirname "$dir")"
    starter_kit=()
    case "$kit" in
        existing)
            new_rust_app
            ;;
        flux)
            git clone -q --depth 1 https://github.com/laravel/laravel-rust-flux-react "$dir"
            cp "$dir/.env.example" "$dir/.env"
            # The kit is still on laravel-rust 0.1. These are the upgrade steps from our docs, so the
            # rest of the run checks lairport on the kit as a developer would have it after upgrading.
            if grep -q 'laravel-rust = { version = "0.1"' "$dir/Cargo.toml"; then
                echo "The Flux kit still requires laravel-rust 0.1; applying the 0.2 upgrade."
                perl -pi -e 's/laravel-rust = \{ version = "0\.1"/laravel-rust = { version = "0.2"/' "$dir/Cargo.toml"
                perl -0pi -e 's/\.with_migrations\(laravel::db::migrations!\("database\/migrations"\)\)/.with_migrations(migrations())/; s/(pub fn configure)/laravel::db::migrations!(fn migrations = "database\/migrations");\n\n$1/' "$dir/src/app.rs"
                (cd "$dir" && cargo update -q -p laravel-rust)
            fi
            (cd "$dir" && cargo run -q -- key:generate)
            ;;
        shadcn)
            new_rust_app
            (cd "$dir" && npx -y shadcn@latest add -y --overwrite shadcn/laravel-starter-kits/rust-react)
            ;;
        huis)
            # The commit the showcase was checked at. Move it by hand, and accept new screenshots.
            huis=283770d4ac3086119aaebf3784cfabffd0df5be3
            git init -q "$dir"
            git -C "$dir" fetch -q --depth 1 https://github.com/p-kiser/huis-app "$huis"
            git -C "$dir" checkout -q FETCH_HEAD
            rm -rf "$dir/.git"
            cp "$dir/.env.example" "$dir/.env"
            perl -pi -e "s|^DATABASE_URL=.*|DATABASE_URL=\$ENV{DATABASE_URL}|" "$dir/.env"
            (cd "$dir" && cargo run -q -- key:generate)
            ;;
        dont-text-them)
            git init -q "$dir"
            git -C "$dir" fetch -q --depth 1 https://github.com/jonaspauleta/dont-text-them f9497e4ed12d07c834ff60b9383072e5f57fce05
            git -C "$dir" checkout -q FETCH_HEAD
            rm -rf "$dir/.git"
            cp "$dir/.env.example" "$dir/.env"
            (cd "$dir" && cargo run -q -- key:generate)
            ;;
        hybrid | native)
            new_rust_app
            starter_kit=(--starter-kit="$kit")
            ;;
        *)
            echo "Unknown kit: $kit" >&2
            exit 2
            ;;
    esac
}

# Runs `lairport init` in the current folder, the app's, with any extra options.
init_app() {
    # macOS ships bash 3.2, which calls an empty array unbound.
    "$lairport" init --yes --url http://127.0.0.1:8000 "$@" ${starter_kit[@]+"${starter_kit[@]}"}
    # A deep link scheme, so the screenshot check can open pages from links, and a host, so the iPhone
    # build has an entitlement to keep.
    grep -q '^\[deep_links\]' lairport.toml || printf '\n[deep_links]\nschemes = ["lairportcheck"]\nhosts = ["example.com"]\n' >> lairport.toml
}

# Installs this checkout's @lairport/core in the current folder, the app's.
install_core() {
    local repo tarball
    repo="$(git -C "$here" rev-parse --show-toplevel)"
    # A packed tarball installs as the published package does. A `file:` link would load the
    # package's own development copies of React and Inertia, and React refuses to run twice.
    (cd "$repo/packages/mobile" && { [[ -d node_modules ]] || npm ci --silent; } && npm pack --silent --pack-destination "$dir" > /dev/null)
    tarball="$(ls "$dir"/lairport-core-*.tgz)"
    TARBALL="$tarball" perl -pi -e 's|"\@lairport/core": ".*?"|"\@lairport/core": "file:$ENV{TARBALL}"|' package.json
    grep -q "file:$tarball" package.json
    npm install --silent
}
