//! What is drawn on every frame: the page, and what goes over it.

use super::omnibox::Target;
use super::theme::{self, icon_button, icons};
use super::{sidebar, Browser};
use crate::downloads::{format_size, Download, State};
use crate::keys;
use crate::tab::ErrorPage;
use eframe::egui::{
    self, epaint::RectShape, pos2, vec2, Align, Align2, Color32, Id, Layout, PointerButton, Pos2, Rect, RichText,
    Sense, Vec2,
};
use egui::emath::GuiRounding as _;
use gosub_engine::events::{CursorShape, DownloadId, MouseButton, TabCommand};

/// CSS pixels per wheel notch, the same as in the engine's examples.
const WHEEL_NOTCH: f32 = 134.0;

pub const PAGE_RADIUS: f32 = 10.0;

/// What was asked for while drawing. It is done at the end: halfway through, the tabs are borrowed.
pub enum Action {
    Activate(usize),
    Close(usize),
    Revive(usize),
    NewTab,
    ReopenTab,
    OpenInBackground(String),
    Go(String, Target),
    ToggleBookmark,
    RemoveBookmark(String),
    NewPrivateWindow,
    ToggleHistory,
    ToggleSettings,
    AcceptDownload(DownloadId),
    CancelDownload(DownloadId),
    DismissDownload(DownloadId),
}

impl Browser {
    pub(super) fn draw(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let mut actions = Vec::new();
        let ctx = ui.ctx().clone();
        let window = ui.max_rect();
        self.window_frame(ui, window);
        self.sidebar(ui, window, &mut actions);

        let left = if self.sidebar.pinned {
            sidebar::WIDTH
        } else {
            sidebar::GAP
        };
        let page = Rect::from_min_max(
            window.min + vec2(left, sidebar::GAP),
            window.max - Vec2::splat(sidebar::GAP),
        )
        .round_to_pixels(ctx.pixels_per_point());
        self.page(ui, page, frame, &mut actions);
        self.overlays(&ctx, page);
        self.download_cards(&ctx, page, &mut actions);
        self.draw_omnibox(&ctx, page, &mut actions);
        self.draw_panel(&ctx, page, &mut actions);

        for action in actions {
            self.apply(action, &ctx, frame);
        }
    }

    fn apply(&mut self, action: Action, ctx: &egui::Context, frame: &eframe::Frame) {
        match action {
            Action::Activate(index) => self.activate(index),
            Action::Close(index) => self.close_tab(index, ctx, frame),
            Action::Revive(index) => self.revive(index, frame),
            Action::NewTab => self.open_omnibox(Target::NewTab),
            Action::ReopenTab => self.reopen_tab(),
            Action::OpenInBackground(url) => {
                self.open_tab(url, false);
                // Otherwise, with the sidebar hidden, it would look as if nothing had happened.
                self.sidebar.peek(ctx);
            }
            Action::Go(input, target) => self.go(&input, target),
            Action::ToggleBookmark => self.toggle_bookmark(ctx),
            Action::RemoveBookmark(url) => self.remove_bookmark(&url, ctx),
            Action::NewPrivateWindow => self.new_private_window(),
            Action::ToggleHistory => self.toggle_history(),
            Action::ToggleSettings => self.toggle_settings(),
            Action::AcceptDownload(id) => {
                let Some(dir) = self.settings.downloads() else {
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

    /// A download belongs to the tab that started it, which may not be the current one.
    fn send_to_download_tab(&mut self, id: DownloadId, command: TabCommand) {
        let tab = self.downloads.list.iter().find(|d| d.id == id).map(|d| d.tab);
        if let Some(index) = tab.and_then(|tab| self.index_of(tab)) {
            self.tabs[index].send(command);
        }
    }

    // ── The page ────────────────────────────────────────────────────────────

    fn page(&mut self, ui: &mut egui::Ui, rect: Rect, frame: &eframe::Frame, actions: &mut Vec<Action>) {
        let ctx = ui.ctx().clone();
        let palette = theme::of(ui);
        self.page_size = rect.size();
        let active = self.active;
        let tab = &mut self.tabs[active];

        if let Some(error) = &tab.crashed {
            ui.painter().rect_filled(rect, PAGE_RADIUS, palette.page);
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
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
        let texture = tab.texture(&self.engine, frame).map(|(texture, [width, height])| {
            // At its own size and not that of its place: while the window is being resized the
            // texture lags a little behind, and stretching it would distort it.
            let size = vec2(width as f32, height as f32) / ctx.pixels_per_point();
            (texture, size)
        });
        // Only where the texture does not reach: under it, it would show at the corners.
        if texture.is_none_or(|(_, size)| size.x < rect.width() || size.y < rect.height()) {
            ui.painter().rect_filled(rect, PAGE_RADIUS, palette.page);
        }
        if let Some((texture, size)) = texture {
            let visible = Rect::from_min_size(rect.min, size.min(rect.size()));
            let uv = Rect::from_min_max(Pos2::ZERO, (visible.size() / size).to_pos2());
            ui.painter()
                .add(RectShape::filled(visible, PAGE_RADIUS, Color32::WHITE).with_texture(texture, uv));
        }
        let loading = tab.loading;
        loading_bar(ui, rect, Id::new("loading").with(tab.id()), loading);

        if std::mem::take(&mut self.focus_page) {
            response.request_focus();
        }
        self.page_pointer(&ctx, rect, &response, actions);
        // The address bar is drawn later, but what is typed already belongs to it.
        if self.omnibox.is_none() && self.panel.is_none() {
            self.page_keyboard(&ctx, &response);
        }
        self.page_menu(&response, actions);
        if self.panel.is_some() {
            ui.painter()
                .rect_filled(rect, PAGE_RADIUS, Color32::from_black_alpha(90));
        }
    }

    fn page_pointer(&mut self, ctx: &egui::Context, rect: Rect, response: &egui::Response, actions: &mut Vec<Action>) {
        let tab = &mut self.tabs[self.active];
        // `contains_pointer` leaves out what a menu or the suggestions cover.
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
                    // The engine smooths wheel scrolling; that of a touchpad comes smoothed
                    // already, which is why egui's own is not used.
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
        // Without this egui would use Tab and the arrows to move the focus around its buttons.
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

    /// The address of the link under the mouse and the notices, over the page.
    fn overlays(&self, ctx: &egui::Context, page: Rect) {
        let label = |id: &str, align: Align2, text: &str| {
            egui::Area::new(Id::new(id))
                .order(egui::Order::Middle)
                .interactable(false)
                .pivot(align)
                .fixed_pos(align.pos_in_rect(&page.shrink(8.0)))
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .corner_radius(9)
                        .inner_margin(egui::Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            // `truncate` is no use in an `Area`, which shrinks until three letters
                            // are left.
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

    // ── Descargas ───────────────────────────────────────────────────────────

    /// A card for each download, stacked in the corner of the page.
    fn download_cards(&self, ctx: &egui::Context, page: Rect, actions: &mut Vec<Action>) {
        if self.downloads.list.is_empty() {
            return;
        }
        const WIDTH: f32 = 320.0;
        const MAX_CARDS: usize = 5;
        egui::Area::new(Id::new("downloads"))
            .order(egui::Order::Middle)
            .movable(false)
            .pivot(Align2::RIGHT_BOTTOM)
            .fixed_pos(page.shrink(12.0).max)
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                ui.spacing_mut().item_spacing.y = 8.0;
                let list = &self.downloads.list;
                if let Some(more @ 1..) = list.len().checked_sub(MAX_CARDS) {
                    egui::Frame::popup(ui.style())
                        .inner_margin(egui::Margin::symmetric(12, 6))
                        .show(ui, |ui| ui.small(format!("Y {more} más")));
                }
                for download in list.iter().take(MAX_CARDS) {
                    egui::Frame::popup(ui.style()).inner_margin(12).show(ui, |ui| {
                        ui.set_width(WIDTH - 26.0);
                        ui.spacing_mut().item_spacing.y = 6.0;
                        download_card(ui, download, actions);
                    });
                }
            });
    }
}

fn download_card(ui: &mut egui::Ui, download: &Download, actions: &mut Vec<Action>) {
    let palette = theme::of(ui);
    let id = download.id;
    let finished = matches!(download.state, State::Done { .. } | State::Failed { .. });
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if finished && icon_button(ui, icons::X, "Cerrar", true).clicked() {
                actions.push(Action::DismissDownload(id));
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(&download.name).truncate())
                    .on_hover_text(&download.name);
            });
        });
    });

    let small = |text: String| egui::Label::new(RichText::new(text).small().color(palette.weak));
    let total = download.total.map(format_size);
    match &download.state {
        State::Offered { .. } => {
            let size = total.map(|t| format!(" · {t}")).unwrap_or_default();
            ui.add(small(format!("{}{size}", download.host)).truncate());
            ui.horizontal(|ui| {
                let save = RichText::new("Guardar").color(palette.popup);
                if ui.add(egui::Button::new(save).fill(palette.accent)).clicked() {
                    actions.push(Action::AcceptDownload(id));
                }
                if ui.button("Descartar").clicked() {
                    actions.push(Action::DismissDownload(id));
                }
            });
        }
        State::Running { received } => {
            let bar = download
                .total
                .filter(|t| *t > 0)
                .map(|total| egui::ProgressBar::new(*received as f32 / total as f32));
            // Without knowing the size, all it can show is that it moves on.
            let bar = bar.unwrap_or_else(|| egui::ProgressBar::new(1.0).animate(true));
            ui.add(bar.desired_height(4.0).fill(palette.accent));
            ui.horizontal(|ui| {
                let total = total.map(|t| format!(" de {t}")).unwrap_or_default();
                ui.add(small(format!("{}{total}", format_size(*received))));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Cancelar").clicked() {
                        actions.push(Action::CancelDownload(id));
                    }
                });
            });
        }
        State::Done { path } => {
            let folder = path.parent().unwrap_or(path).display();
            ui.add(small(format!("Guardado en {folder}")).truncate())
                .on_hover_text(path.display().to_string());
        }
        State::Failed { error } => {
            let text = RichText::new(format!("Ha fallado: {error}")).small();
            ui.colored_label(ui.visuals().error_fg_color, text);
        }
    }
}

/// A stroke that runs along the top edge while loading: with the sidebar hidden, nothing else
/// tells.
fn loading_bar(ui: &egui::Ui, page: Rect, id: Id, loading: bool) {
    // It fades in, so it does not get to show on a quick load.
    let opacity = ui.ctx().animate_bool_with_time(id, loading, 0.35);
    if opacity == 0.0 {
        return;
    }
    let track = page.x_range().shrink(PAGE_RADIUS);
    let phase = (ui.input(|i| i.time) / 1.3).fract() as f32;
    let length = track.span() * 0.28;
    let start = egui::lerp(track.min - length..=track.max, phase);
    let bar = Rect::from_min_max(
        pos2(start.max(track.min), page.top() + 1.0),
        pos2((start + length).min(track.max), page.top() + 3.0),
    );
    let color = theme::of(ui).accent.gamma_multiply(opacity);
    ui.painter().rect_filled(bar, 1.0, color);
    ui.ctx().request_repaint();
}

/// The title of a page and its address, on one line that is cut where it does not fit.
pub fn link_text(ui: &mut egui::Ui, rect: Rect, title: &str, url: &str) {
    let palette = theme::of(ui);
    let mut text = egui::text::LayoutJob::default();
    let font = egui::TextStyle::Body.resolve(ui.style());
    if !title.trim().is_empty() {
        text.append(title, 0.0, egui::TextFormat::simple(font.clone(), palette.text));
        text.append("   ", 0.0, egui::TextFormat::default());
    }
    text.append(url, 0.0, egui::TextFormat::simple(font, palette.weak));
    ui.new_child(
        egui::UiBuilder::new()
            .id_salt(url)
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    )
    .add(
        egui::Label::new(text)
            .truncate()
            .selectable(false)
            .sense(Sense::hover()),
    );
}

pub fn shorten(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_string(),
    }
}

/// The distance in points, and whether it comes from a device that already gives exact pixels.
fn wheel_delta(unit: egui::MouseWheelUnit, delta: egui::Vec2, page: f32) -> (egui::Vec2, bool) {
    match unit {
        egui::MouseWheelUnit::Line => (delta * WHEEL_NOTCH, false),
        egui::MouseWheelUnit::Page => (delta * page, false),
        // macOS reports wheel notches in whole points, and the touchpad with decimals.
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
