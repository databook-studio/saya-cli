//! Swap the running binary for a new one without a half-written state.
use super::UpdateError;
use std::{fs, io::Write, path::Path};

/// `rename_aside` is the Windows strategy: a running `.exe` cannot be
/// overwritten but can be renamed, so the old file moves to `<name>.old`
/// before the new one takes its name. Elsewhere one rename replaces it. The new
/// bytes are fully written beside the target first, so a failed write never
/// touches the installed binary.
pub(crate) fn replace(target: &Path, new: &[u8], rename_aside: bool) -> Result<(), UpdateError> {
    let fail =
        |error: std::io::Error| UpdateError::Replace(format!("{}: {error}", target.display()));
    let dir = target
        .parent()
        .ok_or_else(|| UpdateError::Replace("no install directory".into()))?;
    let staged = dir.join(format!(".saya.new.{}", std::process::id()));
    if let Err(error) = write_executable(&staged, new) {
        let _ = fs::remove_file(&staged);
        return Err(fail(error));
    }
    let swapped = if rename_aside {
        swap_aside(target, &staged)
    } else {
        fs::rename(&staged, target)
    };
    if let Err(error) = swapped {
        let _ = fs::remove_file(&staged);
        return Err(fail(error));
    }
    Ok(())
}

fn write_executable(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

fn swap_aside(target: &Path, staged: &Path) -> std::io::Result<()> {
    let mut aside = target.as_os_str().to_owned();
    aside.push(".old");
    let aside = std::path::PathBuf::from(aside);
    let _ = fs::remove_file(&aside);
    fs::rename(target, &aside)?;
    if let Err(error) = fs::rename(staged, target) {
        let _ = fs::rename(&aside, target);
        return Err(error);
    }
    Ok(())
}
