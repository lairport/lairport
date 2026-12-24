impl Places {
    /// Where the WebView saves a download named `name`: always a new file, because it won't write over
    /// one. The files of `given` may not be there yet.
    fn new_download(&self, name: &str, given: &Given) -> Answer<PathBuf> {
        let name = name.replace('\\', "_");
        check_name(&name)?;
        let folder = self.downloads.as_ref().unwrap_or(&self.own[0]);
        create_folder(folder)?;
        let mut path = folder.join(&name);
        let mut number = 1;
        while fs::symlink_metadata(&path).is_ok() || given.has(&path) {
            path = folder.join(numbered(&name, number));
            number += 1;
        }
        Ok(path)
    }
}
