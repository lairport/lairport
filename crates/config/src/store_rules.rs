/// The store plugin also opens a full path, and one that leads out of its folder with `..`.
fn store_file(path: &str) -> Answer<()> {
    if path.ends_with(".json") && !path.contains(['/', '\\', ':']) {
        return Ok(());
    }
    Err("The store can only open a .json file in the app's own data folder.".to_owned())
}
