//! El navegador: sus pestañas, los eventos del motor y los atajos de teclado. Lo que se dibuja
//! está en [`ui`].

mod ui;

use crate::address::{self, HOME};
use crate::downloads::Downloads;
use crate::engine::Engine;
use crate::profile::Profile;
use crate::tab::{decode_favicon, ErrorPage, Tab};
use anyhow::{anyhow, Result};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use gosub_engine::events::{EngineEvent, LoadError, NavigationEvent, TabCommand};
use gosub_engine::places::{Bookmark, Places as _};
use gosub_engine::tab::TabId;
use std::time::{Duration, Instant};

const NOTICE_TIME: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Focus {
    Address,
    Page,
}

pub struct Browser {
    engine: Engine,
    tabs: Vec<Tab>,
    active: usize,
    /// Direcciones de las pestañas cerradas, para reabrirlas.
    closed: Vec<String>,
    /// Copia de los marcadores: se dibujan en cada fotograma y están en SQLite.
    bookmarks: Vec<Bookmark>,
    downloads: Downloads,
    suggestions: ui::Suggestions,
    /// A dónde llevar el teclado en el próximo fotograma.
    focus: Option<Focus>,
    /// El hueco de la página en el último fotograma, en puntos.
    page_size: egui::Vec2,
    notice: Option<(String, Instant)>,
    window_title: String,
}

impl Browser {
    pub fn new(cc: &eframe::CreationContext, profile: Profile, urls: Vec<String>) -> Result<Self> {
        let render_state = cc
            .wgpu_render_state
            .as_ref()
            .ok_or_else(|| anyhow!("eframe no está usando wgpu"))?;
        // Ctrl + y Ctrl - amplían la página, no la interfaz.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);

        let engine = Engine::start(&cc.egui_ctx, render_state, profile)?;
        let bookmarks = engine.history().bookmarks();
        let mut browser = Self {
            engine,
            tabs: Vec::new(),
            active: 0,
            closed: Vec::new(),
            bookmarks,
            downloads: Downloads::default(),
            suggestions: ui::Suggestions::default(),
            focus: None,
            page_size: egui::vec2(1024.0, 640.0),
            notice: None,
            window_title: String::new(),
        };
        for url in urls.iter().filter_map(|u| address::resolve(u)) {
            browser.open_tab(url, true);
        }
        if browser.tabs.is_empty() {
            browser.new_tab();
        }
        if browser.tabs.is_empty() {
            return Err(anyhow!("no se ha podido abrir ninguna pestaña"));
        }
        Ok(browser)
    }

    fn tab(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    fn index_of(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|t| t.id() == id)
    }

    fn notify(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Instant::now()));
    }

    // ── Pestañas ────────────────────────────────────────────────────────────

    /// Abre `url` en una pestaña nueva, a la derecha de la actual.
    fn open_tab(&mut self, url: String, activate: bool) {
        let (width, height) = (self.page_size.x as u32, self.page_size.y as u32);
        let engine_tab = match self.engine.open_tab(width, height) {
            Ok(tab) => tab,
            Err(e) => return self.notify(e.to_string()),
        };
        let mut tab = Tab::new(engine_tab);
        tab.navigate(url);
        let at = (self.active + 1).min(self.tabs.len());
        self.tabs.insert(at, tab);
        if activate {
            self.activate(at);
        }
    }

    fn new_tab(&mut self) {
        self.open_tab(HOME.to_string(), true);
        self.focus = Some(Focus::Address);
    }

    fn activate(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        if index != self.active {
            if let Some(previous) = self.tabs.get(self.active) {
                previous.set_visible(false);
            }
        }
        self.active = index;
        self.tabs[index].set_visible(true);
        self.suggestions.close();
        self.focus = Some(Focus::Page);
    }

    fn close_tab(&mut self, index: usize, ctx: &egui::Context, frame: &eframe::Frame) {
        if index >= self.tabs.len() {
            return;
        }
        let mut tab = self.tabs.remove(index);
        tab.free_texture(frame);
        self.downloads.tab_closed(tab.id());
        self.engine.history().set_failing(tab.id(), None);
        self.engine.close_tab(tab.id());
        if !address::display(&tab.url).is_empty() {
            self.closed.push(tab.url);
        }

        if self.tabs.is_empty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            // La ventana todavía dibuja algún fotograma, y necesita una pestaña.
            self.active = 0;
            self.open_tab(HOME.to_string(), true);
            return;
        }
        // Al cerrar la actual ocupa su sitio la de su derecha, o la última.
        let next = if index < self.active {
            self.active - 1
        } else {
            self.active.min(self.tabs.len() - 1)
        };
        let was_active = index == self.active;
        self.active = next;
        if was_active {
            self.activate(next);
        }
    }

    fn reopen_tab(&mut self) {
        if let Some(url) = self.closed.pop() {
            self.open_tab(url, true);
        }
    }

    /// Sustituye una pestaña que ha dejado de funcionar por otra en la misma dirección.
    fn revive(&mut self, index: usize, frame: &eframe::Frame) {
        let (width, height) = (self.page_size.x as u32, self.page_size.y as u32);
        match self.engine.open_tab(width, height) {
            Ok(engine_tab) => {
                let url = self.tabs[index].url.clone();
                let mut old = std::mem::replace(&mut self.tabs[index], Tab::new(engine_tab));
                old.free_texture(frame);
                self.engine.close_tab(old.id());
                self.tabs[index].navigate(url);
            }
            Err(e) => self.notify(e.to_string()),
        }
    }

    // ── Navegación ──────────────────────────────────────────────────────────

    fn go(&mut self, input: &str) {
        if let Some(url) = address::resolve(input) {
            self.tab().navigate(url);
        }
        self.suggestions.close();
        self.focus = Some(Focus::Page);
    }

    fn is_bookmarked(&self, url: &str) -> bool {
        self.bookmarks.iter().any(|b| b.url == url)
    }

    fn toggle_bookmark(&mut self) {
        let tab = &self.tabs[self.active];
        if address::display(&tab.url).is_empty() || tab.error_page != ErrorPage::None {
            return;
        }
        if self.is_bookmarked(&tab.url) {
            self.engine.history().remove_bookmark(&tab.url);
        } else {
            self.engine.history().add_bookmark(&tab.url, tab.label());
        }
        self.bookmarks = self.engine.history().bookmarks();
    }

    fn remove_bookmark(&mut self, url: &str) {
        self.engine.history().remove_bookmark(url);
        self.bookmarks = self.engine.history().bookmarks();
    }

    // ── Eventos del motor ───────────────────────────────────────────────────

    fn drain_events(&mut self, ctx: &egui::Context) {
        while let Some(event) = self.engine.next_event() {
            if !self.downloads.on_event(&event) {
                self.on_event(event, ctx);
            }
        }
    }

    fn on_event(&mut self, event: EngineEvent, ctx: &egui::Context) {
        match event {
            EngineEvent::Navigation { tab_id, event } => {
                if let Some(index) = self.index_of(tab_id) {
                    self.on_navigation(index, event);
                }
            }
            EngineEvent::TitleChanged { tab_id, title } => self.with(tab_id, |tab| tab.title = title),
            EngineEvent::HoverUrl { tab_id, url } => self.with(tab_id, |tab| {
                tab.hover_url = url.and_then(|href| address::link_target(&tab.url, &href));
            }),
            EngineEvent::CursorChanged { tab_id, cursor } => self.with(tab_id, |tab| tab.cursor = cursor),
            EngineEvent::FocusChanged { tab_id, editable, .. } => self.with(tab_id, |tab| tab.editable = editable),
            EngineEvent::HitTestResult { tab_id, token, hit } => self.with(tab_id, |tab| tab.set_hit(token, hit)),
            EngineEvent::FavIconChanged { tab_id, favicon } => {
                let texture = decode_favicon(&favicon)
                    .map(|icon| ctx.load_texture("favicon", icon, egui::TextureOptions::LINEAR));
                self.with(tab_id, |tab| tab.favicon = texture);
            }
            EngineEvent::ClipboardWrite { text, .. } => ctx.copy_text(text),
            EngineEvent::PasteRequested { .. } => ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste),
            EngineEvent::FormInvalid { message, .. } => self.notify(message),
            EngineEvent::PickerRequested { tab_id, .. } => {
                self.with(tab_id, |tab| tab.send(TabCommand::PickerClosed));
                self.notify("Los selectores de fecha y color todavía no están disponibles");
            }
            EngineEvent::TabCrashed { tab_id, error, .. } => {
                log::error!("la pestaña {tab_id:?} ha dejado de funcionar: {error}");
                self.with(tab_id, |tab| {
                    tab.loading = false;
                    tab.crashed = Some(error);
                });
            }
            EngineEvent::RendererCrashed { site, error, .. } => {
                log::error!("el proceso que pinta {site} ha fallado: {error}");
                self.notify(format!("Ha fallado el proceso que muestra {site}. Recarga la página."));
            }
            _ => {}
        }
    }

    fn with(&mut self, id: TabId, f: impl FnOnce(&mut Tab)) {
        if let Some(index) = self.index_of(id) {
            f(&mut self.tabs[index]);
        }
    }

    fn on_navigation(&mut self, index: usize, event: NavigationEvent) {
        let editing = index == self.active && self.suggestions.editing;
        let tab = &mut self.tabs[index];
        match event {
            NavigationEvent::Started { nav_id, .. } => {
                tab.loading = true;
                if tab.error_page == ErrorPage::Requested {
                    tab.error_page = ErrorPage::Loading(nav_id);
                } else {
                    tab.error_page = ErrorPage::None;
                    self.engine.history().set_failing(tab.id(), None);
                }
            }
            NavigationEvent::Finished { nav_id, url } => {
                tab.loading = false;
                tab.hover_url = None;
                tab.editable = false;
                // El motor manda el icono después, si la página nueva tiene.
                tab.favicon = None;
                if tab.error_page == ErrorPage::Loading(nav_id) {
                    tab.error_page = ErrorPage::Shown;
                    self.engine.history().set_failing(tab.id(), None);
                }
                if editing {
                    // No se borra lo que el usuario está escribiendo.
                    tab.url = url.into();
                } else {
                    tab.set_url(url.as_str());
                }
            }
            NavigationEvent::Failed { url, error, .. } => {
                tab.loading = false;
                let error = crate::load_error::classify(error);
                if matches!(error, LoadError::Cancelled { .. }) {
                    return;
                }
                log::info!("no se ha podido cargar {url}: {error:?}");
                // Si falla la propia página de error no se insiste, o no acabaría nunca.
                if matches!(tab.error_page, ErrorPage::Requested | ErrorPage::Loading(_)) {
                    tab.error_page = ErrorPage::None;
                    self.engine.history().set_failing(tab.id(), None);
                    return;
                }
                tab.set_url(url.as_str());
                tab.error_page = ErrorPage::Requested;
                self.engine.history().set_failing(tab.id(), Some(url.as_str()));
                tab.title.clear();
                tab.send(TabCommand::LoadHtml {
                    html: crate::pages::error(url.as_str(), &error),
                    base_url: url.into(),
                });
            }
            NavigationEvent::FailedUrl { url, .. } => {
                tab.loading = false;
                self.notify(format!("La dirección no es válida: {url}"));
            }
            NavigationEvent::Cancelled { .. } => {
                tab.loading = false;
                // Sigue la página que había (una descarga, por ejemplo): vuelve su dirección.
                if let Some(url) = tab.engine.handle.url() {
                    if !editing {
                        tab.set_url(url.as_str());
                    }
                }
            }
            NavigationEvent::HistoryChanged { history } => {
                tab.can_go_back = history.can_go_back;
                tab.can_go_forward = !history.forward.is_empty();
            }
            _ => {}
        }
    }

    // ── Atajos ──────────────────────────────────────────────────────────────

    fn shortcuts(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let pressed = |modifiers: Modifiers, key: Key| {
            ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(modifiers, key)))
        };
        let ctrl = Modifiers::COMMAND;
        let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;

        // Las que llevan Mayús van antes: egui las daría también por buenas sin ella.
        if pressed(ctrl_shift, Key::T) {
            self.reopen_tab();
        }
        if pressed(ctrl_shift, Key::R) {
            self.tab().reload(true);
        }
        if pressed(ctrl_shift, Key::Tab) {
            self.activate((self.active + self.tabs.len() - 1) % self.tabs.len());
        }
        if pressed(ctrl, Key::Tab) {
            self.activate((self.active + 1) % self.tabs.len());
        }
        if pressed(ctrl, Key::T) {
            self.new_tab();
        }
        if pressed(ctrl, Key::W) {
            self.close_tab(self.active, ctx, frame);
        }
        if pressed(ctrl, Key::R) || pressed(Modifiers::NONE, Key::F5) {
            self.tab().reload(false);
        }
        if pressed(ctrl, Key::L) {
            self.focus = Some(Focus::Address);
        }
        if pressed(Modifiers::ALT, Key::D) {
            self.focus = Some(Focus::Address);
            // Con Alt la tecla produce además su letra, que acabaría escrita en la barra.
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Text(_))));
        }
        if pressed(ctrl, Key::D) {
            self.toggle_bookmark();
        }
        if pressed(Modifiers::ALT, Key::ArrowLeft) {
            self.tab().send(TabCommand::GoBack);
        }
        if pressed(Modifiers::ALT, Key::ArrowRight) {
            self.tab().send(TabCommand::GoForward { entry: None });
        }
        if pressed(Modifiers::ALT, Key::Home) {
            self.tab().navigate(HOME.to_string());
        }
        if pressed(ctrl, Key::Plus) || pressed(ctrl, Key::Equals) {
            self.tab().zoom_step(true);
        }
        if pressed(ctrl, Key::Minus) {
            self.tab().zoom_step(false);
        }
        if pressed(ctrl, Key::Num0) {
            self.tab().zoom = 1.0;
        }
        const NUMBERS: [Key; 8] = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
        ];
        for (index, key) in NUMBERS.into_iter().enumerate() {
            if pressed(ctrl, key) {
                self.activate(index);
            }
        }
        if pressed(ctrl, Key::Num9) {
            self.activate(self.tabs.len() - 1);
        }
        if self.tab().loading && !self.suggestions.editing && pressed(Modifiers::NONE, Key::Escape) {
            self.tab().send(TabCommand::CancelNavigation);
        }

        // Los botones laterales del ratón.
        let (back, forward) = ctx.input(|i| {
            (
                i.pointer.button_pressed(egui::PointerButton::Extra1),
                i.pointer.button_pressed(egui::PointerButton::Extra2),
            )
        });
        if back {
            self.tab().send(TabCommand::GoBack);
        }
        if forward {
            self.tab().send(TabCommand::GoForward { entry: None });
        }
    }
}

impl eframe::App for Browser {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.drain_events(&ctx);
        self.shortcuts(&ctx, frame);

        if let Some((_, since)) = &self.notice {
            match NOTICE_TIME.checked_sub(since.elapsed()) {
                Some(left) => ctx.request_repaint_after(left),
                None => self.notice = None,
            }
        }
        let title = format!("{} — Óxido", self.tab().label());
        // Solo al cambiar: cada orden a la ventana pide otro fotograma, y no pararía nunca.
        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }

        self.draw(ui, frame);
    }

    fn on_exit(&mut self) {
        self.engine.shutdown();
    }
}
