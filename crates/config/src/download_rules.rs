impl Places {
    /// Where the WebView saves a download named `name`: always a new file, because it won't write over
    /// one. The files of `given` may not be there yet.
    fn new_download(&self, name: &str, given: &Given) -> Answer<PathBuf> {
        let name = name.replace('\\', "_");
        let mut path = self.destination(&name, given)?;
        let mut number = 1;
        while fs::symlink_metadata(&path).is_ok() || given.has(&path) {
            path = path.with_file_name(numbered(&name, number));
            number += 1;
        }
        Ok(path)
    }
}
