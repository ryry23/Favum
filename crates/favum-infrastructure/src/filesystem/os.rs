use super::{FsError, clean, valid};
use std::path::Path;

pub(crate) fn open_in_explorer(root: &Path, path: &Path) -> Result<(), FsError> {
    if !valid(root, path) || !clean(path) {
        return Err(FsError::ExplorerUnavailable);
    }
    #[cfg(windows)]
    {
        let windows = std::env::var_os("SystemRoot").ok_or(FsError::SystemRootMissing)?;
        let mut command = std::process::Command::new(Path::new(&windows).join("explorer.exe"));
        for arg in explorer_args(path)? {
            // explorer は /select, の直後の引用符だけをパスとして読む。空白を含むと通常の引数引用では外れる。
            if arg.as_encoded_bytes().starts_with(b"/select,") {
                std::os::windows::process::CommandExt::raw_arg(&mut command, arg);
            } else {
                command.arg(arg);
            }
        }
        command
            .spawn()
            .map(|_| ())
            .map_err(|e| FsError::ExplorerSpawnFailed(e.to_string()))
    }
    #[cfg(not(windows))]
    Err(FsError::ExplorerUnsupported)
}

pub(crate) fn launch_executable(root: &Path, path: &Path) -> Result<(), FsError> {
    if !valid(root, path) || !clean(path) || !crate::exe_icon::is_executable(path) {
        return Err(FsError::ExecutableUnavailable);
    }
    #[cfg(windows)]
    {
        let simplified = dunce::simplified(path);
        let mut command = std::process::Command::new(simplified);
        if let Some(parent) = simplified.parent() {
            command.current_dir(parent);
        }
        command
            .spawn()
            .map(|_| ())
            .map_err(|e| FsError::ExecutableSpawnFailed(e.to_string()))
    }
    #[cfg(not(windows))]
    Err(FsError::ExecutableUnsupported)
}

#[cfg(windows)]
pub(crate) fn explorer_args(path: &Path) -> Result<Vec<std::ffi::OsString>, FsError> {
    let path = dunce::simplified(path);
    if path.is_dir() {
        Ok(vec![path.as_os_str().to_os_string()])
    } else if path.is_file() {
        let mut select = std::ffi::OsString::from("/select,\"");
        select.push(path);
        select.push("\"");
        Ok(vec![select])
    } else {
        Err(FsError::ExplorerUnavailable)
    }
}
