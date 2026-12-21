//! The sidebar: navigation, address, bookmarks and tabs. It is hidden and slides over the page when
//! the mouse reaches the left edge, unless it is pinned.

use super::omnibox::Target;
use super::theme::{self, icon_button, icon_font, icons, tinted_icon_button};
use super::ui::{Action, PAGE_RADIUS};
use super::Browser;
use crate::address::{self, HOME};
use crate::tab::ErrorPage;
use eframe::egui::{
    self, pos2, vec2, Align, Align2, FontId, Id, Layout, Popup, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};
use egui::scroll_area::{DragScroll, ScrollSource};
use gosub_engine::events::TabCommand;

pub const WIDTH: f32 = 248.0;
/// The gap between the page, the sidebar and the edge of the window.
pub const GAP: f32 = 8.0;

const ROW: f32 = 36.0;
const TILES_PER_ROW: usize = 4;
const TILE_HEIGHT: f32 = 42.0;

const SLIDE_TIME: f32 = 0.16;
/// How long it stays once the mouse leaves, in case it comes back.
const LINGER: f64 = 0.3;
/// How long it shows when switching tabs from the keyboard.
const PEEK: f64 = 1.1;

#[derive(Default)]
pub struct Sidebar {
    pub pinned: bool,
    pub scroll_to_active: bool,
    /// Until when it shows if it is not pinned, on egui's clock.
    until: f64,
    /// Some of it is visible, even if it is still sliding in.
    shown: bool,
}

impl Sidebar {
    pub fn new(pinned: bool) -> Self {
        Self {
            pinned,
            ..Default::default()
        }
    }

    /// Shows it for a moment, for what happens to the tabs while the mouse is elsewhere.
    pub fn peek(&mut self, ctx: &egui::Context) {
        self.until = self.until.max(ctx.input(|i| i.time) + PEEK);
        ctx.request_repaint();
    }

    fn wanted(&mut self, ctx: &egui::Context, window: Rect, page_pressed: bool) -> bool {
        let panel = panel_rect(window).expand(GAP);
        let (now, hovered) = ctx.input(|i| {
            // Every movement and not just the last one: with a fast mouse, the one that touches the
            // edge may be in the middle.
            let at_edge = |p: Pos2| p.x <= window.left() + GAP;
            let touched = i
                .events
                .iter()
                .any(|e| matches!(e, egui::Event::PointerMoved(p) if at_edge(*p)));
            let over = self.shown && i.pointer.latest_pos().is_some_and(|p| panel.contains(p));
            (i.time, over || (touched && !page_pressed))
        });
        if hovered || (self.shown && Popup::is_any_open(ctx)) {
            self.until = self.until.max(now + LINGER);
        }
        let left = self.until - now;
        if left > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
        left > 0.0
    }
}

fn panel_rect(window: Rect) -> Rect {
    Rect::from_min_max(
        window.min + Vec2::splat(GAP),
        pos2(window.left() + GAP + WIDTH, window.bottom() - GAP),
    )
}

impl Browser {
    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui, window: Rect, actions: &mut Vec<Action>) {
        if self.sidebar.pinned {
            let rect = Rect::from_min_size(window.min, vec2(WIDTH, window.height())).shrink(GAP);
            let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("sidebar").max_rect(rect));
            self.sidebar_contents(&mut ui, actions);
            return;
        }

        let ctx = ui.ctx().clone();
        let page_pressed = self.tab().pressed;
        let wanted = self.sidebar.wanted(&ctx, window, page_pressed);
        let slide = ctx.animate_bool_with_time_and_easing(
            Id::new("sidebar-slide"),
            wanted,
            SLIDE_TIME,
            egui::emath::easing::cubic_out,
        );
        self.sidebar.shown = slide > 0.0;
        if !self.sidebar.shown {
            return;
        }
        let rect = panel_rect(window);
        let palette = theme::of(ui);
        // Completely out, shadow included.
        let hidden = -(WIDTH + 40.0);
        egui::Area::new(Id::new("sidebar"))
            .order(egui::Order::Middle)
            .constrain(false)
            .movable(false)
            .fade_in(false)
            .fixed_pos(pos2(egui::lerp(hidden..=rect.left(), slide), rect.top()))
            .show(&ctx, |ui| {
                egui::Frame::new()
                    .fill(palette.panel)
                    .corner_radius(PAGE_RADIUS)
                    .stroke(Stroke::new(1.0, palette.outline))
                    .shadow(theme::shadow(palette, 32))
                    .show(ui, |ui| {
                        // The border of the frame takes one point on each side.
                        let (inner, _) = ui.allocate_exact_size(rect.size() - Vec2::splat(2.0), Sense::hover());
                        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner.shrink(GAP - 1.0)));
                        self.sidebar_contents(&mut ui, actions);
                    });
            });
    }

    fn sidebar_contents(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let rect = ui.max_rect();
        // Below everything else: it only gets what falls in a gap.
        let background = ui.interact(rect, Id::new("sidebar-drag"), Sense::click_and_drag());
        self.drag_window(&background);

        self.navigation_row(ui);
        ui.add_space(4.0);
        self.address_pill(ui, actions);
        if !self.bookmarks.is_empty() {
            ui.add_space(4.0);
            self.bookmark_tiles(ui, actions);
        }
        ui.add_space(8.0);
        ui.painter().hline(
            rect.x_range().shrink(4.0),
            ui.cursor().top(),
            Stroke::new(1.0, theme::of(ui).border),
        );
        ui.add_space(8.0);

        let footer = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 28.0), rect.max);
        let list = ui
            .available_rect_before_wrap()
            .with_max_y(footer.top() - ui.spacing().item_spacing.y);
        let mut ui_list = ui.new_child(egui::UiBuilder::new().id_salt("tabs").max_rect(list));
        self.tab_list(&mut ui_list, actions);
        let mut ui_footer = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("footer")
                .max_rect(footer)
                .layout(Layout::left_to_right(Align::Center)),
        );
        self.footer(&mut ui_footer, actions);
    }

    fn navigation_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let hint = if self.sidebar.pinned {
                "Ocultar la barra lateral (Ctrl+B)"
            } else {
                "Dejar fija la barra lateral (Ctrl+B)"
            };
            if icon_button(ui, icons::SIDEBAR_SIMPLE, hint, true).clicked() {
                self.sidebar.pinned = !self.sidebar.pinned;
            }
            let tab = &mut self.tabs[self.active];
            if icon_button(ui, icons::ARROW_LEFT, "Atrás (Alt+←)", tab.can_go_back).clicked() {
                tab.send(TabCommand::GoBack);
            }
            if icon_button(ui, icons::ARROW_RIGHT, "Adelante (Alt+→)", tab.can_go_forward).clicked() {
                tab.send(TabCommand::GoForward { entry: None });
            }
            if tab.loading {
                if icon_button(ui, icons::X, "Detener (Esc)", true).clicked() {
                    tab.send(TabCommand::CancelNavigation);
                }
            } else if icon_button(ui, icons::ARROW_CLOCKWISE, "Recargar (Ctrl+R)", true).clicked() {
                tab.reload(false);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.window_buttons(ui));
        });
    }

    /// Shows the current site. Pressing it opens the address bar.
    fn address_pill(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let palette = theme::of(ui);
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Barra de direcciones"));
        let fill = if response.hovered() {
            palette.active
        } else {
            palette.hover
        };
        ui.painter().rect_filled(rect, 10.0, fill);

        let tab = &self.tabs[self.active];
        let at_home = address::display(&tab.url).is_empty();
        let mut content = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect.shrink2(vec2(10.0, 0.0)).with_max_x(rect.right() - 4.0))
                .layout(Layout::right_to_left(Align::Center)),
        );
        if !at_home && tab.error_page == ErrorPage::None {
            let (tint, hint) = if self.is_bookmarked(&tab.url) {
                (palette.accent, "Quitar de marcadores (Ctrl+D)")
            } else {
                (palette.weak, "Añadir a marcadores (Ctrl+D)")
            };
            if tinted_icon_button(&mut content, icons::BOOKMARK_SIMPLE, hint, true, tint).clicked() {
                actions.push(Action::ToggleBookmark);
            }
        }
        content.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let label = |text: RichText| egui::Label::new(text).selectable(false);
            if at_home {
                let icon = RichText::new(icons::MAGNIFYING_GLASS).font(icon_font(15.0));
                ui.add(label(icon.color(palette.weak)));
                ui.add(label(RichText::new("Busca o escribe…").color(palette.weak)).truncate());
                return;
            }
            if address::is_insecure(&tab.url) {
                let icon = RichText::new(icons::WARNING).font(icon_font(15.0));
                ui.add(label(icon.color(palette.warning)).sense(Sense::hover()))
                    .on_hover_text("La conexión con este sitio no está cifrada");
            }
            ui.add(label(RichText::new(address::site(&tab.url)).color(palette.text)).truncate());
        });
        if response.clicked() {
            self.open_omnibox(Target::Current);
        }
    }

    /// The bookmarks, as a grid of icons.
    fn bookmark_tiles(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        const SPACE: f32 = 6.0;
        let palette = theme::of(ui);
        let width = (ui.available_width() - SPACE * (TILES_PER_ROW - 1) as f32) / TILES_PER_ROW as f32;
        let current = &self.tabs[self.active].url;
        scroll("bookmarks")
            .max_height(3.0 * TILE_HEIGHT + 2.5 * SPACE)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(SPACE);
                for row in self.bookmarks.chunks(TILES_PER_ROW) {
                    ui.horizontal(|ui| {
                        for bookmark in row {
                            let (rect, response) = ui.allocate_exact_size(vec2(width, TILE_HEIGHT), Sense::click());
                            response.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &bookmark.title)
                            });
                            let fill = if response.hovered() {
                                palette.active
                            } else {
                                palette.hover
                            };
                            ui.painter().rect_filled(rect, 10.0, fill);
                            if bookmark.url == *current {
                                let stroke = Stroke::new(1.5, palette.accent);
                                ui.painter().rect_stroke(rect, 10.0, stroke, StrokeKind::Inside);
                            }
                            match &bookmark.icon {
                                Some(icon) => {
                                    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(18.0));
                                    egui::Image::new((icon.id(), icon_rect.size())).paint_at(ui, icon_rect);
                                }
                                None => {
                                    let initial = address::site(&bookmark.url).chars().next().unwrap_or('?');
                                    let initial: String = initial.to_uppercase().collect();
                                    let font = FontId::proportional(16.0);
                                    let center = Align2::CENTER_CENTER;
                                    ui.painter().text(rect.center(), center, initial, font, palette.weak);
                                }
                            }
                            let response = response.on_hover_text(format!("{}\n{}", bookmark.title, bookmark.url));
                            if response.clicked() {
                                actions.push(Action::Go(bookmark.url.clone(), Target::Current));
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
                }
            });
    }

    fn tab_list(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let scroll_to_active = std::mem::take(&mut self.sidebar.scroll_to_active);
        scroll("tab-list").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            for index in 0..self.tabs.len() {
                let rect = self.tab_row(ui, index, actions);
                if scroll_to_active && index == self.active {
                    ui.scroll_to_rect(rect, None);
                }
            }
            if new_tab_row(ui).clicked() {
                actions.push(Action::NewTab);
            }
        });
    }

    fn tab_row(&self, ui: &mut egui::Ui, index: usize, actions: &mut Vec<Action>) -> Rect {
        let palette = theme::of(ui);
        let tab = &self.tabs[index];
        let active = index == self.active;
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
        response
            .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, active, tab.label()));
        // `hovered` stops being true over the cross, which is on top.
        let hovered = ui.rect_contains_pointer(rect);
        if active || hovered {
            let fill = if active { palette.active } else { palette.hover };
            ui.painter().rect_filled(rect, 9.0, fill);
        }

        let icon = Rect::from_center_size(rect.left_center() + vec2(18.0, 0.0), Vec2::splat(16.0));
        if tab.loading {
            ui.put(icon, egui::Spinner::new().size(14.0).color(palette.accent));
        } else if let Some(favicon) = &tab.favicon {
            egui::Image::new((favicon.id(), icon.size())).paint_at(ui, icon);
        } else {
            let glyph = if tab.crashed.is_some() || tab.error_page != ErrorPage::None {
                icons::WARNING_CIRCLE
            } else if tab.url == HOME {
                icons::HOUSE_SIMPLE
            } else {
                icons::GLOBE_SIMPLE
            };
            ui.painter().text(
                icon.center(),
                Align2::CENTER_CENTER,
                glyph,
                icon_font(16.0),
                palette.weak,
            );
        }

        let mut closing = false;
        let mut right = rect.right() - 10.0;
        if hovered {
            let close = Rect::from_center_size(rect.right_center() - vec2(18.0, 0.0), Vec2::splat(28.0));
            right = close.left();
            let mut ui = ui.new_child(egui::UiBuilder::new().id_salt(("close", index)).max_rect(close));
            closing = icon_button(&mut ui, icons::X, "Cerrar (Ctrl+W)", true).clicked();
        }
        let color = if active { palette.text } else { palette.weak };
        let text = Rect::from_min_max(pos2(icon.right() + 10.0, rect.top()), pos2(right, rect.bottom()));
        ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("label", index))
                .max_rect(text)
                .layout(Layout::left_to_right(Align::Center)),
        )
        .add(
            egui::Label::new(RichText::new(tab.label()).color(color))
                .truncate()
                .selectable(false)
                .sense(Sense::hover()),
        );

        if closing || response.middle_clicked() {
            actions.push(Action::Close(index));
        } else if response.clicked() {
            actions.push(Action::Activate(index));
        }
        rect
    }

    fn footer(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let button = icon_button(ui, icons::DOTS_THREE_CIRCLE, "Menú", true);
        Popup::menu(&button).show(|ui| self.menu(ui, actions));
        if icon_button(ui, icons::CLOCK_COUNTER_CLOCKWISE, "Historial (Ctrl+H)", true).clicked() {
            actions.push(Action::ToggleHistory);
        }
        if icon_button(ui, icons::GEAR_SIX, "Ajustes (Ctrl+,)", true).clicked() {
            actions.push(Action::ToggleSettings);
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if self.private {
                let accent = theme::of(ui).accent;
                ui.label(RichText::new("Incógnito").small().color(accent));
                ui.label(RichText::new(icons::DETECTIVE).font(icon_font(16.0)).color(accent));
            }
            let default_zoom = self.settings.default_zoom;
            let tab = &mut self.tabs[self.active];
            if tab.zoom != default_zoom {
                let text = RichText::new(format!("{:.0} %", tab.zoom * 100.0)).small();
                if ui
                    .add(egui::Button::new(text).frame_when_inactive(false))
                    .on_hover_text("Restablecer el zoom (Ctrl+0)")
                    .clicked()
                {
                    tab.zoom = default_zoom;
                }
            }
        });
    }

    fn menu(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.set_width(270.0);
        let item = |text: &str, shortcut: &str| egui::Button::new(text.to_string()).shortcut_text(shortcut.to_string());
        if ui.add(item("Nueva pestaña", "Ctrl+T")).clicked() {
            actions.push(Action::NewTab);
        }
        if ui.add(item("Nueva ventana de incógnito", "Ctrl+Mayús+P")).clicked() {
            actions.push(Action::NewPrivateWindow);
        }
        let reopen = item("Reabrir pestaña cerrada", "Ctrl+Mayús+T");
        if ui.add_enabled(!self.closed.is_empty(), reopen).clicked() {
            actions.push(Action::ReopenTab);
        }
        if ui.add(item("Página de inicio", "Alt+Inicio")).clicked() {
            self.tab().navigate(HOME.to_string());
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.add_space(ui.spacing().button_padding.x);
            ui.label("Zoom");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let tab = self.tab();
                if icon_button(ui, icons::PLUS, "Ampliar (Ctrl++)", true).clicked() {
                    tab.zoom_step(true);
                }
                ui.label(format!("{:.0} %", tab.zoom * 100.0));
                if icon_button(ui, icons::MINUS, "Reducir (Ctrl+-)", true).clicked() {
                    tab.zoom_step(false);
                }
            });
        });
        ui.separator();
        let pin = if self.sidebar.pinned {
            "Ocultar la barra lateral"
        } else {
            "Dejar fija la barra lateral"
        };
        if ui.add(item(pin, "Ctrl+B")).clicked() {
            self.sidebar.pinned = !self.sidebar.pinned;
        }
        ui.separator();
        if ui.add(item("Historial", "Ctrl+H")).clicked() {
            actions.push(Action::ToggleHistory);
        }
        if ui.add(item("Ajustes", "Ctrl+,")).clicked() {
            actions.push(Action::ToggleSettings);
        }
    }
}

/// Not scrolled by dragging: in the gaps, dragging moves the window.
fn scroll(id: &str) -> egui::ScrollArea {
    egui::ScrollArea::vertical().id_salt(id).scroll_source(ScrollSource {
        drag: DragScroll::Never,
        ..ScrollSource::ALL
    })
}

fn new_tab_row(ui: &mut egui::Ui) -> egui::Response {
    let palette = theme::of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Nueva pestaña"));
    let color = if response.hovered() {
        ui.painter().rect_filled(rect, 9.0, palette.hover);
        palette.text
    } else {
        palette.weak
    };
    let center = rect.left_center() + vec2(18.0, 0.0);
    ui.painter()
        .text(center, Align2::CENTER_CENTER, icons::PLUS, icon_font(16.0), color);
    ui.painter().text(
        center + vec2(18.0, 0.0),
        Align2::LEFT_CENTER,
        "Nueva pestaña",
        FontId::proportional(13.5),
        color,
    );
    response.on_hover_text("Ctrl+T")
}
