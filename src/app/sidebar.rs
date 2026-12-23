//! The bar at the left: navigation, address, bookmarks and tabs.

use super::bookmarks::scroll;
use super::omnibox::Target;
use super::theme::{self, icon_button, icon_font, icons, row_cross, ICON_BUTTON};
use super::ui::Action;
use super::Browser;
use crate::address::{self, HOME};
use crate::tab::ErrorPage;
use crate::text;
use eframe::egui::{self, pos2, vec2, Align, Align2, FontId, Layout, Popup, Rect, RichText, Sense, Stroke, Vec2};
use gosub_engine::events::TabCommand;

pub const WIDTH: f32 = 248.0;
const ROW: f32 = 36.0;

impl Browser {
    pub(super) fn sidebar_contents(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let rect = ui.max_rect();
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
            self.window_buttons(ui);
            // The other four go against the right edge.
            let width = 4.0 * ICON_BUTTON + 3.0 * ui.spacing().item_spacing.x;
            ui.add_space((ui.available_width() - width).max(0.0));
            let hint = if self.sidebar.pinned {
                text::hide_sidebar()
            } else {
                text::pin_sidebar()
            };
            if icon_button(ui, icons::SIDEBAR_SIMPLE, &text::with_keys(hint, "Ctrl+B"), true).clicked() {
                self.sidebar.pinned = !self.sidebar.pinned;
            }
            let tab = &mut self.tabs[self.active];
            if icon_button(
                ui,
                icons::ARROW_LEFT,
                &text::with_keys(text::back(), "Alt+←"),
                tab.can_go_back,
            )
            .clicked()
            {
                tab.send(TabCommand::GoBack);
            }
            if icon_button(
                ui,
                icons::ARROW_RIGHT,
                &text::with_keys(text::forward(), "Alt+→"),
                tab.can_go_forward,
            )
            .clicked()
            {
                tab.send(TabCommand::GoForward { entry: None });
            }
            if tab.loading {
                if icon_button(ui, icons::X, &text::with_keys(text::stop(), "Esc"), true).clicked() {
                    tab.send(TabCommand::CancelNavigation);
                }
            } else if icon_button(
                ui,
                icons::ARROW_CLOCKWISE,
                &text::with_keys(text::reload(), "Ctrl+R"),
                true,
            )
            .clicked()
            {
                tab.reload(false);
            }
        });
    }

    /// Shows the current site. Pressing it opens the address bar.
    fn address_pill(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let palette = theme::of(ui);
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text::address_bar()));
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
        self.bookmark_button(&mut content, actions);
        content.with_layout(Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let label = |text: RichText| egui::Label::new(text).selectable(false);
            if at_home {
                let icon = RichText::new(icons::MAGNIFYING_GLASS).font(icon_font(15.0));
                ui.add(label(icon.color(palette.weak)));
                ui.add(label(RichText::new(text::search_short()).color(palette.weak)).truncate());
                return;
            }
            if address::is_insecure(&tab.url) {
                let icon = RichText::new(icons::WARNING).font(icon_font(15.0));
                ui.add(label(icon.color(palette.warning)).sense(Sense::hover()))
                    .on_hover_text(text::not_encrypted());
            }
            ui.add(label(RichText::new(address::site(&tab.url)).color(palette.text)).truncate());
        });
        if response.clicked() {
            self.open_omnibox(Target::Current);
        }
    }

    fn tab_list(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let scroll_to_active = std::mem::take(&mut self.scroll_to_active);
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
            // Painted, and not added, for the same reason as in `row_cross`.
            egui::Spinner::new()
                .color(palette.accent)
                .paint_at(ui, icon.shrink(1.0));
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

        let close = Rect::from_center_size(rect.right_center() - vec2(18.0, 0.0), Vec2::splat(ICON_BUTTON));
        let closing = row_cross(ui, hovered, close, &text::with_keys(text::close(), "Ctrl+W"));
        let right = if hovered { close.left() } else { rect.right() - 10.0 };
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
        let button = icon_button(ui, icons::DOTS_THREE_CIRCLE, text::menu(), true);
        Popup::menu(&button).show(|ui| self.menu(ui, actions));
        if icon_button(
            ui,
            icons::CLOCK_COUNTER_CLOCKWISE,
            &text::with_keys(text::history(), "Ctrl+H"),
            true,
        )
        .clicked()
        {
            actions.push(Action::ToggleHistory);
        }
        if icon_button(ui, icons::GEAR_SIX, &text::with_keys(text::settings(), "Ctrl+,"), true).clicked() {
            actions.push(Action::ToggleSettings);
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if self.private {
                let accent = theme::of(ui).accent;
                ui.label(RichText::new(text::private()).small().color(accent));
                ui.label(RichText::new(icons::DETECTIVE).font(icon_font(16.0)).color(accent));
            }
            let default_zoom = self.settings.default_zoom;
            let tab = &mut self.tabs[self.active];
            if tab.zoom != default_zoom {
                let text = RichText::new(text::percent(tab.zoom)).small();
                if ui
                    .add(egui::Button::new(text).frame_when_inactive(false))
                    .on_hover_text(text::with_keys(text::reset_zoom(), "Ctrl+0"))
                    .clicked()
                {
                    tab.zoom = default_zoom;
                }
            }
        });
    }

    fn menu(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.set_width(270.0);
        let shift = text::key_shift();
        let item = |text: &str, shortcut: &str| egui::Button::new(text.to_string()).shortcut_text(shortcut.to_string());
        if ui.add(item(text::new_tab(), "Ctrl+T")).clicked() {
            actions.push(Action::NewTab);
        }
        if ui
            .add(item(text::new_private_window(), &format!("Ctrl+{shift}+P")))
            .clicked()
        {
            actions.push(Action::NewPrivateWindow);
        }
        let reopen = item(text::reopen_tab(), &format!("Ctrl+{shift}+T"));
        if ui.add_enabled(!self.closed.is_empty(), reopen).clicked() {
            actions.push(Action::ReopenTab);
        }
        if ui
            .add(item(text::home_page(), &format!("Alt+{}", text::key_home())))
            .clicked()
        {
            self.tab().navigate(HOME.to_string());
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.add_space(ui.spacing().button_padding.x);
            ui.label(text::zoom());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let tab = self.tab();
                if icon_button(ui, icons::PLUS, &text::with_keys(text::zoom_in(), "Ctrl++"), true).clicked() {
                    tab.zoom_step(true);
                }
                ui.label(text::percent(tab.zoom));
                if icon_button(ui, icons::MINUS, &text::with_keys(text::zoom_out(), "Ctrl+-"), true).clicked() {
                    tab.zoom_step(false);
                }
            });
        });
        ui.separator();
        let pin = if self.sidebar.pinned {
            text::hide_sidebar()
        } else {
            text::pin_sidebar()
        };
        if ui.add(item(pin, "Ctrl+B")).clicked() {
            self.sidebar.pinned = !self.sidebar.pinned;
        }
        let pin = if self.bookmark_bar.pinned {
            text::hide_bookmark_bar()
        } else {
            text::pin_bookmark_bar()
        };
        if ui.add(item(pin, &format!("Ctrl+{shift}+B"))).clicked() {
            self.bookmark_bar.pinned = !self.bookmark_bar.pinned;
        }
        ui.separator();
        if ui.add(item(text::history(), "Ctrl+H")).clicked() {
            actions.push(Action::ToggleHistory);
        }
        if ui.add(item(text::settings(), "Ctrl+,")).clicked() {
            actions.push(Action::ToggleSettings);
        }
    }
}

fn new_tab_row(ui: &mut egui::Ui) -> egui::Response {
    let palette = theme::of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text::new_tab()));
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
        text::new_tab(),
        FontId::proportional(13.5),
        color,
    );
    response.on_hover_text("Ctrl+T")
}
