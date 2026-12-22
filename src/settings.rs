//! What the user can configure, kept as JSON in the profile.

use crate::tab::ZOOM_STEPS;
use crate::text::{self, Language};
use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use url::Url;

const FILE: &str = "settings.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

/// Both may ask for proof that there is a person behind. DuckDuckGo's Lite version does it with a
/// plain form, without the JavaScript that the engine does not run yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchEngine {
    #[default]
    // The one there was before: without this, the whole file would be taken for a broken one.
    #[serde(alias = "startpage")]
    DuckDuckGo,
    Brave,
    Custom,
}

const DUCKDUCKGO: &str = "https://lite.duckduckgo.com/lite/?q=%s";
const BRAVE: &str = "https://search.brave.com/search?q=%s";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    pub theme: ThemeChoice,
    /// Whether the sidebar starts pinned. It starts hidden otherwise.
    pub sidebar_pinned: bool,
    /// The same for the bookmark bar, at the other side.
    pub bookmark_bar_pinned: bool,
    pub default_zoom: f32,
    pub search: SearchEngine,
    /// The URL of the custom engine, with `%s` where the query goes.
    pub custom_search: String,
    /// Empty for the system's downloads folder.
    pub download_dir: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::default(),
            theme: ThemeChoice::default(),
            sidebar_pinned: false,
            bookmark_bar_pinned: false,
            default_zoom: 1.0,
            search: SearchEngine::default(),
            custom_search: String::new(),
            download_dir: String::new(),
        }
    }
}

impl Settings {
    /// Reads the settings of `profile`. A missing or broken file means the defaults: a typo in it
    /// must not keep the browser from starting.
    pub fn load(profile: &Path) -> Self {
        let path = profile.join(FILE);
        let mut settings: Self = match std::fs::read(&path) {
            Ok(json) => serde_json::from_slice(&json).unwrap_or_else(|e| {
                log::warn!("{}: {e}; se usan los ajustes por defecto", path.display());
                Self::default()
            }),
            Err(_) => Self::default(),
        };
        if !ZOOM_STEPS.contains(&settings.default_zoom) {
            settings.default_zoom = 1.0;
        }
        settings
    }

    pub fn save(&self, profile: &Path) -> Result<()> {
        let path = profile.join(FILE);
        // Through another file, so that a crash halfway does not leave half the settings.
        let partial = path.with_extension("json.new");
        std::fs::write(&partial, serde_json::to_vec_pretty(self)?)
            .and_then(|()| std::fs::rename(&partial, &path))
            .with_context(|| text::cannot_save(path.display()))
    }

    /// The URL searches go to, with `%s` where the query goes.
    pub fn search_template(&self) -> &str {
        match self.search {
            SearchEngine::Brave => BRAVE,
            SearchEngine::Custom if valid_template(&self.custom_search) => self.custom_search.trim(),
            SearchEngine::DuckDuckGo | SearchEngine::Custom => DUCKDUCKGO,
        }
    }

    /// The chosen downloads folder, or `None` if there is none or it does not exist.
    pub fn custom_download_dir(&self) -> Option<PathBuf> {
        let chosen = self.download_dir.trim();
        let dir = match chosen.strip_prefix("~/") {
            Some(rest) => dirs::home_dir()?.join(rest),
            None => PathBuf::from(chosen),
        };
        (dir.is_absolute() && dir.is_dir()).then_some(dir)
    }

    /// Where downloads are saved.
    pub fn downloads(&self) -> Option<PathBuf> {
        self.custom_download_dir()
            .or_else(dirs::download_dir)
            .or_else(dirs::home_dir)
    }
}

/// `%s` has to be the value of a parameter, because the home page sends it from a form.
pub fn valid_template(template: &str) -> bool {
    Url::parse(template.trim()).is_ok_and(|url| {
        matches!(url.scheme(), "http" | "https") && url.query_pairs().filter(|(_, value)| value == "%s").count() == 1
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_profile(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("oligisto-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn settings_survive_a_restart() {
        let dir = temp_profile("settings");
        assert_eq!(Settings::load(&dir), Settings::default());
        let settings = Settings {
            theme: ThemeChoice::Dark,
            language: Language::Chinese,
            sidebar_pinned: true,
            bookmark_bar_pinned: true,
            default_zoom: 1.25,
            ..Default::default()
        };
        settings.save(&dir).unwrap();
        assert_eq!(Settings::load(&dir), settings);

        // An older file without every field, and one with a zoom that does not exist.
        std::fs::write(dir.join(FILE), r#"{"search":"brave","default_zoom":7.0}"#).unwrap();
        let loaded = Settings::load(&dir);
        assert_eq!((loaded.search, loaded.default_zoom), (SearchEngine::Brave, 1.0));

        // The search engine that is gone does not take the rest of the settings with it.
        std::fs::write(dir.join(FILE), r#"{"search":"startpage","theme":"dark"}"#).unwrap();
        let loaded = Settings::load(&dir);
        assert_eq!(
            (loaded.search, loaded.theme),
            (SearchEngine::DuckDuckGo, ThemeChoice::Dark)
        );

        std::fs::write(dir.join(FILE), "{").unwrap();
        assert_eq!(Settings::load(&dir), Settings::default());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_wrong_custom_engine_is_not_used() {
        assert!(valid_template("https://a.test/find?lang=es&q=%s"));
        for wrong in [
            "",
            "a.test?q=%s",
            "https://a.test/%s",
            "https://a.test/?q=",
            "file:///x?q=%s",
        ] {
            assert!(!valid_template(wrong), "{wrong}");
        }
        let mut settings = Settings {
            search: SearchEngine::Custom,
            ..Default::default()
        };
        assert_eq!(settings.search_template(), DUCKDUCKGO);
        settings.custom_search = " https://a.test/?q=%s ".into();
        assert_eq!(settings.search_template(), "https://a.test/?q=%s");
        assert!(valid_template(DUCKDUCKGO) && valid_template(BRAVE));
    }

    #[test]
    fn only_existing_folders_get_downloads() {
        let dir = temp_profile("downloads");
        let with = |path: &str| Settings {
            download_dir: path.into(),
            ..Default::default()
        };
        assert_eq!(with(dir.to_str().unwrap()).custom_download_dir(), Some(dir.clone()));
        for wrong in ["", "relative", "/does/not/exist"] {
            assert_eq!(with(wrong).custom_download_dir(), None, "{wrong}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
