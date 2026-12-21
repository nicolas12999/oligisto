//! The user's profile: what is kept on disk between runs.

use crate::history::History;
use anyhow::{anyhow, Context as _, Result};
use gosub_engine::cookies::{CookieStoreHandle, SqliteCookieStore};
use gosub_engine::storage::{private_dir, FileLocalStore, InMemorySessionStore, PartitionPolicy, StorageService};
use gosub_engine::zone::ZoneServices;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const NAME: &str = "oligisto";
/// What the browser was called at first.
const OLD_NAME: &str = "oxido-browser";

pub struct Profile {
    pub dir: PathBuf,
    /// A private window: cookies, visits and site data stay in memory and go away with it.
    pub private: bool,
    pub services: ZoneServices,
    pub history: Arc<History>,
}

impl Profile {
    /// Opens the profile in `dir`, or in the user's data folder.
    pub fn open(dir: Option<PathBuf>, private: bool) -> Result<Self> {
        let dir = match dir {
            Some(dir) => dir,
            None => default_dir(
                &dirs::data_dir().ok_or_else(|| anyhow!("el sistema no indica dónde guardar los datos del usuario"))?,
            )?,
        };
        // For this user only: session cookies end up here.
        private_dir(&dir).with_context(|| format!("no se puede crear el perfil en {}", dir.display()))?;

        let history = Arc::new(History::open(&dir.join("places.sqlite"), private)?);
        let services = ZoneServices {
            partition_policy: PartitionPolicy::TopLevelOrigin,
            places: Some(history.clone()),
            // The rest of the default keeps everything in memory.
            ..if private {
                ZoneServices::default()
            } else {
                persistent_services(&dir)?
            }
        };
        Ok(Self {
            dir,
            private,
            services,
            history,
        })
    }
}

fn persistent_services(dir: &Path) -> Result<ZoneServices> {
    let cookies: CookieStoreHandle = SqliteCookieStore::new(dir.join("cookies.sqlite"))
        .map_err(|e| anyhow!("cookies: {e}"))?
        .into();
    // A `FileLocalStore` because it is the one the engine serves from its isolated process.
    let local = FileLocalStore::open(dir.join("local-storage")).context("localStorage")?;
    Ok(ZoneServices {
        storage: Arc::new(StorageService::new(
            Arc::new(local),
            Arc::new(InMemorySessionStore::new()),
        )),
        cookie_store: Some(cookies),
        ..Default::default()
    })
}

/// The profile folder inside `data`. One from before the browser changed its name is kept.
fn default_dir(data: &Path) -> Result<PathBuf> {
    let (dir, old) = (data.join(NAME), data.join(OLD_NAME));
    if !dir.exists() && old.is_dir() {
        std::fs::rename(&old, &dir).with_context(|| format!("no se puede mover el perfil de {}", old.display()))?;
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_profile_is_moved_once() {
        let data = std::env::temp_dir().join(format!("oligisto-profile-{}", std::process::id()));
        let (new, old) = (data.join(NAME), data.join(OLD_NAME));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("places.sqlite"), "a").unwrap();
        assert_eq!(default_dir(&data).unwrap(), new);
        assert!(!old.exists());
        assert_eq!(std::fs::read(new.join("places.sqlite")).unwrap(), b"a");

        // With both, neither is touched.
        std::fs::create_dir_all(&old).unwrap();
        assert_eq!(default_dir(&data).unwrap(), new);
        assert!(old.exists());
        std::fs::remove_dir_all(&data).unwrap();
    }
}
