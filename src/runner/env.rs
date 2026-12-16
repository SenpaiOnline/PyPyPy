use std::env;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

pub(super) fn resolve_python_env(script_path: &Path) -> (PathBuf, PathBuf) {
    let virtual_env = env::var_os("VIRTUAL_ENV");
    resolve_python_env_with_var(script_path, virtual_env.as_deref())
}

fn resolve_python_env_with_var(
    script_path: &Path,
    virtual_env: Option<&OsStr>,
) -> (PathBuf, PathBuf) {
    let script_dir = script_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .or_else(|| env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));

    for ancestor in script_dir.ancestors() {
        for venv_dir_name in [".venv", "venv"] {
            let candidate = venv_python_path(&ancestor.join(venv_dir_name));
            if candidate.is_file() {
                return (candidate, ancestor.to_path_buf());
            }
        }
    }

    if let Some(venv) = virtual_env {
        let candidate = venv_python_path(Path::new(venv));
        if candidate.is_file() {
            return (candidate, script_dir);
        }
    }

    let fallback = if cfg!(windows) { "python" } else { "python3" };
    (PathBuf::from(fallback), script_dir)
}

fn venv_python_path(venv_root: &Path) -> PathBuf {
    if cfg!(windows) {
        venv_root.join("Scripts").join("python.exe")
    } else {
        venv_root.join("bin").join("python")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn touch_fake_venv(venv_root: &Path) -> PathBuf {
        let bin = venv_python_path(venv_root);
        fs::create_dir_all(bin.parent().unwrap()).unwrap();
        fs::write(&bin, "").unwrap();
        bin
    }

    #[test]
    fn discovers_venv_in_ancestor_directory() {
        let root = tempdir().unwrap();
        let expected_python = touch_fake_venv(&root.path().join(".venv"));
        let nested_script = root.path().join("pkg").join("sub").join("tasks.py");
        fs::create_dir_all(nested_script.parent().unwrap()).unwrap();

        let (python, cwd) = resolve_python_env_with_var(&nested_script, None);

        assert_eq!(python, expected_python);
        assert_eq!(cwd, root.path());
    }

    #[test]
    fn uses_virtual_env_var_when_no_local_venv_exists() {
        let project = tempdir().unwrap();
        let external_venv = tempdir().unwrap();
        let expected_python = touch_fake_venv(external_venv.path());
        let script = project.path().join("script.py");

        let (python, cwd) =
            resolve_python_env_with_var(&script, Some(external_venv.path().as_os_str()));

        assert_eq!(python, expected_python);
        assert_eq!(cwd, project.path());
    }

    #[test]
    fn falls_back_to_system_python() {
        let project = tempdir().unwrap();
        let script = project.path().join("script.py");

        let (python, cwd) = resolve_python_env_with_var(&script, None);

        let expected_name = if cfg!(windows) { "python" } else { "python3" };
        assert_eq!(python, PathBuf::from(expected_name));
        assert_eq!(cwd, project.path());
    }
}
