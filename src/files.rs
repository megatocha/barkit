//! Where a program keeps its settings and how it writes them.

use std::path::{Path, PathBuf};

/// The folder of a program in `%APPDATA%`.
pub fn home(program: &str) -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join(program)
}

/// Writes through a temporary file: if the PC goes off in the middle of it, the old one stays whole. Creates the folder.
pub fn write(path: &Path, text: &str) -> bool {
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let temp = path.with_extension("tmp");
    std::fs::write(&temp, text).and_then(|()| std::fs::rename(temp, path)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_over_the_old_one_and_leaves_nothing() {
        let folder = std::env::temp_dir().join(format!("barkit-{}-files", std::process::id()));
        let path = folder.join("deeper").join("test.ini");
        assert!(write(&path, "old") && write(&path, "new"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        // A folder stands in the way.
        assert!(!write(&folder.join("deeper"), "text"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
