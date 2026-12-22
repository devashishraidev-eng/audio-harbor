use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use tauri::AppHandle;
use tauri_plugin_shell::{process::Command, ShellExt};

use crate::{error::AppError, services::engines::EngineProgram};

fn exe_name(name: &str) -> String {
    if cfg!(windows) && !name.ends_with(".exe") {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// Resolve a bundled sidecar path the same way tauri-plugin-shell does:
/// next to the app executable (or next to target/debug for test binaries).
pub fn sidecar_path(name: &str) -> Result<PathBuf, AppError> {
    let exe = std::env::current_exe()
        .map_err(|error| AppError::Engine(format!("Could not locate app executable: {error}")))?;
    let parent = exe
        .parent()
        .ok_or_else(|| AppError::Engine("App executable has no parent directory.".to_string()))?;
    let base = if parent.ends_with("deps") {
        parent.parent().unwrap_or(parent)
    } else {
        parent
    };
    let path = base.join(exe_name(name));
    if !path.is_file() {
        return Err(AppError::Engine(format!(
            "Bundled engine is missing: {}",
            path.display()
        )));
    }
    Ok(path)
}

fn binary_path(program: &EngineProgram) -> Result<PathBuf, AppError> {
    match program {
        EngineProgram::Sidecar(name) => sidecar_path(name),
        EngineProgram::Path(path) => {
            if path.is_file() {
                Ok(path.clone())
            } else {
                Err(AppError::Engine(format!(
                    "Engine binary is missing: {}",
                    path.display()
                )))
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub fn linux_bwrap_path() -> Option<PathBuf> {
    ["/usr/bin/bwrap", "/bin/bwrap"]
        .into_iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
}

#[cfg(target_os = "linux")]
pub fn linux_sandbox_args(program: &Path, writable: Option<&Path>) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![
        "--ro-bind".into(),
        "/".into(),
        "/".into(),
        "--dev".into(),
        "/dev".into(),
        "--proc".into(),
        "/proc".into(),
        "--tmpfs".into(),
        "/tmp".into(),
        "--unshare-pid".into(),
        "--unshare-ipc".into(),
        "--unshare-uts".into(),
        "--die-with-parent".into(),
    ];
    if let Some(dir) = writable {
        args.push("--bind".into());
        args.push(dir.as_os_str().to_os_string());
        args.push(dir.as_os_str().to_os_string());
    }
    args.push("--".into());
    args.push(program.as_os_str().to_os_string());
    args
}

#[cfg(target_os = "macos")]
fn macos_sandbox_exec() -> Option<PathBuf> {
    let path = PathBuf::from("/usr/bin/sandbox-exec");
    path.is_file().then_some(path)
}

#[cfg(target_os = "macos")]
fn macos_profile(writable: Option<&Path>) -> String {
    let mut profile = String::from(
        "(version 1)\n(allow default)\n(deny file-write* (subpath \"/\"))\n\
         (allow file-write* (subpath \"/dev\") (subpath \"/private/tmp\") (subpath \"/private/var/folders\"))",
    );
    if let Some(dir) = writable {
        let escaped = dir.display().to_string().replace('\\', "\\\\").replace('"', "\\\"");
        profile.push_str(&format!("\n(allow file-write* (subpath \"{escaped}\"))"));
    }
    profile
}

/// Build a shell-plugin command for an engine. On Linux with bubblewrap
/// available, run the engine in a new PID/IPC/UTS namespace with a read-only
/// root, writable `/tmp` tmpfs, and only the task workspace bind-mounted
/// writable. On macOS with sandbox-exec available, apply the same
/// write-confinement profile. Other platforms/binary combinations use the
/// normal OS user boundary.
pub fn command(
    app: &AppHandle,
    program: EngineProgram,
    writable: Option<&Path>,
) -> Result<Command, AppError> {
    let binary = binary_path(&program)?;

    #[cfg(target_os = "linux")]
    if let Some(bwrap) = linux_bwrap_path() {
        let mut command = app.shell().command(bwrap);
        command = command.args(linux_sandbox_args(&binary, writable));
        return Ok(command);
    }

    #[cfg(target_os = "macos")]
    if let Some(sandbox_exec) = macos_sandbox_exec() {
        let mut command = app.shell().command(sandbox_exec);
        command = command.args(["-p", &macos_profile(writable), "--"]).arg(binary);
        return Ok(command);
    }

    let _ = writable;
    match program {
        EngineProgram::Sidecar(name) => app
            .shell()
            .sidecar(name)
            .map_err(|error| AppError::Engine(format!("yt-dlp sidecar unavailable: {error}"))),
        EngineProgram::Path(path) => Ok(app.shell().command(path)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn bwrap_args_confine_writes_to_workspace() {
        let Some(bwrap) = linux_bwrap_path() else {
            return;
        };
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(format!(
            "audioharbor-sandbox-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let workspace = root.join("workspace");
        std::fs::create_dir_all(&workspace).unwrap();
        let outside = root.join("outside");
        let script = format!(
            "touch {}/inside && (touch {} 2>/dev/null && exit 9 || exit 0)",
            workspace.display(),
            outside.display()
        );
        let status = std::process::Command::new(&bwrap)
            .args(linux_sandbox_args(Path::new("/bin/sh"), Some(&workspace)))
            .args(["-c", &script])
            .status()
            .unwrap();
        assert!(status.success(), "sandbox command failed: {status:?}");
        assert!(workspace.join("inside").is_file());
        assert!(!outside.exists(), "sandbox leaked a write outside workspace");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn bwrap_args_include_read_only_root_and_workspace_bind() {
        let args = linux_sandbox_args(Path::new("/usr/bin/tool"), Some(Path::new("/tmp/work")));
        let joined = args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(joined.contains("--ro-bind / /"));
        assert!(joined.contains("--unshare-pid"));
        assert!(joined.contains("--bind /tmp/work /tmp/work"));
        assert!(joined.ends_with("-- /usr/bin/tool"));
    }
}
