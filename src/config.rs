use std::{
    fmt, fs,
    io::Write,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

const MAX_CONFIG_BYTES: u64 = 16 * 1024;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClientConfig {
    pub version: u32,
    pub manager_url: String,
    #[serde(default)]
    pub token: String,
}

impl fmt::Debug for ClientConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ClientConfig")
            .field("version", &self.version)
            .field("manager_url", &self.manager_url)
            .field(
                "token",
                &if self.token.is_empty() {
                    "<empty>"
                } else {
                    "<redacted>"
                },
            )
            .finish()
    }
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            version: 1,
            manager_url: "http://127.0.0.1:8080".into(),
            token: String::new(),
        }
    }
}

impl ClientConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1 {
            return Err("Unsupported client configuration; sign in again".into());
        }
        if self.manager_url.is_empty() || self.manager_url.len() > 4096 {
            return Err("Manager URL must contain 1–4096 bytes".into());
        }
        if self.token.len() > 4096 {
            return Err("User token exceeds 4096 bytes".into());
        }
        if self.token.chars().any(char::is_control) {
            return Err("User token contains a control character".into());
        }
        Ok(())
    }

    pub fn load() -> Result<Self, String> {
        let path = config_path()?;
        if !path.exists() {
            return Ok(Self::default());
        }
        Self::load_from(&path)
    }

    pub fn load_from(path: &Path) -> Result<Self, String> {
        if fs::metadata(path)
            .map_err(|error| format!("Cannot inspect {}: {error}", path.display()))?
            .len()
            > MAX_CONFIG_BYTES
        {
            return Err("Client configuration exceeds 16 KiB".into());
        }
        let bytes = fs::read(path).map_err(|error| format!("Cannot read {}: {error}", path.display()))?;
        let config: Self = serde_json::from_slice(&bytes)
            .map_err(|error| format!("Invalid client configuration: {error}"))?;
        config.validate()?;
        Ok(config)
    }

    /// Save through the same XDG dotfile used by the BGFM CLI. No token is
    /// printed, logged, copied into job data, or included in GUI diagnostics.
    pub fn save(&self) -> Result<PathBuf, String> {
        self.validate()?;
        if self.token.is_empty() {
            return Err("A user token is required".into());
        }
        let path = config_path()?;
        self.save_to(&path)?;
        Ok(path)
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let parent = path
            .parent()
            .ok_or_else(|| "Client configuration path has no parent".to_string())?;
        fs::create_dir_all(parent).map_err(|error| format!("Cannot create {}: {error}", parent.display()))?;
        restrict_directory(parent)?;

        let temporary = parent.join(format!(".config.json.{}.tmp", Uuid::new_v4()));
        let result = (|| {
            let mut options = fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options
                .open(&temporary)
                .map_err(|error| format!("Cannot create private configuration: {error}"))?;
            let bytes = serde_json::to_vec_pretty(self)
                .map_err(|error| format!("Cannot encode configuration: {error}"))?;
            file.write_all(&bytes)
                .and_then(|()| file.write_all(b"\n"))
                .and_then(|()| file.sync_all())
                .map_err(|error| format!("Cannot write client configuration: {error}"))?;
            fs::rename(&temporary, path)
                .map_err(|error| format!("Cannot atomically replace client config: {error}"))?;
            restrict_file(path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result
    }

    pub fn logout() -> Result<PathBuf, String> {
        let path = config_path()?;
        if path.exists() {
            fs::remove_file(&path).map_err(|error| format!("Cannot remove client configuration: {error}"))?;
        }
        Ok(path)
    }
}

pub fn config_path() -> Result<PathBuf, String> {
    config_path_from(std::env::var_os("XDG_CONFIG_HOME"), std::env::var_os("HOME"))
}

fn config_path_from(
    xdg: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> Result<PathBuf, String> {
    let root = match xdg {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => PathBuf::from(
            home.ok_or_else(|| "HOME is not set; cannot locate the managed BGFM configuration".to_string())?,
        )
        .join(".config"),
    };
    if !root.is_absolute() {
        return Err("XDG_CONFIG_HOME must be an absolute path".into());
    }
    Ok(root.join("bgfm").join("config.json"))
}

#[cfg(unix)]
fn restrict_directory(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
        .map_err(|error| format!("Cannot protect {}: {error}", path.display()))
}

#[cfg(not(unix))]
fn restrict_directory(_path: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(unix)]
fn restrict_file(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        .map_err(|error| format!("Cannot protect {}: {error}", path.display()))
}

#[cfg(not(unix))]
fn restrict_file(_path: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_honors_absolute_xdg_root_and_falls_back_to_home() {
        let xdg = config_path_from(Some("/tmp/bgfm-xdg".into()), Some("/home/test".into())).unwrap();
        assert_eq!(xdg, Path::new("/tmp/bgfm-xdg/bgfm/config.json"));
        let home = config_path_from(None, Some("/home/test".into())).unwrap();
        assert_eq!(home, Path::new("/home/test/.config/bgfm/config.json"));
        assert!(config_path_from(Some("relative".into()), None).is_err());
    }

    #[test]
    fn config_round_trip_is_private_and_atomic() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("bgfm/config.json");
        let config = ClientConfig {
            version: 1,
            manager_url: "https://manager.example.test".into(),
            token: "token-without-newline".into(),
        };
        config.save_to(&path).unwrap();
        let diagnostic = format!("{config:?}");
        assert!(!diagnostic.contains(&config.token));
        assert_eq!(ClientConfig::load_from(&path).unwrap(), config);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
            assert_eq!(
                fs::metadata(path.parent().unwrap()).unwrap().permissions().mode() & 0o777,
                0o700
            );
        }
        assert!(
            directory
                .path()
                .join("bgfm")
                .read_dir()
                .unwrap()
                .all(|entry| !entry.unwrap().file_name().to_string_lossy().ends_with(".tmp"))
        );
    }

    #[test]
    fn malformed_or_oversized_configuration_is_rejected() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.json");
        fs::write(&path, b"{\"version\":2}").unwrap();
        assert!(ClientConfig::load_from(&path).is_err());
        fs::write(&path, vec![b' '; MAX_CONFIG_BYTES as usize + 1]).unwrap();
        assert!(ClientConfig::load_from(&path).is_err());
    }
}
