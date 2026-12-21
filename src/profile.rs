//! El perfil en disco: cookies, marcadores, historial y `localStorage`.

use anyhow::{anyhow, Context as _, Result};
use gosub_engine::cookies::{CookieStoreHandle, SqliteCookieStore};
use gosub_engine::places::{Bookmark, Places, SqlitePlaces, VisitedPage};
use gosub_engine::storage::{private_dir, FileLocalStore, InMemorySessionStore, PartitionPolicy, StorageService};
use gosub_engine::tab::TabId;
use gosub_engine::zone::ZoneServices;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// Marcadores e historial, sin las páginas que no se han podido cargar.
///
/// El motor anota cada página que termina de cargar, y la de error lo hace en la dirección que ha
/// fallado: sin esto quedaría como visitada, y con «No se puede conectar» por título.
#[derive(Debug)]
pub struct History {
    store: Box<dyn Places>,
    failing: Mutex<HashMap<TabId, String>>,
}

impl History {
    pub fn new(store: impl Places + 'static) -> Self {
        Self {
            store: Box::new(store),
            failing: Mutex::default(),
        }
    }

    /// `tab` va a cargar la página de error de `url`, o `None` si ya carga otra cosa.
    pub fn set_failing(&self, tab: TabId, url: Option<&str>) {
        let mut failing = self.failing.lock();
        match url {
            Some(url) => failing.insert(tab, url.to_string()),
            None => failing.remove(&tab),
        };
    }

    fn is_failing(&self, url: &str) -> bool {
        self.failing.lock().values().any(|u| u == url)
    }
}

impl Places for History {
    fn add_bookmark(&self, url: &str, title: &str) {
        self.store.add_bookmark(url, title);
    }

    fn remove_bookmark(&self, url: &str) {
        self.store.remove_bookmark(url);
    }

    fn is_bookmarked(&self, url: &str) -> bool {
        self.store.is_bookmarked(url)
    }

    fn bookmarks(&self) -> Vec<Bookmark> {
        self.store.bookmarks()
    }

    fn set_bookmark_favicon(&self, url: &str, favicon: &[u8]) -> bool {
        self.store.set_bookmark_favicon(url, favicon)
    }

    fn record_visit(&self, url: &str, title: &str) {
        if !self.is_failing(url) {
            self.store.record_visit(url, title);
        }
    }

    fn set_visit_title(&self, url: &str, title: &str) {
        if !self.is_failing(url) {
            self.store.set_visit_title(url, title);
        }
    }

    fn query_visited(&self, query: &str, limit: usize) -> Vec<VisitedPage> {
        self.store.query_visited(query, limit)
    }

    fn clear_history(&self) {
        self.store.clear_history();
    }
}

pub struct Profile {
    pub services: ZoneServices,
    pub history: Arc<History>,
}

impl Profile {
    /// Abre el perfil de `dir`, o el del usuario, y lo crea si no existe.
    pub fn open(dir: Option<PathBuf>) -> Result<Self> {
        let dir = match dir {
            Some(dir) => dir,
            None => dirs::data_dir()
                .ok_or_else(|| anyhow!("el sistema no indica dónde guardar los datos del usuario"))?
                .join("oxido-browser"),
        };
        // Solo para este usuario: aquí van las cookies de sesión.
        private_dir(&dir).with_context(|| format!("no se puede crear el perfil en {}", dir.display()))?;

        let cookies: CookieStoreHandle = SqliteCookieStore::new(dir.join("cookies.sqlite"))
            .map_err(|e| anyhow!("cookies: {e}"))?
            .into();
        let places = SqlitePlaces::new(dir.join("places.sqlite")).map_err(|e| anyhow!("historial: {e}"))?;
        let history = Arc::new(History::new(places));
        // Un `FileLocalStore` porque es el que el motor sirve desde su proceso aislado.
        let local = FileLocalStore::open(dir.join("local-storage")).context("localStorage")?;

        let services = ZoneServices {
            storage: Arc::new(StorageService::new(
                Arc::new(local),
                Arc::new(InMemorySessionStore::new()),
            )),
            cookie_store: Some(cookies),
            cookie_jar: None,
            partition_policy: PartitionPolicy::TopLevelOrigin,
            places: Some(history.clone()),
        };
        Ok(Self { services, history })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gosub_engine::places::MemoryPlaces;

    #[test]
    fn failed_pages_are_not_visits() {
        let history = History::new(MemoryPlaces::new());
        history.record_visit("https://a.test/", "A");

        let tab = TabId::new();
        history.set_failing(tab, Some("https://a.test/"));
        history.record_visit("https://a.test/", "No se puede conectar");
        history.set_visit_title("https://a.test/", "No se puede conectar");
        history.set_failing(tab, None);

        let visited = history.query_visited("", 10);
        assert_eq!(visited.len(), 1);
        assert_eq!((visited[0].title.as_str(), visited[0].visit_count), ("A", 1));

        history.record_visit("https://a.test/", "A");
        assert_eq!(history.query_visited("", 10)[0].visit_count, 2);
    }
}
