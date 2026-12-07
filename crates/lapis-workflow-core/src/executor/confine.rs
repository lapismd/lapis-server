use std::path::{Component, Path, PathBuf};

/// Resolves an action's working directory inside the vault root.
///
/// Absolute paths and `..` components are refused lexically, then the real
/// path is compared with the real root so symlinks cannot escape either.
pub fn resolve_cwd(root: &Path, cwd: Option<&str>) -> Result<PathBuf, String> {
    let real_root = root
        .canonicalize()
        .map_err(|e| format!("vault root is unavailable: {e}"))?;
    let Some(relative) = cwd.filter(|c| !c.trim().is_empty() && *c != ".") else {
        return Ok(real_root);
    };
    let relative = Path::new(relative);
    if relative.is_absolute() {
        return Err("working directory must be relative to the vault".into());
    }
    if relative
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err("working directory must not leave the vault".into());
    }
    let resolved = real_root
        .join(relative)
        .canonicalize()
        .map_err(|e| format!("working directory is unavailable: {e}"))?;
    if !resolved.starts_with(&real_root) {
        return Err("working directory resolves outside the vault".into());
    }
    if !resolved.is_dir() {
        return Err("working directory is not a directory".into());
    }
    Ok(resolved)
}
