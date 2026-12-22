//! The browser: its tabs, the engine's events and the keyboard shortcuts. What is drawn is in
//! [`ui`].

mod bookmarks;
mod drawer;
mod omnibox;
mod panels;
mod sidebar;
mod theme;
mod ui;
mod window;

use crate::address::{self, HOME};
use crate::downloads::Downloads;
use crate::engine::Engine;
use crate::pages::Look;
use crate::profile::Profile;
use crate::settings::Settings;
use crate::tab::{decode_favicon, ErrorPage, Tab};
use crate::text;
use anyhow::{anyhow, Result};
use drawer::Drawer;
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use gosub_engine::events::{EngineEvent, LoadError, NavigationEvent, TabCommand};
use gosub_engine::places::Places as _;
use gosub_engine::tab::TabId;
use omnibox::{Omnibox, Target};
use panels::Panel;
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
pub use ui::shorten;

const NOTICE_TIME: Duration = Duration::from_secs(4);

/// A bookmark with its icon ready to be drawn.
struct BookmarkTile {
    url: String,
    title: String,
    icon: Option<egui::TextureHandle>,
}

pub struct Browser {
    engine: Engine,
    tabs: Vec<Tab>,
    active: usize,
    /// Addresses of the closed tabs, to reopen them.
    closed: Vec<String>,
    /// A copy of the bookmarks: they are drawn on every frame and live in SQLite.
    bookmarks: Vec<BookmarkTile>,
    downloads: Downloads,
    sidebar: Drawer,
    /// Scroll the tab list to the current one on the next frame.
    scroll_to_active: bool,
    bookmark_bar: Drawer,
    /// The address bar, when it is open.
    omnibox: Option<Omnibox>,
    /// Give the keyboard to the page on the next frame.
    focus_page: bool,
    /// The room the page had on the last frame, in points.
    page_size: egui::Vec2,
    notice: Option<(String, Instant)>,
    window_title: String,
    settings: Settings,
    /// The settings or the history, when they are open.
    panel: Option<Panel>,
    profile_dir: PathBuf,
    /// This is a private window, which keeps nothing.
    private: bool,
    /// The window background in the light theme and in the dark one.
    backdrops: [egui::TextureHandle; 2],
    look: Arc<Look>,
    /// The desktop has been handed the mouse so that it moves the window.
    pointer_taken: bool,
}

impl Browser {
    pub fn new(cc: &eframe::CreationContext, profile: Profile, urls: Vec<String>) -> Result<Self> {
        let render_state = cc
            .wgpu_render_state
            .as_ref()
            .ok_or_else(|| anyhow!("eframe no está usando wgpu"))?;
        // Ctrl + and Ctrl - zoom the page, not the interface.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let (private, profile_dir) = (profile.private, profile.dir.clone());
        let settings = Settings::load(&profile_dir);
        text::set_language(settings.language);
        theme::install(&cc.egui_ctx, private);
        theme::set_theme(&cc.egui_ctx, settings.theme);

        let look = Arc::new(Look {
            dark: AtomicBool::new(cc.egui_ctx.theme() == egui::Theme::Dark),
            private,
            search: Mutex::new(settings.search_template().to_string()),
        });
        let engine = Engine::start(&cc.egui_ctx, render_state, profile, look.clone())?;
        let mut browser = Self {
            engine,
            tabs: Vec::new(),
            active: 0,
            closed: Vec::new(),
            bookmarks: Vec::new(),
            downloads: Downloads::default(),
            sidebar: Drawer::new(settings.sidebar_pinned),
            scroll_to_active: false,
            bookmark_bar: Drawer::new(settings.bookmark_bar_pinned),
            omnibox: None,
            focus_page: true,
            // Until it is drawn: this way the first tabs are not laid out twice.
            page_size: egui::Vec2::from(crate::WINDOW_SIZE) - egui::Vec2::splat(2.0 * drawer::GAP),
            notice: None,
            window_title: String::new(),
            settings,
            panel: None,
            profile_dir,
            private,
            backdrops: [false, true].map(|dark| theme::backdrop(&cc.egui_ctx, dark)),
            look,
            pointer_taken: false,
        };
        browser.load_bookmarks(&cc.egui_ctx);
        for input in &urls {
            if let Some(url) = address::resolve(input, browser.settings.search_template()) {
                browser.open_tab(url, true);
            }
        }
        if browser.tabs.is_empty() {
            browser.open_tab(HOME.to_string(), true);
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

    /// Puts the settings into effect in what is already open.
    fn apply_settings(&mut self, ctx: &egui::Context) {
        theme::set_theme(ctx, self.settings.theme);
        let template = self.settings.search_template().to_string();
        let other_engine = std::mem::replace(&mut *self.look.search.lock(), template.clone()) != template;
        // Without a shortcut: both have to be done.
        if text::set_language(self.settings.language) | other_engine {
            self.refresh_home();
        }
    }

    /// Reloads the home page where it is open, because something it shows has changed.
    fn refresh_home(&mut self) {
        for tab in &mut self.tabs {
            if tab.url == address::HOME && tab.error_page == ErrorPage::None {
                tab.reload(false);
            }
        }
    }

    fn clear_history(&mut self) {
        self.engine.history().clear_history();
        self.refresh_home();
        self.notify(text::history_cleared());
    }

    /// Opens a private window: another process, which shares nothing with this one but the profile
    /// folder, for the bookmarks and the settings.
    fn new_private_window(&mut self) {
        let opened = std::env::current_exe().and_then(|program| {
            std::process::Command::new(program)
                .arg("--incognito")
                .arg("--profile")
                .arg(&self.profile_dir)
                .spawn()
        });
        match opened {
            // Somebody has to wait for it, or it would stay as a zombie once closed.
            Ok(mut window) => {
                std::thread::spawn(move || window.wait());
            }
            Err(e) => self.notify(text::cannot_open_private(e)),
        }
    }

    // ── Tabs ────────────────────────────────────────────────────────────────

    /// Opens `url` in a new tab, to the right of the current one.
    fn open_tab(&mut self, url: String, activate: bool) {
        let (width, height) = (self.page_size.x as u32, self.page_size.y as u32);
        let engine_tab = match self
            .engine
            .open_tab(width, height, self.look.dark.load(Ordering::Relaxed))
        {
            Ok(tab) => tab,
            Err(e) => return self.notify(e.to_string()),
        };
        let mut tab = Tab::new(engine_tab, self.settings.default_zoom);
        tab.navigate(url);
        let at = (self.active + 1).min(self.tabs.len());
        self.tabs.insert(at, tab);
        if activate {
            self.activate(at);
        }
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
        self.omnibox = None;
        self.panel = None;
        self.focus_page = true;
        self.scroll_to_active = true;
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
            // The window still draws a frame or two, and needs a tab.
            self.active = 0;
            self.open_tab(HOME.to_string(), true);
            return;
        }
        // When the current one closes, the one to its right takes its place, or the last one.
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

    /// Replaces a tab that has crashed with another one at the same address.
    fn revive(&mut self, index: usize, frame: &eframe::Frame) {
        let (width, height) = (self.page_size.x as u32, self.page_size.y as u32);
        match self
            .engine
            .open_tab(width, height, self.look.dark.load(Ordering::Relaxed))
        {
            Ok(engine_tab) => {
                let url = self.tabs[index].url.clone();
                let mut old =
                    std::mem::replace(&mut self.tabs[index], Tab::new(engine_tab, self.settings.default_zoom));
                old.free_texture(frame);
                self.engine.close_tab(old.id());
                self.tabs[index].navigate(url);
            }
            Err(e) => self.notify(e.to_string()),
        }
    }

    // ── Navigation ──────────────────────────────────────────────────────────

    fn go(&mut self, input: &str, target: Target) {
        self.omnibox = None;
        self.panel = None;
        self.focus_page = true;
        match (address::resolve(input, self.settings.search_template()), target) {
            (Some(url), Target::Current) => self.tab().navigate(url),
            (Some(url), Target::NewTab) => self.open_tab(url, true),
            (None, _) => {}
        }
    }

    fn load_bookmarks(&mut self, ctx: &egui::Context) {
        let tile = |bookmark: gosub_engine::places::Bookmark| BookmarkTile {
            icon: bookmark.favicon.and_then(|icon| load_favicon(ctx, &icon)),
            url: bookmark.url,
            title: bookmark.title,
        };
        self.bookmarks = self.engine.history().bookmarks().into_iter().map(tile).collect();
    }

    fn is_bookmarked(&self, url: &str) -> bool {
        self.bookmarks.iter().any(|b| b.url == url)
    }

    fn toggle_bookmark(&mut self, ctx: &egui::Context) {
        let tab = &self.tabs[self.active];
        if address::display(&tab.url).is_empty() || tab.error_page != ErrorPage::None {
            return;
        }
        let history = self.engine.history();
        let notice = if self.is_bookmarked(&tab.url) {
            history.remove_bookmark(&tab.url);
            text::bookmark_removed()
        } else {
            history.add_bookmark(&tab.url, tab.label());
            if let Some(icon) = &tab.favicon_bytes {
                history.set_bookmark_favicon(&tab.url, icon);
            }
            text::bookmark_added()
        };
        self.notify(notice);
        self.load_bookmarks(ctx);
    }

    fn remove_bookmark(&mut self, url: &str, ctx: &egui::Context) {
        self.engine.history().remove_bookmark(url);
        self.load_bookmarks(ctx);
    }

    // ── Engine events ───────────────────────────────────────────────────────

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
                let Some(index) = self.index_of(tab_id) else { return };
                let tab = &mut self.tabs[index];
                tab.favicon = load_favicon(ctx, &favicon);
                tab.favicon_bytes = tab.favicon.is_some().then(|| favicon.to_vec());
                // Not from a private window: a new icon would tell that the page was visited.
                if !self.private
                    && tab.favicon.is_some()
                    && self.engine.history().set_bookmark_favicon(&tab.url, &favicon)
                {
                    self.load_bookmarks(ctx);
                }
            }
            EngineEvent::ClipboardWrite { text, .. } => ctx.copy_text(text),
            EngineEvent::PasteRequested { .. } => ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste),
            EngineEvent::FormInvalid { message, .. } => self.notify(message),
            EngineEvent::PickerRequested { tab_id, .. } => {
                self.with(tab_id, |tab| tab.send(TabCommand::PickerClosed));
                self.notify(text::no_pickers());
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
                self.notify(text::renderer_crashed(site));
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
                // The engine sends the icon later, if the new page has one.
                tab.favicon = None;
                tab.favicon_bytes = None;
                if tab.error_page == ErrorPage::Loading(nav_id) {
                    tab.error_page = ErrorPage::Shown;
                    self.engine.history().set_failing(tab.id(), None);
                }
                tab.url = url.into();
            }
            NavigationEvent::Failed { url, error, .. } => {
                tab.loading = false;
                let error = crate::load_error::classify(error);
                if matches!(error, LoadError::Cancelled { .. }) {
                    return;
                }
                log::info!("no se ha podido cargar {url}: {error:?}");
                // If the error page itself fails there is no second try, or it would never end.
                if matches!(tab.error_page, ErrorPage::Requested | ErrorPage::Loading(_)) {
                    tab.error_page = ErrorPage::None;
                    self.engine.history().set_failing(tab.id(), None);
                    return;
                }
                tab.url = url.to_string();
                tab.error_page = ErrorPage::Requested;
                self.engine.history().set_failing(tab.id(), Some(url.as_str()));
                tab.title.clear();
                tab.send(TabCommand::LoadHtml {
                    html: crate::pages::error(url.as_str(), &error, &self.look),
                    base_url: url.into(),
                });
            }
            NavigationEvent::FailedUrl { url, .. } => {
                tab.loading = false;
                self.notify(text::wrong_address(url));
            }
            NavigationEvent::Cancelled { .. } => {
                tab.loading = false;
                // The previous page stays (with a download, for example), so its address comes
                // back.
                if let Some(url) = tab.engine.handle.url() {
                    tab.url = url.to_string();
                }
            }
            NavigationEvent::HistoryChanged { history } => {
                tab.can_go_back = history.can_go_back;
                tab.can_go_forward = !history.forward.is_empty();
            }
            _ => {}
        }
    }

    // ── Shortcuts ───────────────────────────────────────────────────────────

    fn shortcuts(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let pressed = |modifiers: Modifiers, key: Key| {
            ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(modifiers, key)))
        };
        let ctrl = Modifiers::COMMAND;
        let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;

        // Those with Shift go first: egui would also accept them without it.
        if pressed(ctrl_shift, Key::T) {
            self.reopen_tab();
            self.sidebar.peek(ctx);
        }
        if pressed(ctrl_shift, Key::P) {
            self.new_private_window();
        }
        if pressed(ctrl, Key::H) {
            self.toggle_history();
        }
        if pressed(ctrl, Key::Comma) {
            self.toggle_settings(ctx);
        }
        if pressed(ctrl_shift, Key::R) {
            self.tab().reload(true);
        }
        if pressed(ctrl_shift, Key::Tab) {
            self.activate((self.active + self.tabs.len() - 1) % self.tabs.len());
            self.sidebar.peek(ctx);
        }
        if pressed(ctrl, Key::Tab) {
            self.activate((self.active + 1) % self.tabs.len());
            self.sidebar.peek(ctx);
        }
        if pressed(ctrl, Key::T) {
            self.open_omnibox(Target::NewTab);
        }
        if pressed(ctrl_shift, Key::B) {
            self.bookmark_bar.pinned = !self.bookmark_bar.pinned;
        }
        if pressed(ctrl, Key::B) {
            self.sidebar.pinned = !self.sidebar.pinned;
        }
        if pressed(ctrl, Key::W) {
            self.close_tab(self.active, ctx, frame);
        }
        if pressed(ctrl, Key::R) || pressed(Modifiers::NONE, Key::F5) {
            self.tab().reload(false);
        }
        if pressed(ctrl, Key::L) {
            self.open_omnibox(Target::Current);
        }
        if pressed(Modifiers::ALT, Key::D) {
            self.open_omnibox(Target::Current);
            // With Alt the key also produces its letter, which would end up in the bar.
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Text(_))));
        }
        if pressed(ctrl, Key::D) {
            self.toggle_bookmark(ctx);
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
            self.tab().zoom = self.settings.default_zoom;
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
                self.sidebar.peek(ctx);
            }
        }
        if pressed(ctrl, Key::Num9) {
            self.activate(self.tabs.len() - 1);
            self.sidebar.peek(ctx);
        }
        if self.tab().loading && self.omnibox.is_none() && self.panel.is_none() && pressed(Modifiers::NONE, Key::Escape)
        {
            self.tab().send(TabCommand::CancelNavigation);
        }

        // The side buttons of the mouse.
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

fn load_favicon(ctx: &egui::Context, bytes: &[u8]) -> Option<egui::TextureHandle> {
    let icon = decode_favicon(bytes)?;
    Some(ctx.load_texture("favicon", icon, egui::TextureOptions::LINEAR))
}

impl eframe::App for Browser {
    /// Transparent: the corners of the window are round.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        self.release_taken_pointer(ctx, input);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let dark = ui.visuals().dark_mode;
        if self.look.dark.swap(dark, Ordering::Relaxed) != dark {
            for tab in &self.tabs {
                tab.engine.set_dark(dark);
            }
            if !self.private {
                self.refresh_home();
            }
        }
        self.drain_events(&ctx);
        self.shortcuts(&ctx, frame);

        if let Some((_, since)) = &self.notice {
            match NOTICE_TIME.checked_sub(since.elapsed()) {
                Some(left) => ctx.request_repaint_after(left),
                None => self.notice = None,
            }
        }
        let suffix = if self.private { text::private_title() } else { "" };
        let title = format!("{} — {}{suffix}", self.tab().label(), crate::NAME);
        // Only when it changes: every command to the window asks for another frame, so it would
        // never stop.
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
