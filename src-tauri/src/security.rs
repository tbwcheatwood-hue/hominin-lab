use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::paths::AppPaths;
use crate::util::AppResult;

pub fn validate_id(id: &str) -> AppResult<()> {
    if id.is_empty()
        || id.len() > 80
        || id == "."
        || id == ".."
        || id.contains("..")
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    {
        return Err("The identifier is not valid.".into());
    }
    Ok(())
}

pub fn safe_relative(relative: &str) -> AppResult<()> {
    if relative.is_empty() {
        return Err("A specimen path is empty.".into());
    }
    if relative.contains('\0') {
        return Err("A specimen path contains a null character.".into());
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
    if fs::symlink_metadata(&full).is_ok() {
        let resolved = full
            .canonicalize()
            .map_err(|_| "The specimen path points to an unreadable or broken link.".to_string())?;
        if !resolved.starts_with(&root) {
            return Err("The specimen path resolves outside the application data directory.".into());
        }
        return Ok(resolved);
    }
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
    if path.to_string_lossy().contains('\0') {
        return Err("The destination path contains an invalid character.".into());
    }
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
    let resolved = if let Ok(meta) = fs::symlink_metadata(&full) {
        if meta.file_type().is_symlink() {
            full.canonicalize().map_err(|_| {
                "Refusing to write through a broken symbolic link. Choose a regular destination file."
                    .to_string()
            })?
        } else {
            full.clone()
        }
    } else {
        full.clone()
    };
    let protected = [
        paths.root.join("specimens"),
        paths.root.join("database"),
        paths.root.join("backups"),
        paths.root.join("research"),
    ];
    for root in protected {
        if root.exists() {
            let root = canonicalize_existing(&root)?;
            if full.starts_with(&root) || resolved.starts_with(&root) {
                return Err(
                    "Refusing to write into specimens, the database, backups, or the research folder. Choose a different destination. Original specimen files are left unchanged."
                        .into(),
                );
            }
        }
    }
    Ok(resolved)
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

    #[test]
    fn validates_ids_strictly() {
        assert!(validate_id("spec-tm266").is_ok());
        assert!(validate_id("spec-al288-1").is_ok());
        assert!(validate_id("").is_err());
        assert!(validate_id("..").is_err());
        assert!(validate_id("../escape").is_err());
        assert!(validate_id("foo/bar").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn blocks_symlink_escape_in_join_and_export() {
        use std::os::unix::fs::symlink;
        let root = std::env::temp_dir().join(format!("hominin-sym-{}", uuid::Uuid::new_v4()));
        let outside = std::env::temp_dir().join(format!("hominin-out-{}", uuid::Uuid::new_v4()));
        let paths = AppPaths::under(root.clone()).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let secret = outside.join("secret.txt");
        fs::write(&secret, b"secret").unwrap();
        let link = paths.root.join("specimens/imported/escape.glb");
        symlink(&secret, &link).unwrap();
        assert!(join_under(&paths.root, "specimens/imported/escape.glb").is_err());

        let protected_target = paths.root.join("specimens/imported/original.stl");
        fs::write(&protected_target, b"orig").unwrap();
        let export_link = outside.join("sneaky.stl");
        symlink(&protected_target, &export_link).unwrap();
        assert!(assert_export_path(&export_link, &paths).is_err());

        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(outside);
    }
}
