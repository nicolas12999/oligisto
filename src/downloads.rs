//! Descargas: el motor las ofrece y aquí se deciden, se nombran y se siguen.

use gosub_engine::events::{DownloadId, DownloadOfferId, EngineEvent, TabCommand};
use gosub_engine::tab::TabId;
use std::path::{Path, PathBuf};

pub enum State {
    /// El motor ya tiene la respuesta, y espera a que el usuario decida.
    Offered {
        offer: DownloadOfferId,
        url: String,
    },
    Running {
        received: u64,
    },
    Done {
        path: PathBuf,
    },
    Failed {
        error: String,
    },
}

pub struct Download {
    pub id: DownloadId,
    pub tab: TabId,
    pub name: String,
    pub host: String,
    pub total: Option<u64>,
    pub state: State,
}

#[derive(Default)]
pub struct Downloads {
    pub list: Vec<Download>,
    next_id: u64,
}

impl Downloads {
    /// Atiende los eventos de descargas. `false` si `event` es de otra cosa.
    pub fn on_event(&mut self, event: &EngineEvent) -> bool {
        match event {
            EngineEvent::DownloadRequested {
                tab_id,
                offer,
                url,
                suggested_filename,
                total_bytes,
                ..
            } => {
                self.next_id += 1;
                self.list.push(Download {
                    id: DownloadId(self.next_id),
                    tab: *tab_id,
                    name: safe_name(suggested_filename),
                    host: url.host_str().unwrap_or_default().to_string(),
                    total: *total_bytes,
                    state: State::Offered {
                        offer: *offer,
                        url: url.to_string(),
                    },
                });
            }
            EngineEvent::DownloadProgress {
                id,
                received_bytes,
                total_bytes,
                ..
            } => {
                if let Some(download) = self.find(*id) {
                    download.total = total_bytes.or(download.total);
                    download.state = State::Running {
                        received: *received_bytes,
                    };
                }
            }
            EngineEvent::DownloadFinished { id, path, .. } => self.finish(*id, State::Done { path: path.clone() }),
            EngineEvent::DownloadFailed { id, error, .. } => self.finish(*id, State::Failed { error: error.clone() }),
            EngineEvent::DownloadCancelled { id, .. } => self.list.retain(|d| d.id != *id),
            _ => return false,
        }
        true
    }

    /// Acepta la oferta y devuelve la orden que la guarda en `dir`.
    pub fn accept(&mut self, id: DownloadId, dir: &Path) -> Option<TabCommand> {
        let download = self.find(id)?;
        let State::Offered { offer, url } = &download.state else {
            return None;
        };
        let target_path = free_path(dir, &download.name);
        let command = TabCommand::StartDownload {
            id,
            url: url.clone(),
            target_path,
            offer: Some(*offer),
        };
        download.state = State::Running { received: 0 };
        Some(command)
    }

    pub fn remove(&mut self, id: DownloadId) {
        self.list.retain(|d| d.id != id);
    }

    /// Una pestaña cerrada se lleva sus ofertas y sus transferencias, no lo ya terminado.
    pub fn tab_closed(&mut self, tab: TabId) {
        self.list
            .retain(|d| d.tab != tab || matches!(d.state, State::Done { .. } | State::Failed { .. }));
    }

    fn find(&mut self, id: DownloadId) -> Option<&mut Download> {
        self.list.iter_mut().find(|d| d.id == id)
    }

    fn finish(&mut self, id: DownloadId, state: State) {
        if let Some(download) = self.find(id) {
            download.state = state;
        }
    }
}

/// El nombre que propone el servidor, reducido a uno que solo puede acabar en la carpeta de
/// descargas: sin rutas, sin caracteres de control y sin punto inicial, que lo ocultaría.
fn safe_name(suggested: &str) -> String {
    let base = suggested.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = base
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    // Los sistemas de archivos cuentan bytes (255); se deja sitio para el sufijo ` (n)`.
    let mut name = clean.trim().trim_start_matches('.').to_string();
    while name.len() > 200 {
        name.pop();
    }
    if name.is_empty() {
        "descarga".to_string()
    } else {
        name
    }
}

/// `dir/name`, o `dir/name (2)`... si ya existe: descargar nunca pisa un archivo.
fn free_path(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    if !path.exists() {
        return path;
    }
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    (2..)
        .map(|n| dir.join(format!("{stem} ({n}){extension}")))
        .find(|p| !p.exists())
        .unwrap_or(path)
}

pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "kB", "MB", "GB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1000.0 && unit < UNITS.len() - 1 {
        size /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{size:.1} {}", UNITS[unit]).replace('.', ",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_leave_the_folder() {
        assert_eq!(safe_name("../../.bashrc"), "bashrc");
        assert_eq!(safe_name("/etc/passwd"), "passwd");
        assert_eq!(safe_name("C:\\Windows\\x.exe"), "x.exe");
        assert_eq!(safe_name(".."), "descarga");
        assert_eq!(safe_name(""), "descarga");
        assert_eq!(safe_name("a\u{0}b\n.txt"), "ab.txt");
        assert_eq!(safe_name("informe final.pdf"), "informe final.pdf");
    }

    #[test]
    fn long_names_are_cut_on_a_char() {
        let name = safe_name(&"ñ".repeat(300));
        assert!(name.len() <= 200 && name.chars().all(|c| c == 'ñ'));
    }

    #[test]
    fn existing_files_are_kept() {
        let dir = std::env::temp_dir().join(format!("oxido-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(free_path(&dir, "a.txt"), dir.join("a.txt"));
        std::fs::write(dir.join("a.txt"), "").unwrap();
        assert_eq!(free_path(&dir, "a.txt"), dir.join("a (2).txt"));
        std::fs::write(dir.join("a (2).txt"), "").unwrap();
        assert_eq!(free_path(&dir, "a.txt"), dir.join("a (3).txt"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sizes() {
        assert_eq!(format_size(999), "999 B");
        assert_eq!(format_size(1_500), "1,5 kB");
        assert_eq!(format_size(2_340_000), "2,3 MB");
    }
}
