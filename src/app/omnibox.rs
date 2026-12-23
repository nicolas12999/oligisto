//! The address bar, which floats over the page while it is used.

use super::theme::{self, icon_font, icons, row_cross, ICON_BUTTON};
use super::ui::{link_text, Action};
use super::Browser;
use crate::address::{self, HOME};
use crate::text;
use eframe::egui::{
    self, pos2, vec2, Align, Align2, FontId, Id, Key, Layout, Modifiers, Rect, RichText, Sense, Stroke, Vec2,
};
use egui::text::CCursorRange;
use gosub_engine::places::Places as _;

const MAX_SUGGESTIONS: usize = 8;
const MAX_WIDTH: f32 = 640.0;
const ROW: f32 = 38.0;

/// Where to open what is typed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Current,
    NewTab,
}

pub struct Omnibox {
    text: String,
    target: Target,
    items: Vec<Suggestion>,
    /// `None` is the text itself.
    selected: Option<usize>,
    /// All the text is still to be selected, right after opening.
    select_all: bool,
    /// Where it was drawn on the previous frame.
    rect: Option<Rect>,
}

struct Suggestion {
    url: String,
    title: String,
    bookmark: bool,
}

impl Omnibox {
    fn select_next(&mut self, down: bool) {
        let Some(last) = self.items.len().checked_sub(1) else {
            return;
        };
        self.selected = match (self.selected, down) {
            (None, true) => Some(0),
            (None, false) => Some(last),
            // Past the first or the last one comes what was typed.
            (Some(i), true) if i < last => Some(i + 1),
            (Some(i), false) if i > 0 => Some(i - 1),
            _ => None,
        };
    }

    /// What Enter opens.
    fn chosen(&self) -> String {
        match self.selected.and_then(|i| self.items.get(i)) {
            Some(item) => item.url.clone(),
            None if self.text.trim().is_empty() && self.target == Target::NewTab => HOME.to_string(),
            None => self.text.clone(),
        }
    }
}

impl Browser {
    pub(super) fn open_omnibox(&mut self, target: Target) {
        let text = match target {
            Target::Current => address::display(&self.tab().url).to_string(),
            Target::NewTab => String::new(),
        };
        let items = if text.is_empty() { self.suggest("") } else { Vec::new() };
        self.panel = None;
        self.omnibox = Some(Omnibox {
            text,
            target,
            items,
            selected: None,
            select_all: true,
            rect: None,
        });
    }

    fn close_omnibox(&mut self) {
        self.omnibox = None;
        self.focus_page = true;
    }

    /// Bookmarks and visited pages that contain `query`; the most visited ones if it is empty.
    fn suggest(&self, query: &str) -> Vec<Suggestion> {
        let lower = query.to_lowercase();
        let bookmarks = self
            .bookmarks
            .iter()
            .filter(|b| {
                !query.is_empty() && (b.url.to_lowercase().contains(&lower) || b.title.to_lowercase().contains(&lower))
            })
            .map(|b| (b.url.clone(), b.title.clone()));
        let visited = self
            .engine
            .history()
            .query_visited(query, MAX_SUGGESTIONS)
            .into_iter()
            .map(|v| (v.url, v.title));
        let mut items: Vec<Suggestion> = Vec::new();
        for (url, title) in bookmarks.chain(visited) {
            if items.len() == MAX_SUGGESTIONS {
                break;
            }
            if !items.iter().any(|s| s.url == url) {
                let bookmark = self.is_bookmarked(&url);
                items.push(Suggestion { url, title, bookmark });
            }
        }
        items
    }

    pub(super) fn draw_omnibox(&mut self, ctx: &egui::Context, page: Rect, actions: &mut Vec<Action>) {
        let Some(mut omnibox) = self.omnibox.take() else {
            return;
        };
        // Before the text field, which uses the same keys.
        let press = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        if press(Key::ArrowDown) {
            omnibox.select_next(true);
        }
        if press(Key::ArrowUp) {
            omnibox.select_next(false);
        }
        let clicked_out = ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| omnibox.rect.is_some_and(|rect| !rect.contains(p)))
        });
        if press(Key::Escape) || clicked_out {
            return self.close_omnibox();
        }
        if press(Key::Enter) {
            let input = omnibox.chosen();
            if input.trim().is_empty() {
                return self.close_omnibox();
            }
            actions.push(Action::Go(input, omnibox.target));
            return;
        }

        let palette = theme::palette(ctx.global_style().visuals.dark_mode);
        let width = MAX_WIDTH.min(page.width() - 32.0);
        let top = page.top() + (page.height() * 0.16).min(140.0);
        let mut forgotten = None;
        let area = egui::Area::new(Id::new("omnibox"))
            .order(egui::Order::Foreground)
            .movable(false)
            .fixed_pos(pos2(page.center().x - width / 2.0, top))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette.popup)
                    .corner_radius(16)
                    .stroke(Stroke::new(1.0, palette.outline))
                    .shadow(theme::shadow(palette, 48))
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.set_width(width - 18.0);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        if self.omnibox_input(ui, &mut omnibox) {
                            omnibox.selected = None;
                            let query = omnibox.text.trim();
                            omnibox.items = if query.is_empty() && omnibox.target == Target::Current {
                                Vec::new()
                            } else {
                                self.suggest(query)
                            };
                        }
                        if omnibox.items.is_empty() {
                            return;
                        }
                        ui.add_space(4.0);
                        for (index, item) in omnibox.items.iter().enumerate() {
                            let selected = omnibox.selected == Some(index);
                            if suggestion_row(ui, item, selected, omnibox.target, actions) {
                                forgotten = Some(item.url.clone());
                            }
                        }
                    });
            });
        omnibox.rect = Some(area.response.rect);
        if let Some(url) = forgotten {
            self.engine.history().forget(&url);
            self.refresh_home();
            // Asked for again, so that another one takes its place.
            omnibox.items = self.suggest(omnibox.text.trim());
            omnibox.selected = None;
        }
        self.omnibox = Some(omnibox);
    }

    /// The text field. `true` if it has changed.
    fn omnibox_input(&self, ui: &mut egui::Ui, omnibox: &mut Omnibox) -> bool {
        let palette = theme::of(ui);
        let id = Id::new("omnibox-text");
        // On every frame: while it is open, everything typed is meant for it.
        ui.memory_mut(|m| m.request_focus(id));
        ui.horizontal(|ui| {
            ui.set_height(40.0);
            ui.add_space(8.0);
            let icon = match omnibox.target {
                Target::Current => icons::MAGNIFYING_GLASS,
                Target::NewTab => icons::PLUS,
            };
            let icon = RichText::new(icon).font(icon_font(18.0)).color(palette.weak);
            ui.add(egui::Label::new(icon).selectable(false));
            let url = &self.tabs[self.active].url;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(4.0);
                if omnibox.target == Target::Current && omnibox.text == *url && address::is_insecure(url) {
                    ui.label(RichText::new(text::not_secure()).small().color(palette.warning))
                        .on_hover_text(text::not_encrypted());
                }
                let output = egui::TextEdit::singleline(&mut omnibox.text)
                    .id(id)
                    .frame(egui::Frame::NONE)
                    .font(FontId::proportional(16.0))
                    .vertical_align(Align::Center)
                    .hint_text(text::search_or_address())
                    .desired_width(ui.available_width())
                    .show(ui);
                if std::mem::take(&mut omnibox.select_all) {
                    let mut state = output.state;
                    let all = CCursorRange::select_all(&output.galley);
                    state.cursor.set_char_range(Some(all));
                    state.store(ui.ctx(), id);
                }
                output.response.response.changed()
            })
            .inner
        })
        .inner
    }
}

/// `true` if it is to be forgotten.
fn suggestion_row(
    ui: &mut egui::Ui,
    item: &Suggestion,
    selected: bool,
    target: Target,
    actions: &mut Vec<Action>,
) -> bool {
    let palette = theme::of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, &item.title));
    // Not `response.hovered()`, which is false over the button.
    let hovered = ui.rect_contains_pointer(rect);
    if selected || hovered {
        let fill = if selected { palette.selected } else { palette.hover };
        ui.painter().rect_filled(rect, 10.0, fill);
    }
    let icon = if item.bookmark {
        icons::BOOKMARK_SIMPLE
    } else {
        icons::CLOCK_COUNTER_CLOCKWISE
    };
    let center = rect.left_center() + vec2(17.0, 0.0);
    ui.painter()
        .text(center, Align2::CENTER_CENTER, icon, icon_font(16.0), palette.weak);

    // A bookmark would still be suggested without its visits.
    let cross = !item.bookmark && (selected || hovered);
    let button = Rect::from_center_size(rect.right_center() - vec2(20.0, 0.0), Vec2::splat(ICON_BUTTON));
    let forget = row_cross(ui, cross, button, text::forget_visit());
    let right = if cross { button.left() } else { rect.right() - 10.0 };
    let text = rect.with_min_x(center.x + 17.0).with_max_x(right);
    link_text(ui, text, &item.title, &item.url);

    if response.clicked() {
        actions.push(Action::Go(item.url.clone(), target));
    }
    forget
}

#[cfg(test)]
mod tests {
    use super::*;

    fn omnibox(target: Target, text: &str) -> Omnibox {
        let item = |n: u8| Suggestion {
            url: n.to_string(),
            title: String::new(),
            bookmark: false,
        };
        Omnibox {
            text: text.into(),
            target,
            items: vec![item(0), item(1)],
            selected: None,
            select_all: false,
            rect: None,
        }
    }

    #[test]
    fn suggestions_wrap_through_the_typed_text() {
        let mut o = omnibox(Target::Current, "");
        let down: Vec<_> = (0..4)
            .map(|_| {
                o.select_next(true);
                o.selected
            })
            .collect();
        assert_eq!(down, [Some(0), Some(1), None, Some(0)]);
        o.select_next(false);
        assert_eq!(o.selected, None);
        o.select_next(false);
        assert_eq!(o.selected, Some(1));

        o.items.clear();
        o.selected = None;
        o.select_next(true);
        assert_eq!(o.selected, None);
    }

    #[test]
    fn enter_opens_the_selection_or_the_text() {
        let mut o = omnibox(Target::Current, "hola");
        assert_eq!(o.chosen(), "hola");
        o.selected = Some(1);
        assert_eq!(o.chosen(), "1");
        // With nothing typed, a new tab opens on the home page.
        assert_eq!(omnibox(Target::NewTab, " ").chosen(), HOME);
        assert_eq!(omnibox(Target::Current, "").chosen(), "");
    }
}
