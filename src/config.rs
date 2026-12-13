//! Persistent settings, saved as JSON in the OS config folder.
//! Writes are atomic (temp file + rename) and the file is readable only by
//! the user, because it is also where sign-in tokens live.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const APP_DIR_NAME: &str = "jbzdesktop";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Window size in logical pixels, restored on the next start.
    pub window: Option<(f32, f32)>,
    /// Top tab shown on start: 0 Główna, 1 Oczekujące, 2 Top.
    pub start_tab: usize,
    /// Last Top+ preset: 6h, 12h, 24h, 48h, 7d.
    pub top_preset: String,
    /// Enabled post types (`type[]` values); empty = all.
    pub types: Vec<String>,
    pub hide_politics: bool,
    /// Expanded działy in the sidebar, by slug.
    pub expanded: Vec<String>,
    /// The Działy menu as last seen on the site (it is longer when signed in).
    pub categories: Vec<crate::model::Category>,
    /// Session for the site. Empty when signed out.
    pub session: Session,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub user_name: String,
    /// jbzd.com.pl cookies (session, XSRF, remember-me). Never the password.
    pub cookies: std::collections::BTreeMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            window: None,
            start_tab: 0,
            top_preset: "24h".into(),
            types: Vec::new(),
            hide_politics: false,
            expanded: vec!["humor".into()],
            categories: Vec::new(),
            session: Session::default(),
        }
    }
}

/// Settings and sign-in: ~/Library/Application Support/<app>, ~/.config/<app>, %APPDATA%\<app>.
pub fn app_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join(APP_DIR_NAME)
}

/// Throwaway data (image cache): ~/Library/Caches/<app>, ~/.cache/<app>, %LOCALAPPDATA%\<app>.
pub fn cache_dir() -> PathBuf {
    dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join(APP_DIR_NAME)
}

fn path() -> PathBuf {
    app_dir().join("config.json")
}

impl Config {
    pub fn load() -> Self {
        std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let p = path();
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let Ok(json) = serde_json::to_string_pretty(self) else { return };
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
            }
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}
