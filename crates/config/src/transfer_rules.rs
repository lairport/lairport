impl Places {
    /// The file at `path`, which a page wants to upload.
    fn upload(&self, path: &str) -> Answer<PathBuf> {
        self.file(full_path(path)?)
    }

    /// Checks where a page wants to download to. A new file in Downloads is created empty, so no
    /// other file can take its name before the download starts, and returned to be remembered.
    fn download(&self, path: &str) -> Answer<Option<PathBuf>> {
        let real = self.target(Path::new(full_path(path)?))?;
        if !self.in_downloads(&real) || self.is_saved(&real) {
            return Ok(None);
        }
        match OpenOptions::new().write(true).create_new(true).open(&real) {
            Ok(_) => Ok(Some(real)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => Err(taken(&real)),
            Err(error) => Err(fail(error)),
        }
    }

    /// Where `lairport-transfer` saves a file named `name`. With `overwrite` it replaces a file of
    /// that name, and nothing is made here. Otherwise the file is created empty under a free name,
    /// so no other download takes it.
    fn new_transfer(&self, name: &str, overwrite: bool, given: &Given) -> Answer<PathBuf> {
        check_name(name)?;
        let folder = self.downloads.as_ref().unwrap_or(&self.own[0]);
        create_folder(folder)?;
        let mut path = folder.join(name);
        if overwrite {
            return self.check_replace(&path).map(|()| path);
        }
        let mut number = 1;
        loop {
            if !given.has(&path) && !is_there(&beside(&path, "part")) {
                match OpenOptions::new().write(true).create_new(true).open(&path) {
                    Ok(_) => return Ok(path),
                    Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(fail(error)),
                }
            }
            path = folder.join(numbered(name, number));
            number += 1;
        }
    }

    /// Whether a download may take the name at `path`, and replace the file that has it. In Downloads
    /// that is only a file this app saved, or the name of a download that can go on.
    fn check_replace(&self, path: &Path) -> Answer<()> {
        let there = fs::symlink_metadata(path).ok();
        if there.as_ref().is_some_and(|there| !there.is_file()) {
            let why = "is a folder or a link, so it can't be replaced.";
            return Err(format!("{} {why} Choose another name.", file_name(path)));
        }
        if self.downloads.is_none() {
            return Ok(());
        }
        let kept = beside(path, "part.json").is_file();
        let saved = || fs::canonicalize(path).is_ok_and(|real| self.is_saved(&real));
        let ours = there.is_none_or(|there| kept && there.len() == 0 || saved());
        // Without its record, the unfinished file can be another program's.
        if ours && (kept || !is_there(&beside(path, "part"))) {
            return Ok(());
        }
        Err(taken(path))
    }
}

/// The hidden file of `lairport-transfer` beside `path`, such as `.report.pdf.part`.
fn beside(path: &Path, extension: &str) -> PathBuf {
    path.with_file_name(format!(".{}.{extension}", file_name(path)))
}

fn is_there(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// The upload plugin opens a bare name in whatever folder the app was started from.
fn full_path(path: &str) -> Answer<&str> {
    if Path::new(path).is_absolute() {
        return Ok(path);
    }
    let hint = "Use a path from native.files.";
    Err(format!("{path} isn't a full path. {hint}"))
}
