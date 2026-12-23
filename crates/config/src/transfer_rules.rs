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
}

/// The upload plugin opens a bare name in whatever folder the app was started from.
fn full_path(path: &str) -> Answer<&str> {
    if Path::new(path).is_absolute() {
        return Ok(path);
    }
    let hint = "Use a path from native.files.";
    Err(format!("{path} isn't a full path. {hint}"))
}
