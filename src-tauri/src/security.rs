use std::path::{Component, Path, PathBuf};

use crate::paths::AppPaths;
use crate::util::AppResult;

pub fn safe_relative(relative: &str) -> AppResult<()> {
    if relative.is_empty() {
        return Err("A specimen path is empty.".into());
    }
    let path = Path::new(relative);
    if path.is_absolute() {
        return Err("Specimen paths must stay inside the application data directory.".into());
    }
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                let text = part.to_string_lossy();
                if text.contains('\0') {
                    return Err("A specimen path contains a null character.".into());
                }
            }
            Component::CurDir => {}
            _ => {
                return Err(
                    "A specimen path tried to leave the application data directory.".into(),
                )
            }
        }
    }
    Ok(())
}

pub fn join_under(root: &Path, relative: &str) -> AppResult<PathBuf> {
    safe_relative(relative)?;
    let root = canonicalize_existing(root)?;
    let joined = root.join(relative);
    let parent = joined.parent().ok_or("The specimen path has no parent directory.")?;
    if !parent.exists() {
        return Err(format!(
            "The specimen directory does not exist: {}",
            parent.display()
        ));
    }
    let parent = parent.canonicalize().map_err(|err| err.to_string())?;
    if !parent.starts_with(&root) {
        return Err("The specimen path resolves outside the application data directory.".into());
    }
    let full = match joined.file_name() {
        Some(name) => parent.join(name),
        None => parent,
    };
    if !full.starts_with(&root) {
        return Err("The specimen path resolves outside the application data directory.".into());
    }
    Ok(full)
}

pub fn canonicalize_existing(path: &Path) -> AppResult<PathBuf> {
    path.canonicalize()
        .map_err(|err| format!("Could not resolve {}: {err}", path.display()))
}

pub fn assert_export_path(path: &Path, paths: &AppPaths) -> AppResult<PathBuf> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or("Choose a file inside an existing folder.")?;
    if !parent.exists() {
        return Err("The destination folder does not exist.".into());
    }
    let parent = canonicalize_existing(parent)?;
    let name = path
        .file_name()
        .ok_or("The destination needs a file name.")?;
    let full = parent.join(name);
    let protected = [
        paths.root.join("specimens"),
        paths.root.join("database"),
        paths.root.join("backups"),
        paths.root.join("research"),
    ];
    for root in protected {
        if root.exists() {
            let root = canonicalize_existing(&root)?;
            if full.starts_with(&root) {
                return Err(
                    "Refusing to write into specimens, the database, backups, or the research folder. Choose a different destination. Original specimen files are left unchanged."
                        .into(),
                );
            }
        }
    }
    Ok(full)
}

pub fn validate_endpoint(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    let parsed = url::Url::parse(trimmed).map_err(|err| format!("Endpoint URL is invalid: {err}"))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => {
            return Err(format!(
                "Only http and https endpoints are allowed (received {other})."
            ))
        }
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Do not put a username or password in the endpoint URL.".into());
    }
    if parsed.host_str().is_none() {
        return Err("The endpoint URL needs a host.".into());
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn rejects_parent_segments() {
        assert!(safe_relative("specimens/bundled/a.glb").is_ok());
        assert!(safe_relative("../secrets.db").is_err());
        assert!(safe_relative("/etc/passwd").is_err());
        assert!(safe_relative("specimens/../../outside.glb").is_err());
    }

    #[test]
    fn export_cannot_overwrite_specimens() {
        let root = std::env::temp_dir().join(format!("hominin-sec-{}", uuid::Uuid::new_v4()));
        let paths = AppPaths::under(root.clone()).unwrap();
        let bad = paths.root.join("specimens/imported/original.stl");
        fs::write(&bad, b"mesh").unwrap();
        assert!(assert_export_path(&bad, &paths).is_err());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn endpoint_blocks_credentials_and_files() {
        assert!(validate_endpoint("http://127.0.0.1:1234/v1").is_ok());
        assert!(validate_endpoint("http://user:pass@127.0.0.1:11434/v1").is_err());
        assert!(validate_endpoint("file:///tmp/model").is_err());
    }
}
