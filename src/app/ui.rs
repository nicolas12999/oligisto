//! La ventana: pestañas, barra de herramientas, marcadores, descargas y la página.

use super::{Browser, Focus};
use crate::address::{self, HOME};
use crate::downloads::{format_size, State};
use crate::keys;
use crate::tab::ErrorPage;
use eframe::egui::{
    self, vec2, Align, Align2, Color32, Id, Key, Layout, Modifiers, PointerButton, Rect, RichText, Sense,
};
use egui::emath::GuiRounding as _;
use egui::text::CCursorRange;
use gosub_engine::events::{CursorShape, DownloadId, MouseButton, TabCommand};
use gosub_engine::places::Places as _;

/// Píxeles CSS por muesca de la rueda, los mismos que usan los ejemplos del motor.
const WHEEL_NOTCH: f32 = 134.0;

const MAX_SUGGESTIONS: usize = 8;

/// Lo que se ha pedido al dibujar. Se hace al final: a media interfaz las pestañas están
/// prestadas.
enum Action {
    Activate(usize),
    Close(usize),
    Revive(usize),
    NewTab,
    ReopenTab,
    OpenInBackground(String),
    Go(String),
    ToggleBookmark,
    RemoveBookmark(String),
    ClearHistory,
    AcceptDownload(DownloadId),
    CancelDownload(DownloadId),
    DismissDownload(DownloadId),
}

/// Las sugerencias de la barra de direcciones.
#[derive(Default)]
pub struct Suggestions {
    /// La barra tiene el foco, así que su texto es del usuario.
    pub editing: bool,
    items: Vec<Suggestion>,
    selected: Option<usize>,
    /// Seleccionar todo el texto en cuanto se suelte el ratón.
    select_all: bool,
    popup: Option<Rect>,
}

struct Suggestion {
    url: String,
    title: String,
}

impl Suggestions {
    pub fn close(&mut self) {
        self.items.clear();
        self.selected = None;
        self.popup = None;
    }

    fn select_next(&mut self, down: bool) {
        let last = self.items.len().saturating_sub(1);
        self.selected = match (self.selected, down) {
            (None, true) => Some(0),
            (None, false) => Some(last),
            // Pasado el primero o el último se vuelve a lo escrito.
            (Some(i), true) if i < last => Some(i + 1),
            (Some(i), false) if i > 0 => Some(i - 1),
            _ => None,
        };
    }
}

fn accent(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(0xE0, 0x7A, 0x48)
    } else {
        Color32::from_rgb(0xB7, 0x41, 0x0E)
    }
}

impl Browser {
    pub(super) fn draw(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let mut actions = Vec::new();
        let bar = egui::Frame::side_top_panel(ui.style());

        egui::Panel::top("tabs")
            .frame(bar.inner_margin(egui::Margin {
                left: 6,
                right: 6,
                top: 5,
                bottom: 0,
            }))
            .show_separator_line(false)
            .show(ui, |ui| self.tab_strip(ui, &mut actions));
        egui::Panel::top("toolbar")
            .frame(bar.inner_margin(egui::Margin::symmetric(6, 5)))
            .show(ui, |ui| self.toolbar(ui, &mut actions));
        if !self.bookmarks.is_empty() {
            egui::Panel::top("bookmarks")
                .frame(bar.inner_margin(egui::Margin::symmetric(6, 3)))
                .show(ui, |ui| self.bookmarks_bar(ui, &mut actions));
        }
        if !self.downloads.list.is_empty() {
            egui::Panel::bottom("downloads")
                .frame(bar.inner_margin(egui::Margin::symmetric(8, 5)))
                .show(ui, |ui| self.downloads_bar(ui, &mut actions));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.page(ui, frame, &mut actions));

        let ctx = ui.ctx().clone();
        for action in actions {
            self.apply(action, &ctx, frame);
        }
    }

    fn apply(&mut self, action: Action, ctx: &egui::Context, frame: &eframe::Frame) {
        match action {
            Action::Activate(index) => self.activate(index),
            Action::Close(index) => self.close_tab(index, ctx, frame),
            Action::Revive(index) => self.revive(index, frame),
            Action::NewTab => self.new_tab(),
            Action::ReopenTab => self.reopen_tab(),
            Action::OpenInBackground(url) => self.open_tab(url, false),
            Action::Go(input) => self.go(&input),
            Action::ToggleBookmark => self.toggle_bookmark(),
            Action::RemoveBookmark(url) => self.remove_bookmark(&url),
            Action::ClearHistory => {
                self.engine.history().clear_history();
                self.notify("Historial borrado");
            }
            Action::AcceptDownload(id) => {
                let Some(dir) = dirs::download_dir().or_else(dirs::home_dir) else {
                    return self.notify("No se encuentra la carpeta de descargas");
                };
                if let Some(command) = self.downloads.accept(id, &dir) {
                    self.send_to_download_tab(id, command);
                }
            }
            Action::CancelDownload(id) => self.send_to_download_tab(id, TabCommand::CancelDownload { id }),
            Action::DismissDownload(id) => self.downloads.remove(id),
        }
    }

    /// Una descarga pertenece a la pestaña que la empezó, que puede no ser la actual.
    fn send_to_download_tab(&mut self, id: DownloadId, command: TabCommand) {
        let tab = self.downloads.list.iter().find(|d| d.id == id).map(|d| d.tab);
        if let Some(index) = tab.and_then(|tab| self.index_of(tab)) {
            self.tabs[index].send(command);
        }
    }

    // ── Pestañas ────────────────────────────────────────────────────────────

    fn tab_strip(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        const HEIGHT: f32 = 28.0;
        let gap = 2.0;
        let new_tab_width = 30.0;
        let width = ((ui.available_width() - new_tab_width) / self.tabs.len() as f32 - gap).clamp(80.0, 220.0);

        egui::ScrollArea::horizontal()
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for index in 0..self.tabs.len() {
                        self.tab_button(ui, index, vec2(width, HEIGHT), actions);
                    }
                    let button = egui::Button::new("➕").frame(false);
                    if ui
                        .add_sized([new_tab_width, HEIGHT], button)
                        .on_hover_text("Nueva pestaña (Ctrl+T)")
                        .clicked()
                    {
                        actions.push(Action::NewTab);
                    }
                });
            });
    }

    fn tab_button(&self, ui: &mut egui::Ui, index: usize, size: egui::Vec2, actions: &mut Vec<Action>) {
        let tab = &self.tabs[index];
        let active = index == self.active;
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        response
            .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, active, tab.label()));

        let visuals = ui.visuals();
        let fill = if active {
            visuals.extreme_bg_color
        } else if response.hovered() {
            visuals.widgets.hovered.weak_bg_fill
        } else {
            visuals.faint_bg_color
        };
        let radius = egui::CornerRadius {
            nw: 6,
            ne: 6,
            sw: 0,
            se: 0,
        };
        ui.painter().rect_filled(rect, radius, fill);
        if active {
            let line = Rect::from_min_size(rect.min + vec2(6.0, 0.0), vec2(rect.width() - 12.0, 2.0));
            ui.painter().rect_filled(line, 1.0, accent(ui));
        }

        let inner = rect.shrink2(vec2(8.0, 4.0));
        let close = Rect::from_center_size(inner.right_center() - vec2(7.0, 0.0), vec2(18.0, 18.0));
        let mut content = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner.with_max_x(close.left() - 4.0))
                .layout(Layout::left_to_right(Align::Center)),
        );
        content.spacing_mut().item_spacing.x = 6.0;
        if tab.loading {
            content.add(egui::Spinner::new().size(14.0));
        } else if let Some(icon) = &tab.favicon {
            content.image((icon.id(), vec2(16.0, 16.0)));
        }
        let text = RichText::new(tab.label());
        let text = if active { text } else { text.weak() };
        content.add(
            egui::Label::new(text)
                .truncate()
                .selectable(false)
                .sense(Sense::hover()),
        );

        let closing = ui
            .put(
                close,
                egui::Button::new(RichText::new("×").size(15.0))
                    .frame(false)
                    .min_size(close.size()),
            )
            .on_hover_text("Cerrar (Ctrl+W)")
            .clicked();
        if closing || response.middle_clicked() {
            actions.push(Action::Close(index));
        } else if response.clicked() {
            actions.push(Action::Activate(index));
        }
        if active {
            // Que se vea la pestaña actual cuando no caben todas.
            if self.focus.is_some() {
                ui.scroll_to_rect(rect, None);
            }
        }
        response.on_hover_text(tab.label());
    }

    // ── Barra de herramientas ───────────────────────────────────────────────

    fn toolbar(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.horizontal(|ui| {
            let button = |ui: &mut egui::Ui, icon: &str, enabled: bool, hint: &str| {
                let button = egui::Button::new(RichText::new(icon).size(16.0))
                    .frame_when_inactive(false)
                    .min_size(vec2(28.0, 26.0));
                ui.add_enabled(enabled, button).on_hover_text(hint).clicked()
            };
            let bookmarked = self.is_bookmarked(&self.tabs[self.active].url);
            let tab = &mut self.tabs[self.active];

            if button(ui, "⬅", tab.can_go_back, "Atrás (Alt+←)") {
                tab.send(TabCommand::GoBack);
            }
            if button(ui, "➡", tab.can_go_forward, "Adelante (Alt+→)") {
                tab.send(TabCommand::GoForward { entry: None });
            }
            if tab.loading {
                if button(ui, "✖", true, "Detener (Esc)") {
                    tab.send(TabCommand::CancelNavigation);
                }
            } else if button(ui, "⟲", true, "Recargar (Ctrl+R)") {
                tab.reload(false);
            }
            if button(ui, "🏠", true, "Inicio (Alt+Inicio)") {
                tab.navigate(HOME.to_string());
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.menu(ui, actions);
                let (star, hint) = if bookmarked {
                    ("★", "Quitar de marcadores (Ctrl+D)")
                } else {
                    ("☆", "Añadir a marcadores (Ctrl+D)")
                };
                if button(ui, star, true, hint) {
                    actions.push(Action::ToggleBookmark);
                }
                if address::is_insecure(&self.tabs[self.active].url) {
                    ui.label(RichText::new("No seguro").small().color(ui.visuals().warn_fg_color))
                        .on_hover_text("La conexión con este sitio no está cifrada");
                }
                self.address_bar(ui, actions);
            });
        });
    }

    fn menu(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.menu_button(RichText::new("☰").size(16.0), |ui| {
            ui.set_min_width(230.0);
            if ui
                .add(egui::Button::new("Nueva pestaña").shortcut_text("Ctrl+T"))
                .clicked()
            {
                actions.push(Action::NewTab);
            }
            let reopen = egui::Button::new("Reabrir pestaña cerrada").shortcut_text("Ctrl+Mayús+T");
            if ui.add_enabled(!self.closed.is_empty(), reopen).clicked() {
                actions.push(Action::ReopenTab);
            }
            ui.separator();
            ui.horizontal(|ui| {
                let tab = &mut self.tabs[self.active];
                ui.label("Zoom");
                if ui.button("−").clicked() {
                    tab.zoom_step(false);
                }
                if ui
                    .button(format!("{:.0} %", tab.zoom * 100.0))
                    .on_hover_text("Restablecer (Ctrl+0)")
                    .clicked()
                {
                    tab.zoom = 1.0;
                }
                if ui.button("+").clicked() {
                    tab.zoom_step(true);
                }
            });
            ui.separator();
            if ui.button("Borrar el historial").clicked() {
                actions.push(Action::ClearHistory);
            }
        });
    }

    fn address_bar(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let id = Id::new("address");
        let ctx = ui.ctx().clone();
        if self.focus == Some(Focus::Address) {
            self.focus = None;
            ctx.memory_mut(|m| m.request_focus(id));
        }
        let had_focus = ctx.memory(|m| m.has_focus(id));
        if had_focus && !self.suggestions.items.is_empty() {
            // Antes que el campo de texto, que usa las mismas teclas para mover el cursor.
            let press = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
            if press(Key::ArrowDown) {
                self.suggestions.select_next(true);
            }
            if press(Key::ArrowUp) {
                self.suggestions.select_next(false);
            }
        }

        let tab = &mut self.tabs[self.active];
        let output = egui::TextEdit::singleline(&mut tab.address)
            .id(id)
            .hint_text("Busca o escribe una dirección")
            .margin(egui::Margin::symmetric(8, 5))
            .desired_width(ui.available_width())
            .show(ui);
        let response = output.response.response.clone();

        if response.gained_focus() {
            self.suggestions.select_all = true;
        }
        if self.suggestions.select_all && response.has_focus() && !ctx.input(|i| i.pointer.any_down()) {
            self.suggestions.select_all = false;
            // Si se ha arrastrado para elegir un trozo, se respeta.
            if output.cursor_range.is_none_or(|range| range.is_empty()) {
                let mut state = output.state;
                state
                    .cursor
                    .set_char_range(Some(CCursorRange::select_all(&output.galley)));
                state.store(&ctx, id);
            }
        }

        if response.changed() {
            self.update_suggestions();
        }
        let (enter, escape) = ctx.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        if response.lost_focus() && enter {
            let chosen = self.suggestions.selected.and_then(|i| self.suggestions.items.get(i));
            let input = chosen.map_or_else(|| self.tabs[self.active].address.clone(), |s| s.url.clone());
            actions.push(Action::Go(input));
        } else if response.lost_focus() && escape {
            let tab = &mut self.tabs[self.active];
            tab.address = address::display(&tab.url).to_string();
            self.suggestions.close();
            self.focus = Some(Focus::Page);
        } else if !response.has_focus() {
            // Al pulsar una sugerencia la barra pierde el foco antes de que llegue el clic.
            let on_popup = ctx
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|pos| self.suggestions.popup.is_some_and(|popup| popup.contains(pos)));
            if !on_popup {
                self.suggestions.close();
            }
        }
        self.suggestions.editing = response.has_focus() || !self.suggestions.items.is_empty();

        if !self.suggestions.items.is_empty() {
            self.suggestions_popup(&ctx, response.rect, actions);
        }
    }

    fn update_suggestions(&mut self) {
        self.suggestions.close();
        let query = self.tabs[self.active].address.trim().to_string();
        if query.is_empty() {
            return;
        }
        let lower = query.to_lowercase();
        let history = self.engine.history();
        let bookmarks = self
            .bookmarks
            .iter()
            .filter(|b| b.url.to_lowercase().contains(&lower) || b.title.to_lowercase().contains(&lower))
            .map(|b| (b.url.clone(), b.title.clone()));
        let visited = history
            .query_visited(&query, MAX_SUGGESTIONS)
            .into_iter()
            .map(|v| (v.url, v.title));
        for (url, title) in bookmarks.chain(visited) {
            if self.suggestions.items.len() == MAX_SUGGESTIONS {
                break;
            }
            if !self.suggestions.items.iter().any(|s| s.url == url) {
                self.suggestions.items.push(Suggestion { url, title });
            }
        }
    }

    fn suggestions_popup(&mut self, ctx: &egui::Context, anchor: Rect, actions: &mut Vec<Action>) {
        let area = egui::Area::new(Id::new("suggestions"))
            .order(egui::Order::Foreground)
            .fixed_pos(anchor.left_bottom() + vec2(0.0, 2.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(anchor.width() - 14.0);
                    ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                        for (index, item) in self.suggestions.items.iter().enumerate() {
                            let mut text = egui::text::LayoutJob::default();
                            let font = egui::TextStyle::Body.resolve(ui.style());
                            if !item.title.trim().is_empty() {
                                let color = ui.visuals().text_color();
                                text.append(&item.title, 0.0, egui::TextFormat::simple(font.clone(), color));
                                text.append("   ", 0.0, egui::TextFormat::default());
                            }
                            text.append(
                                &item.url,
                                0.0,
                                egui::TextFormat::simple(font, ui.visuals().weak_text_color()),
                            );
                            let button = egui::Button::selectable(self.suggestions.selected == Some(index), text)
                                .truncate()
                                .min_size(vec2(0.0, 24.0));
                            if ui.add(button).clicked() {
                                actions.push(Action::Go(item.url.clone()));
                            }
                        }
                    });
                });
            });
        self.suggestions.popup = Some(area.response.rect);
    }

    // ── Marcadores y descargas ──────────────────────────────────────────────

    fn bookmarks_bar(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        egui::ScrollArea::horizontal()
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for bookmark in &self.bookmarks {
                        let title = shorten(&bookmark.title, 28);
                        let response = ui
                            .add(egui::Button::new(title).frame_when_inactive(false))
                            .on_hover_text(&bookmark.url);
                        if response.clicked() {
                            actions.push(Action::Go(bookmark.url.clone()));
                        }
                        if response.middle_clicked() {
                            actions.push(Action::OpenInBackground(bookmark.url.clone()));
                        }
                        response.context_menu(|ui| {
                            if ui.button("Abrir en una pestaña nueva").clicked() {
                                actions.push(Action::OpenInBackground(bookmark.url.clone()));
                            }
                            if ui.button("Eliminar").clicked() {
                                actions.push(Action::RemoveBookmark(bookmark.url.clone()));
                            }
                        });
                    }
                });
            });
    }

    fn downloads_bar(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        for download in &self.downloads.list {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&download.name).strong());
                let total = download.total.map(format_size);
                match &download.state {
                    State::Offered { .. } => {
                        let size = total.map(|t| format!(" ({t})")).unwrap_or_default();
                        ui.label(format!("desde {}{size}", download.host));
                        if ui.button("Guardar").clicked() {
                            actions.push(Action::AcceptDownload(download.id));
                        }
                        if ui.button("Descartar").clicked() {
                            actions.push(Action::DismissDownload(download.id));
                        }
                    }
                    State::Running { received } => {
                        match download.total.filter(|t| *t > 0) {
                            Some(total) => {
                                let done = *received as f32 / total as f32;
                                ui.add(egui::ProgressBar::new(done).desired_width(180.0).show_percentage());
                            }
                            None => {
                                ui.spinner();
                            }
                        }
                        ui.label(format!(
                            "{}{}",
                            format_size(*received),
                            total.map(|t| format!(" de {t}")).unwrap_or_default()
                        ));
                        if ui.button("Cancelar").clicked() {
                            actions.push(Action::CancelDownload(download.id));
                        }
                    }
                    State::Done { path } => {
                        ui.label(format!("Guardado en {}", path.display()));
                        if ui.button("Cerrar").clicked() {
                            actions.push(Action::DismissDownload(download.id));
                        }
                    }
                    State::Failed { error } => {
                        ui.colored_label(ui.visuals().error_fg_color, format!("Ha fallado: {error}"));
                        if ui.button("Cerrar").clicked() {
                            actions.push(Action::DismissDownload(download.id));
                        }
                    }
                }
            });
        }
    }

    // ── La página ───────────────────────────────────────────────────────────

    fn page(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame, actions: &mut Vec<Action>) {
        let ctx = ui.ctx().clone();
        let rect = ui.available_rect_before_wrap().round_to_pixels(ctx.pixels_per_point());
        self.page_size = rect.size();
        let active = self.active;
        let tab = &mut self.tabs[active];

        if let Some(error) = &tab.crashed {
            ui.vertical_centered(|ui| {
                ui.add_space(rect.height() / 3.0);
                ui.heading("Esta pestaña ha dejado de funcionar");
                ui.label(RichText::new(error).weak());
                ui.add_space(8.0);
                if ui.button("Volver a abrirla").clicked() {
                    actions.push(Action::Revive(active));
                }
            });
            return;
        }

        tab.set_geometry(rect.size(), ctx.pixels_per_point());
        let response = ui.interact(rect, Id::new("page").with(tab.id()), Sense::click_and_drag());
        ui.painter().rect_filled(rect, 0.0, Color32::WHITE);
        if let Some((texture, [width, height])) = tab.texture(&self.engine, frame) {
            // A su tamaño, no al del hueco: mientras se cambia el de la ventana la textura va
            // un poco por detrás, y estirarla la deformaría.
            let size = vec2(width as f32, height as f32) / ctx.pixels_per_point();
            let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            ui.painter()
                .with_clip_rect(rect)
                .image(texture, Rect::from_min_size(rect.min, size), uv, Color32::WHITE);
        }

        if self.focus == Some(Focus::Page) {
            self.focus = None;
            response.request_focus();
        }
        self.page_pointer(&ctx, rect, &response, actions);
        self.page_keyboard(&ctx, &response);
        self.page_menu(&response, actions);
        self.overlays(&ctx, rect);
    }

    fn page_pointer(&mut self, ctx: &egui::Context, rect: Rect, response: &egui::Response, actions: &mut Vec<Action>) {
        let tab = &mut self.tabs[self.active];
        // `contains_pointer` descarta lo que tapa un menú o las sugerencias.
        let over = response.contains_pointer();
        let zoom = tab.zoom;
        let position = ctx
            .input(|i| i.pointer.latest_pos())
            .filter(|_| over || tab.pressed)
            .map(|p| ((p - rect.min) / zoom).to_pos2());

        if let Some(position) = position {
            if tab.pointer != Some(position) {
                tab.pointer = Some(position);
                tab.send(TabCommand::MouseMove {
                    x: position.x,
                    y: position.y,
                });
            }
            let (pressed, middle, secondary, ctrl) = ctx.input(|i| {
                (
                    i.pointer.button_pressed(PointerButton::Primary),
                    i.pointer.button_pressed(PointerButton::Middle),
                    i.pointer.button_pressed(PointerButton::Secondary),
                    i.modifiers.command,
                )
            });
            if over && (pressed || middle) {
                response.request_focus();
                match &tab.hover_url {
                    Some(url) if middle || ctrl => actions.push(Action::OpenInBackground(url.clone())),
                    _ if pressed => {
                        tab.pressed = true;
                        tab.send(TabCommand::MouseDown {
                            x: position.x,
                            y: position.y,
                            button: MouseButton::Left,
                        });
                    }
                    _ => {}
                }
            }
            if over && secondary {
                tab.query_hit(position.x, position.y);
            }
            if tab.pressed && !ctx.input(|i| i.pointer.primary_down()) {
                tab.pressed = false;
                tab.send(TabCommand::MouseUp {
                    x: position.x,
                    y: position.y,
                    button: MouseButton::Left,
                });
            }
        }

        if over {
            ctx.set_cursor_icon(match tab.cursor {
                CursorShape::Default => egui::CursorIcon::Default,
                CursorShape::Pointer => egui::CursorIcon::PointingHand,
                CursorShape::Text => egui::CursorIcon::Text,
                CursorShape::Resize => egui::CursorIcon::ResizeNwSe,
            });
            for event in ctx.input(|i| i.events.clone()) {
                if let egui::Event::MouseWheel {
                    unit, delta, modifiers, ..
                } = event
                {
                    if modifiers.command {
                        if delta.y != 0.0 {
                            tab.zoom_step(delta.y > 0.0);
                        }
                        continue;
                    }
                    let (delta, precise) = wheel_delta(unit, delta, rect.height());
                    let delta = if modifiers.shift { vec2(delta.y, delta.x) } else { delta };
                    // El motor suaviza el desplazamiento de la rueda; el de un panel táctil ya
                    // viene suavizado, y por eso no se usa el que ofrece egui.
                    tab.send(TabCommand::MouseScroll {
                        delta_x: -delta.x / zoom,
                        delta_y: -delta.y / zoom,
                        precise,
                    });
                }
            }
        }
    }

    fn page_keyboard(&mut self, ctx: &egui::Context, response: &egui::Response) {
        if !response.has_focus() {
            return;
        }
        // Sin esto egui usaría el tabulador y las flechas para pasar el foco a sus botones.
        let all = egui::EventFilter {
            tab: true,
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: true,
        };
        ctx.memory_mut(|m| m.set_focus_lock_filter(response.id, all));
        let tab = &self.tabs[self.active];
        for command in ctx.input(|i| keys::commands(&i.events, tab.editable)) {
            tab.send(command);
        }
    }

    fn page_menu(&mut self, response: &egui::Response, actions: &mut Vec<Action>) {
        let tab = &mut self.tabs[self.active];
        response.context_menu(|ui| {
            ui.set_min_width(200.0);
            if let Some(hit) = &tab.hit {
                if let Some(link) = &hit.link_url {
                    if ui.button("Abrir enlace en una pestaña nueva").clicked() {
                        actions.push(Action::OpenInBackground(link.clone()));
                    }
                    if ui.button("Copiar enlace").clicked() {
                        ui.ctx().copy_text(link.clone());
                    }
                    ui.separator();
                }
                if let Some(image) = &hit.image_url {
                    if ui.button("Abrir imagen en una pestaña nueva").clicked() {
                        actions.push(Action::OpenInBackground(image.clone()));
                    }
                    if ui.button("Copiar dirección de la imagen").clicked() {
                        ui.ctx().copy_text(image.clone());
                    }
                    ui.separator();
                }
                if hit.is_editable && ui.button("Pegar").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                }
            }
            if ui.add_enabled(tab.can_go_back, egui::Button::new("Atrás")).clicked() {
                tab.send(TabCommand::GoBack);
            }
            if ui
                .add_enabled(tab.can_go_forward, egui::Button::new("Adelante"))
                .clicked()
            {
                tab.send(TabCommand::GoForward { entry: None });
            }
            if ui.button("Recargar").clicked() {
                tab.reload(false);
            }
        });
    }

    /// La dirección del enlace bajo el ratón y los avisos, sobre la página.
    fn overlays(&self, ctx: &egui::Context, rect: Rect) {
        let label = |id: &str, align: Align2, text: &str| {
            egui::Area::new(Id::new(id))
                .order(egui::Order::Foreground)
                .interactable(false)
                .pivot(align)
                .fixed_pos(align.pos_in_rect(&rect.shrink(4.0)))
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .inner_margin(egui::Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            // `truncate` no sirve en un `Area`, que se encoge hasta dejar tres letras.
                            let text = RichText::new(shorten(text, 110)).small();
                            ui.add(egui::Label::new(text).extend());
                        });
                });
        };
        let tab = &self.tabs[self.active];
        if let Some(url) = tab.hover_url.as_deref().filter(|_| tab.error_page != ErrorPage::Shown) {
            label("hover-url", Align2::LEFT_BOTTOM, url);
        }
        if let Some((notice, _)) = &self.notice {
            label("notice", Align2::CENTER_BOTTOM, notice);
        }
    }
}

fn shorten(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_string(),
    }
}

/// El desplazamiento en puntos, y si viene de un dispositivo que ya da píxeles exactos.
fn wheel_delta(unit: egui::MouseWheelUnit, delta: egui::Vec2, page: f32) -> (egui::Vec2, bool) {
    match unit {
        egui::MouseWheelUnit::Line => (delta * WHEEL_NOTCH, false),
        egui::MouseWheelUnit::Page => (delta * page, false),
        // macOS da las muescas de la rueda en puntos enteros, y el panel táctil con decimales.
        egui::MouseWheelUnit::Point if cfg!(target_os = "macos") && delta == delta.round() => {
            (delta * WHEEL_NOTCH, false)
        }
        egui::MouseWheelUnit::Point => (delta, true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_texts_are_cut_on_a_char() {
        assert_eq!(shorten("óxido", 5), "óxido");
        assert_eq!(shorten("óxidos", 5), "óxido…");
    }

    #[test]
    fn suggestions_wrap_through_the_typed_text() {
        let item = |n: u8| Suggestion {
            url: n.to_string(),
            title: String::new(),
        };
        let mut s = Suggestions {
            items: vec![item(0), item(1)],
            ..Default::default()
        };
        let down: Vec<_> = (0..4)
            .map(|_| {
                s.select_next(true);
                s.selected
            })
            .collect();
        assert_eq!(down, [Some(0), Some(1), None, Some(0)]);
        s.select_next(false);
        assert_eq!(s.selected, None);
        s.select_next(false);
        assert_eq!(s.selected, Some(1));
    }

    #[test]
    fn wheel_notches_animate_and_trackpads_do_not() {
        assert_eq!(
            wheel_delta(egui::MouseWheelUnit::Line, vec2(0.0, -1.0), 600.0),
            (vec2(0.0, -134.0), false)
        );
        assert_eq!(
            wheel_delta(egui::MouseWheelUnit::Point, vec2(0.0, 3.5), 600.0),
            (vec2(0.0, 3.5), true)
        );
    }
}
