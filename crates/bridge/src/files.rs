//! The app's files: yours only, and never half written.

use std::{fs, io::Write, path::Path};

/// 0600 for files, 0700 for folders, also ones made before with other permissions. Not on Windows, which has no such
/// modes; the app's folder lies in your profile there, closed to other users. As well as possible.
pub fn restrict(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if path.exists() && let Err(error) = fs::set_permissions(path, fs::Permissions::from_mode(mode)) {
            log::warn!("[app] could not restrict the permissions of {}: {error}", path.display());
        }
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
}

/// Written whole beside its place, then moved there: after a crash the old file is still the old one.
pub fn write_private(path: &Path, contents: &str) -> std::io::Result<()> {
    let mut name = path.as_os_str().to_owned();
    name.push(".tmp");
    let temporary = std::path::PathBuf::from(name);
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&temporary)?;
    file.write_all(contents.as_bytes())?;
    file.sync_all()?;
    restrict(&temporary, 0o600);
    fs::rename(&temporary, path)
}

/// A folder that is yours only (also one that was there with other permissions).
pub fn make_private_dir(dir: &Path) -> std::io::Result<()> {
    let mut make = std::fs::DirBuilder::new();
    make.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
    make.create(dir)?;
    restrict(dir, 0o700);
    Ok(())
}
