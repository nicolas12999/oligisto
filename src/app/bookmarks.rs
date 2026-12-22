//! The bookmarks: the bar at the right, which lists them by name, and the grid of icons in the
//! sidebar.

use super::omnibox::Target;
use super::theme::{self, icon_button, icons, tinted_icon_button, Palette};
use super::ui::Action;
use super::{BookmarkTile, Browser};
use crate::address;
use crate::tab::ErrorPage;
use crate::text;
use eframe::egui::{
    self, pos2, vec2, Align, Align2, FontId, Layout, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Vec2,
};
use egui::scroll_area::{DragScroll, ScrollSource};

/// Of the bar.
pub const WIDTH: f32 = 232.0;

const ROW: f32 = 36.0;
const TILES_PER_ROW: usize = 4;
const TILE_HEIGHT: f32 = 42.0;

impl Browser {
    pub(super) fn bookmark_bar_contents(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let palette = theme::of(ui);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.add_space(8.0);
            ui.add(egui::Label::new(RichText::new(text::bookmarks()).color(palette.weak)).selectable(false));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (icon, hint) = if self.bookmark_bar.pinned {
                    (icons::PUSH_PIN_SLASH, text::hide_bookmark_bar())
                } else {
                    (icons::PUSH_PIN, text::pin_bookmark_bar())
                };
                let keys = format!("Ctrl+{}+B", text::key_shift());
                if icon_button(ui, icon, &text::with_keys(hint, &keys), true).clicked() {
                    self.bookmark_bar.pinned = !self.bookmark_bar.pinned;
                }
                self.bookmark_button(ui, actions);
            });
        });
        ui.add_space(4.0);
        if self.bookmarks.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                let hint = RichText::new(text::no_bookmarks()).small().color(palette.weak);
                ui.add(egui::Label::new(hint).wrap().selectable(false));
            });
            return;
        }
        let current = &self.tabs[self.active].url;
        ui.spacing_mut().item_spacing.y = 3.0;
        scroll("bookmark-list")
            .auto_shrink([false, false])
            .show_rows(ui, ROW, self.bookmarks.len(), |ui, range| {
                for bookmark in &self.bookmarks[range] {
                    bookmark_row(ui, bookmark, bookmark.url == *current, actions);
                }
            });
    }

    /// Adds the current page to the bookmarks or removes it. Nothing, if it cannot be one.
    pub(super) fn bookmark_button(&self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let palette = theme::of(ui);
        let tab = &self.tabs[self.active];
        if address::display(&tab.url).is_empty() || tab.error_page != ErrorPage::None {
            return;
        }
        let (tint, hint) = if self.is_bookmarked(&tab.url) {
            (palette.accent, text::remove_from_bookmarks())
        } else {
            (palette.weak, text::add_to_bookmarks())
        };
        let hint = text::with_keys(hint, "Ctrl+D");
        if tinted_icon_button(ui, icons::BOOKMARK_SIMPLE, &hint, true, tint).clicked() {
            actions.push(Action::ToggleBookmark);
        }
    }

    /// The bookmarks, as a grid of icons.
    pub(super) fn bookmark_tiles(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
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
                            icon(ui, bookmark, rect.center(), 18.0, palette);
                            interact(response, bookmark, actions);
                        }
                    });
                }
            });
    }
}

fn bookmark_row(ui: &mut egui::Ui, bookmark: &BookmarkTile, current: bool, actions: &mut Vec<Action>) {
    let palette = theme::of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    if current || response.hovered() {
        let fill = if current { palette.active } else { palette.hover };
        ui.painter().rect_filled(rect, 9.0, fill);
    }
    let center = rect.left_center() + vec2(18.0, 0.0);
    icon(ui, bookmark, center, 16.0, palette);

    let site;
    let title = if bookmark.title.trim().is_empty() {
        site = address::site(&bookmark.url);
        &site
    } else {
        &bookmark.title
    };
    let place = Rect::from_min_max(
        pos2(center.x + 18.0, rect.top()),
        pos2(rect.right() - 10.0, rect.bottom()),
    );
    ui.new_child(
        egui::UiBuilder::new()
            .id_salt(&bookmark.url)
            .max_rect(place)
            .layout(Layout::left_to_right(Align::Center)),
    )
    .add(
        egui::Label::new(RichText::new(title).color(palette.text))
            .truncate()
            .selectable(false)
            .sense(Sense::hover()),
    );
    interact(response, bookmark, actions);
}

/// The icon of the site, or its initial if it has none.
fn icon(ui: &egui::Ui, bookmark: &BookmarkTile, center: Pos2, size: f32, palette: &Palette) {
    match &bookmark.icon {
        Some(icon) => {
            let rect = Rect::from_center_size(center, Vec2::splat(size));
            egui::Image::new((icon.id(), rect.size())).paint_at(ui, rect);
        }
        None => {
            let initial = address::site(&bookmark.url).chars().next().unwrap_or('?');
            let initial: String = initial.to_uppercase().collect();
            let font = FontId::proportional(size - 2.0);
            ui.painter()
                .text(center, Align2::CENTER_CENTER, initial, font, palette.weak);
        }
    }
}

/// What a bookmark does when it is pressed, wherever it is drawn.
fn interact(response: Response, bookmark: &BookmarkTile, actions: &mut Vec<Action>) {
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &bookmark.title));
    let response = response.on_hover_text(format!("{}\n{}", bookmark.title, bookmark.url));
    if response.clicked() {
        actions.push(Action::Go(bookmark.url.clone(), Target::Current));
    }
    if response.middle_clicked() {
        actions.push(Action::OpenInBackground(bookmark.url.clone()));
    }
    response.context_menu(|ui| {
        if ui.button(text::open_in_new_tab()).clicked() {
            actions.push(Action::OpenInBackground(bookmark.url.clone()));
        }
        if ui.button(text::delete()).clicked() {
            actions.push(Action::RemoveBookmark(bookmark.url.clone()));
        }
    });
}

/// Not scrolled by dragging: in the gaps, dragging moves the window.
pub fn scroll(id: &str) -> egui::ScrollArea {
    egui::ScrollArea::vertical().id_salt(id).scroll_source(ScrollSource {
        drag: DragScroll::Never,
        ..ScrollSource::ALL
    })
}
