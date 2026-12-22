use std::path::Path;

/// Tighten the process umask before Tauri, WebKit, or any sidecar creates
/// files. On Unix this makes new app data, logs, and downloaded audio owned by
/// the current user only.
pub fn set_restrictive_umask() {
    #[cfg(unix)]
    unsafe {
        libc::umask(0o077);
    }
}

pub fn create_private_dir(path: &Path) -> std::io::Result<()> {
    #[allow(unused_mut)]
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)?;
    harden_dir(path);
    Ok(())
}

pub fn harden_dir(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(metadata) = std::fs::metadata(path) {
            let mut permissions = metadata.permissions();
            permissions.set_mode(0o700);
            let _ = std::fs::set_permissions(path, permissions);
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

pub fn harden_file(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(metadata) = std::fs::metadata(path) {
            let mut permissions = metadata.permissions();
            permissions.set_mode(0o600);
            let _ = std::fs::set_permissions(path, permissions);
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

pub fn harden_dir_files(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.path().is_file() {
            harden_file(&entry.path());
        }
    }
}

/// Walk app-owned data (including WebKit caches) and tighten every regular
/// file and directory. Symlinks are skipped so this cannot chmod a target
/// outside the app data tree.
pub fn harden_tree(path: &Path) {
    harden_dir(path);
    let Ok(entries) = std::fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            harden_tree(&entry.path());
        } else if file_type.is_file() {
            harden_file(&entry.path());
        }
    }
}

/// Write a state file with owner-only permissions. Existing files are
/// tightened after the write as well, because `OpenOptions::mode` only applies
/// when the file is created.
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;

    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }

    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all().ok();
    drop(file);
    harden_file(path);
    Ok(())
}


/// Free bytes available to the current user on the filesystem containing
/// `path` (or its nearest existing ancestor).
pub fn available_space(path: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let existing = nearest_existing(path)?;
        let c_path = CString::new(existing.as_os_str().as_bytes()).ok()?;
        let mut stats: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c_path.as_ptr(), &mut stats) } != 0 {
            return None;
        }
        Some(stats.f_bavail as u64 * stats.f_frsize as u64)
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let existing = nearest_existing(path)?;
        let wide: Vec<u16> = existing
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut available = 0u64;
        let ok = unsafe {
            windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut available,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(available)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        None
    }
}

fn nearest_existing(path: &Path) -> Option<std::path::PathBuf> {
    let mut current = path.to_path_buf();
    loop {
        if current.exists() {
            return Some(current);
        }
        if !current.pop() {
            return None;
        }
    }
}

/// Validate a user-selected download directory: reject system locations,
/// create it, and prove it is writable before saving settings.
pub fn validate_download_dir(path: &Path) -> Result<(), String> {
    if path.as_os_str().is_empty() {
        return Err("Choose a download folder.".to_string());
    }
    std::fs::create_dir_all(path)
        .map_err(|error| format!("Could not create that download folder: {error}"))?;
    let canonical = std::fs::canonicalize(path)
        .map_err(|error| format!("Could not open that download folder: {error}"))?;

    #[cfg(unix)]
    {
        for denied in [
            "/", "/etc", "/usr", "/bin", "/sbin", "/boot", "/dev", "/proc", "/sys", "/lib",
            "/lib64", "/run", "/var",
        ] {
            let denied_path = Path::new(denied);
            let blocked = if denied == "/" {
                canonical == denied_path
            } else {
                canonical.starts_with(denied_path)
            };
            if blocked {
                return Err("Choose a folder inside your home or a removable drive, not a system folder.".to_string());
            }
        }
    }
    #[cfg(windows)]
    {
        let text = canonical.to_string_lossy().to_ascii_lowercase();
        for denied in [
            "c:\\windows",
            "c:\\program files",
            "c:\\program files (x86)",
            "c:\\programdata",
        ] {
            if text == denied || text.starts_with(&format!("{denied}\\")) {
                return Err("Choose a folder inside your user profile or a removable drive, not a system folder.".to_string());
            }
        }
    }

    let probe = canonical.join(format!(".audioharbor-write-test-{}", std::process::id()));
    std::fs::write(&probe, b"ok")
        .map_err(|error| format!("That download folder is not writable: {error}"))?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_available_space_for_an_existing_directory() {
        let space = available_space(&std::env::temp_dir());
        assert!(space.is_some_and(|bytes| bytes > 0));
    }

    #[test]
    fn rejects_system_download_directories() {
        assert!(validate_download_dir(Path::new("/etc")).is_err());
        assert!(validate_download_dir(Path::new("/usr/bin")).is_err());
    }

    #[test]
    fn accepts_and_write_tests_a_normal_directory() {
        let dir = std::env::temp_dir().join(format!(
            "audioharbor-dir-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(validate_download_dir(&dir).is_ok());
        assert!(dir.is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
