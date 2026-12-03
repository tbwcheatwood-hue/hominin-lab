use std::fs;
use std::path::{Path, PathBuf};

use crate::util::AppResult;

#[derive(Clone, Debug)]
pub struct AppPaths {
    pub root: PathBuf,
}

impl AppPaths {
    pub fn under(root: PathBuf) -> AppResult<Self> {
        let paths = Self { root };
        for dir in [
            "database",
            "specimens/bundled",
            "specimens/cranial",
            "specimens/mandibles",
            "specimens/postcranial",
            "specimens/imported",
            "thumbnails",
            "cache",
            "annotations",
            "research",
            "exports",
            "ai",
            "settings",
            "backups",
        ] {
            fs::create_dir_all(paths.root.join(dir))
                .map_err(|err| format!("Could not create {}: {err}", paths.root.join(dir).display()))?;
        }
        let note = paths.root.join("specimens/README.txt");
        if !note.exists() {
            fs::write(
                note,
                "Bundled illustrations live in bundled/.\nUser imports live in imported/<specimen>/ and are not overwritten by updates to the bundled files.\ncranial/, mandibles/, and postcranial/ are available for organized copies. The database stores the authoritative relative path.\n",
            )
            .map_err(|err| err.to_string())?;
        }
        Ok(paths)
    }

    pub fn database(&self) -> PathBuf {
        self.root.join("database/hominin_lab.db")
    }

    pub fn bundled_file(&self, file_name: &str) -> PathBuf {
        self.root.join("specimens/bundled").join(file_name)
    }

    pub fn imported_dir(&self, specimen_id: &str) -> AppResult<PathBuf> {
        crate::security::validate_id(specimen_id)?;
        crate::security::join_under(&self.root, &format!("specimens/imported/{specimen_id}"))
    }

    pub fn thumbnail(&self, specimen_id: &str) -> AppResult<PathBuf> {
        crate::security::validate_id(specimen_id)?;
        crate::security::join_under(&self.root, &format!("thumbnails/{specimen_id}.png"))
    }

    pub fn backups(&self) -> PathBuf {
        self.root.join("backups")
    }

    pub fn resolve_relative(&self, relative: &str) -> AppResult<PathBuf> {
        crate::security::join_under(&self.root, relative)
    }
}

pub fn quarantine_database(path: &Path) -> AppResult<PathBuf> {
    let stamp = crate::util::file_stamp();
    let dest = path.with_file_name(format!("corrupt-{stamp}.db"));
    if path.exists() {
        fs::rename(path, &dest).map_err(|err| format!("Could not quarantine the database: {err}"))?;
    }
    for suffix in ["-wal", "-shm"] {
        let side = PathBuf::from(format!("{}{suffix}", path.display()));
        if side.exists() {
            let moved = PathBuf::from(format!("{}{suffix}", dest.display()));
            let _ = fs::rename(side, moved);
        }
    }
    Ok(dest)
}
