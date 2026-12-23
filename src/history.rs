//! Bookmarks and visited pages.

use crate::text;
use anyhow::{Context as _, Result};
use gosub_engine::places::{Bookmark, MemoryPlaces, Places, SqlitePlaces, VisitedPage};
use gosub_engine::tab::TabId;
use parking_lot::Mutex;
use rusqlite::Connection;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

/// A visited page, as the history panel lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Visit {
    pub url: String,
    pub title: String,
    /// Today, yesterday or the date, in local time and as it is shown.
    pub day: String,
    /// `HH:MM`, in local time.
    pub time: String,
}

/// The engine's store, without the pages that could not be loaded.
///
/// The engine records every page that finishes loading, and an error page does so under the address
/// that failed: without this it would count as visited, titled "No se puede conectar".
#[derive(Debug)]
pub struct History {
    bookmarks: Arc<dyn Places>,
    visits: Arc<dyn Places>,
    /// Our own connection to the visits, for what [`Places`] does not offer: listing them by date
    /// and forgetting one. `None` in a private window, which has no history to show.
    db: Option<Mutex<Connection>>,
    /// What was forgotten in a private window: the engine's store in memory cannot delete one visit.
    forgotten: Mutex<HashSet<String>>,
    failing: Mutex<HashMap<TabId, String>>,
}

impl History {
    /// In a private window, `private`, bookmarks are the usual ones and visits stay in memory.
    pub fn open(path: &Path, private: bool) -> Result<Self> {
        let store: Arc<dyn Places> =
            Arc::new(SqlitePlaces::new(path.to_path_buf()).map_err(|e| anyhow::anyhow!("historial: {e}"))?);
        let (visits, db): (Arc<dyn Places>, _) = if private {
            (Arc::new(MemoryPlaces::new()), None)
        } else {
            let db = Connection::open(path).context("historial")?;
            (store.clone(), Some(Mutex::new(db)))
        };
        Ok(Self {
            bookmarks: store,
            visits,
            db,
            forgotten: Mutex::default(),
            failing: Mutex::default(),
        })
    }

    /// `tab` is about to load the error page of `url`, or `None` if it now loads something else.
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

    /// The latest `limit` visited pages, newest first.
    pub fn recent(&self, limit: usize) -> Vec<Visit> {
        let Some(db) = &self.db else { return Vec::new() };
        let read = |db: &Connection| -> rusqlite::Result<Vec<Visit>> {
            // SQLite knows the local time zone, which the standard library does not.
            let mut statement = db.prepare_cached(
                "SELECT url, title,
                        strftime('%H:%M', last_visit, 'unixepoch', 'localtime'),
                        date(last_visit, 'unixepoch', 'localtime'),
                        CAST(julianday(date('now', 'localtime'))
                             - julianday(date(last_visit, 'unixepoch', 'localtime')) AS INTEGER)
                 FROM visits ORDER BY last_visit DESC, url LIMIT ?1",
            )?;
            let visits = statement.query_map([limit as i64], |row| {
                Ok(Visit {
                    url: row.get(0)?,
                    title: row.get(1)?,
                    time: row.get(2)?,
                    day: day_name(&row.get::<_, String>(3)?, row.get(4)?),
                })
            })?;
            visits.collect()
        };
        read(&db.lock()).unwrap_or_else(|e| {
            log::warn!("no se puede leer el historial: {e}");
            Vec::new()
        })
    }

    pub fn forget(&self, url: &str) {
        let Some(db) = &self.db else {
            self.forgotten.lock().insert(url.to_string());
            return;
        };
        if let Err(e) = db.lock().execute("DELETE FROM visits WHERE url = ?1", [url]) {
            log::warn!("no se puede borrar del historial: {e}");
        }
    }
}

/// `date` is `YYYY-MM-DD`.
fn day_name(date: &str, days_ago: i64) -> String {
    match days_ago {
        0 => return text::today().into(),
        1 => return text::yesterday().into(),
        _ => {}
    }
    let mut parts = date.split('-').map(|part| part.parse::<usize>().ok());
    match (parts.next().flatten(), parts.next().flatten(), parts.next().flatten()) {
        (Some(year), Some(month @ 1..=12), Some(day)) => text::date(year, month, day),
        _ => date.to_string(),
    }
}

impl Places for History {
    fn add_bookmark(&self, url: &str, title: &str) {
        self.bookmarks.add_bookmark(url, title);
    }

    fn remove_bookmark(&self, url: &str) {
        self.bookmarks.remove_bookmark(url);
    }

    fn is_bookmarked(&self, url: &str) -> bool {
        self.bookmarks.is_bookmarked(url)
    }

    fn bookmarks(&self) -> Vec<Bookmark> {
        self.bookmarks.bookmarks()
    }

    fn set_bookmark_favicon(&self, url: &str, favicon: &[u8]) -> bool {
        self.bookmarks.set_bookmark_favicon(url, favicon)
    }

    fn record_visit(&self, url: &str, title: &str) {
        if !self.is_failing(url) {
            self.forgotten.lock().remove(url);
            self.visits.record_visit(url, title);
        }
    }

    fn set_visit_title(&self, url: &str, title: &str) {
        if !self.is_failing(url) {
            self.visits.set_visit_title(url, title);
        }
    }

    fn query_visited(&self, query: &str, limit: usize) -> Vec<VisitedPage> {
        let forgotten = self.forgotten.lock();
        let mut visited = self.visits.query_visited(query, limit + forgotten.len());
        visited.retain(|v| !forgotten.contains(&v.url));
        visited.truncate(limit);
        visited
    }

    fn clear_history(&self) {
        self.visits.clear_history();
        self.forgotten.lock().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A store in its own folder, deleted at the end of the test.
    struct Store(PathBuf);

    impl Store {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("oligisto-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn open(&self, private: bool) -> History {
            History::open(&self.0.join("places.sqlite"), private).unwrap()
        }
    }

    impl Drop for Store {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn failed_pages_are_not_visits() {
        let store = Store::new("failed");
        let history = store.open(false);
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

    /// Our queries depend on the engine's tables, so this fails if an update changes them.
    #[test]
    fn visits_are_listed_and_forgotten() {
        let store = Store::new("recent");
        let history = store.open(false);
        history.record_visit("https://a.test/", "A");
        history.record_visit("https://b.test/", "B");

        let recent = history.recent(10);
        assert_eq!(recent.len(), 2);
        assert!(recent.iter().all(|v| v.day == "Hoy" && v.time.len() == 5));
        assert_eq!(history.recent(1).len(), 1);

        history.forget("https://a.test/");
        let left = history.query_visited("", 10);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].url, "https://b.test/");
    }

    #[test]
    fn private_windows_share_bookmarks_and_leave_no_visits() {
        let store = Store::new("private");
        store.open(false).add_bookmark("https://a.test/", "A");

        let private = store.open(true);
        assert!(private.is_bookmarked("https://a.test/"));
        private.record_visit("https://secret.test/", "Secret");
        assert_eq!(private.query_visited("", 10).len(), 1);
        assert!(private.recent(10).is_empty());

        assert!(store.open(false).query_visited("", 10).is_empty());
    }

    #[test]
    fn private_visits_are_forgotten_until_the_next_one() {
        let store = Store::new("private-forget");
        let private = store.open(true);
        private.record_visit("https://a.test/", "A");
        private.record_visit("https://a.test/", "A");
        private.record_visit("https://b.test/", "B");

        private.forget("https://a.test/");
        // The one forgotten does not take up the place of another.
        let left = private.query_visited("", 1);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].url, "https://b.test/");

        private.record_visit("https://a.test/", "A");
        assert_eq!(private.query_visited("", 10).len(), 2);
    }

    #[test]
    fn days_have_names() {
        assert_eq!(day_name("2026-12-21", 0), "Hoy");
        assert_eq!(day_name("2026-12-20", 1), "Ayer");
        assert_eq!(day_name("2026-03-05", 9), "5 de marzo de 2026");
    }
}
