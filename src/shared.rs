//! Choices the window and `aftersight tui` share: the diff view and whether the sidebar is
//! reduced. A JSON map of strings next to eframe's storage, read when either starts and written
//! when the choice is made. Not in eframe's `app.ron`: the app writes that file whole.

use std::path::Path;

pub const FILE: &str = "shared.json";
pub const VIEW: &str = "view";
pub const SIDEBAR_OPEN: &str = "sidebar_open";

fn read(dir: &Path) -> serde_json::Map<String, serde_json::Value> {
    let text = std::fs::read_to_string(dir.join(FILE)).unwrap_or_default();
    match serde_json::from_str(&text) {
        Ok(serde_json::Value::Object(map)) => map,
        _ => serde_json::Map::new(),
    }
}

/// The value saved for `key`, if any.
pub fn get(dir: &Path, key: &str) -> Option<String> {
    read(dir).get(key)?.as_str().map(str::to_owned)
}

/// Save these values, keeping the others.
pub fn set(dir: &Path, values: &[(&str, &str)]) -> std::io::Result<()> {
    let mut map = read(dir);
    for (key, value) in values {
        map.insert((*key).to_owned(), (*value).into());
    }
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(FILE), serde_json::Value::Object(map).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(get(dir.path(), VIEW), None);
        set(dir.path(), &[(VIEW, "split"), (SIDEBAR_OPEN, "false")]).unwrap();
        set(dir.path(), &[(VIEW, "unified")]).unwrap();
        assert_eq!(get(dir.path(), VIEW).as_deref(), Some("unified"));
        assert_eq!(get(dir.path(), SIDEBAR_OPEN).as_deref(), Some("false"), "the other one is kept");
        std::fs::write(dir.path().join(FILE), "nonsense").unwrap();
        assert_eq!(get(dir.path(), VIEW), None);
    }
}
