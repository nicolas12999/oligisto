//! The panels that open over the page: settings and history.

use super::omnibox::Target;
use super::theme::{self, icon_button, icons};
use super::ui::{link_text, Action};
use super::Browser;
use crate::history::Visit;
use crate::settings::{valid_template, SearchEngine, Settings, ThemeChoice};
use crate::tab::ZOOM_STEPS;
use crate::text::{self, Language};
use eframe::egui::{self, pos2, vec2, Align, Color32, Id, Layout, Rect, RichText, Sense, Stroke, TextStyle, Vec2};

const WIDTH: f32 = 640.0;
const HEIGHT: f32 = 600.0;
const MARGIN: f32 = 20.0;
const ROW: f32 = 38.0;
/// The history keeps every page, but nobody scrolls further than this: that is what searching is for.
const MAX_VISITS: usize = 5000;

pub enum Panel {
    Settings { confirm: Option<Clear> },
    History(HistoryPanel),
}

/// What can be deleted. Both ask for confirmation, since there is no way back.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Clear {
    History,
    SiteData,
}

pub struct HistoryPanel {
    visits: Vec<Visit>,
    query: String,
    /// What is listed: the visits that match `query`, under the day they belong to.
    rows: Vec<Row>,
    confirm: Option<Clear>,
    focus: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Row {
    Day(String),
    /// Its position in `visits`.
    Visit(usize),
}

impl HistoryPanel {
    fn new(visits: Vec<Visit>) -> Self {
        let mut panel = Self {
            visits,
            query: String::new(),
            rows: Vec::new(),
            confirm: None,
            focus: true,
        };
        panel.filter();
        panel
    }

    fn filter(&mut self) {
        let query = self.query.trim().to_lowercase();
        self.rows.clear();
        let mut day = "";
        for (index, visit) in self.visits.iter().enumerate() {
            let matches = |text: &str| text.to_lowercase().contains(&query);
            if !matches(&visit.title) && !matches(&visit.url) {
                continue;
            }
            if visit.day != day {
                day = &visit.day;
                self.rows.push(Row::Day(day.to_string()));
            }
            self.rows.push(Row::Visit(index));
        }
    }
}

impl Browser {
    pub(super) fn toggle_settings(&mut self, ctx: &egui::Context) {
        if matches!(self.panel, Some(Panel::Settings { .. })) {
            return self.close_panel();
        }
        // Another window may have changed them.
        self.settings = Settings::load(&self.profile_dir);
        self.apply_settings(ctx);
        self.omnibox = None;
        self.panel = Some(Panel::Settings { confirm: None });
    }

    pub(super) fn toggle_history(&mut self) {
        if matches!(self.panel, Some(Panel::History(_))) {
            return self.close_panel();
        }
        let visits = self.engine.history().recent(MAX_VISITS);
        self.omnibox = None;
        self.panel = Some(Panel::History(HistoryPanel::new(visits)));
    }

    fn close_panel(&mut self) {
        self.panel = None;
        self.focus_page = true;
    }

    pub(super) fn draw_panel(&mut self, ctx: &egui::Context, page: Rect, actions: &mut Vec<Action>) {
        let Some(mut panel) = self.panel.take() else {
            return;
        };
        let palette = theme::palette(ctx.global_style().visuals.dark_mode);
        let size = vec2(WIDTH, HEIGHT).min(page.size() - Vec2::splat(24.0)) - Vec2::splat(2.0 * MARGIN);
        let frame = egui::Frame::new()
            .fill(palette.popup)
            .corner_radius(16)
            .stroke(Stroke::new(1.0, palette.outline))
            .shadow(theme::shadow(palette, 48))
            .inner_margin(MARGIN);
        // The page is dimmed when it is drawn: this backdrop would cover the round corners of the
        // window too.
        let modal = egui::Modal::new(Id::new("panel"))
            .backdrop_color(Color32::TRANSPARENT)
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(size.x);
                ui.set_height(size.y);
                let title = match panel {
                    Panel::Settings { .. } => text::settings(),
                    Panel::History(_) => text::history(),
                };
                let close = ui.horizontal(|ui| {
                    ui.heading(title);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        icon_button(ui, icons::X, &text::with_keys(text::close(), "Esc"), true).clicked()
                    })
                    .inner
                });
                ui.add_space(10.0);
                match &mut panel {
                    Panel::Settings { confirm } => self.settings_panel(ui, confirm),
                    Panel::History(history) => self.history_panel(ui, history, actions),
                }
                close.inner
            });
        if modal.inner || modal.should_close() {
            self.close_panel();
        } else {
            self.panel = Some(panel);
        }
    }

    // ── History ─────────────────────────────────────────────────────────────

    fn history_panel(&mut self, ui: &mut egui::Ui, panel: &mut HistoryPanel, actions: &mut Vec<Action>) {
        let palette = theme::of(ui);
        if self.private {
            empty(ui, icons::DETECTIVE, text::no_private_history());
            return;
        }
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !panel.visits.is_empty()
                    && confirm_button(ui, &mut panel.confirm, Clear::History, text::delete_all())
                {
                    self.clear_history();
                    panel.visits.clear();
                    panel.filter();
                }
                let search = egui::TextEdit::singleline(&mut panel.query)
                    .id(Id::new("history search"))
                    .hint_text(text::search_history())
                    .margin(egui::Margin::symmetric(12, 8))
                    .background_color(palette.hover)
                    .desired_width(ui.available_width());
                let response = ui.add(search);
                if std::mem::take(&mut panel.focus) {
                    response.request_focus();
                }
                if response.changed() {
                    panel.filter();
                }
            });
        });
        ui.add_space(8.0);
        if panel.rows.is_empty() {
            let text = if panel.visits.is_empty() {
                text::history_empty()
            } else {
                text::no_matches()
            };
            empty(ui, icons::CLOCK_COUNTER_CLOCKWISE, text);
            return;
        }

        let mut forgotten = None;
        ui.spacing_mut().item_spacing.y = 2.0;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show_rows(ui, ROW, panel.rows.len(), |ui, range| {
                for row in &panel.rows[range] {
                    match row {
                        Row::Day(day) => {
                            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
                            let at = rect.left_bottom() + vec2(10.0, -8.0);
                            let font = TextStyle::Small.resolve(ui.style());
                            ui.painter()
                                .text(at, egui::Align2::LEFT_BOTTOM, day, font, palette.weak);
                        }
                        Row::Visit(index) => {
                            if visit_row(ui, &panel.visits[*index], actions) {
                                forgotten = Some(*index);
                            }
                        }
                    }
                }
            });
        if let Some(index) = forgotten {
            let visit = panel.visits.remove(index);
            self.engine.history().forget(&visit.url);
            self.refresh_home();
            panel.filter();
        }
    }

    // ── Settings ────────────────────────────────────────────────────────────

    fn settings_panel(&mut self, ui: &mut egui::Ui, confirm: &mut Option<Clear>) {
        let before = self.settings.clone();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // Room for the scroll bar, which floats over the content.
            ui.set_width(ui.available_width() - 10.0);
            let settings = &mut self.settings;

            section(ui, text::appearance());
            setting(ui, text::language_title(), text::language_hint(), |ui| {
                segmented(ui, &mut settings.language, &Language::NAMES);
            });
            let hint = if self.private {
                text::theme_private_hint()
            } else {
                text::theme_hint()
            };
            setting(ui, text::theme(), hint, |ui| {
                let themes = [
                    (ThemeChoice::System, text::theme_system()),
                    (ThemeChoice::Light, text::theme_light()),
                    (ThemeChoice::Dark, text::theme_dark()),
                ];
                segmented(ui, &mut settings.theme, &themes);
            });
            setting(ui, text::sidebar_pinned(), text::sidebar_pinned_hint(), |ui| {
                switch(ui, &mut settings.sidebar_pinned, text::sidebar_pinned());
            });
            setting(
                ui,
                text::bookmark_bar_pinned(),
                text::bookmark_bar_pinned_hint(),
                |ui| {
                    switch(ui, &mut settings.bookmark_bar_pinned, text::bookmark_bar_pinned());
                },
            );
            setting(ui, text::default_zoom(), text::default_zoom_hint(), |ui| {
                egui::ComboBox::from_id_salt("zoom")
                    .width(90.0)
                    .selected_text(text::percent(settings.default_zoom))
                    .show_ui(ui, |ui| {
                        for step in ZOOM_STEPS {
                            ui.selectable_value(&mut settings.default_zoom, step, text::percent(step));
                        }
                    });
            });

            section(ui, text::search());
            setting(ui, text::search_engine(), text::search_engine_hint(), |ui| {
                let engines = [
                    (SearchEngine::DuckDuckGo, "DuckDuckGo"),
                    (SearchEngine::Brave, "Brave"),
                    (SearchEngine::Custom, text::other()),
                ];
                segmented(ui, &mut settings.search, &engines);
            });
            if settings.search == SearchEngine::Custom {
                let valid = valid_template(&settings.custom_search);
                let hint = if valid {
                    text::custom_search_hint()
                } else {
                    text::custom_search_wrong()
                };
                let example = text::custom_search_example();
                text_setting(ui, &mut settings.custom_search, example, hint, !valid);
            }

            section(ui, text::downloads());
            let default = Settings::default().downloads();
            let default = default.map(|d| d.display().to_string()).unwrap_or_default();
            let missing = !settings.download_dir.trim().is_empty() && settings.custom_download_dir().is_none();
            let hint = if missing {
                text::download_dir_missing(&default)
            } else {
                text::download_dir_hint().to_string()
            };
            text_setting(ui, &mut settings.download_dir, &default, &hint, missing);

            section(ui, text::privacy());
            if !self.private {
                let hint = text::clear_history_hint();
                setting(ui, text::history(), hint, |ui| {
                    if confirm_button(ui, confirm, Clear::History, text::clear()) {
                        self.clear_history();
                    }
                });
            }
            let hint = text::site_data_hint();
            setting(ui, text::site_data(), hint, |ui| {
                if confirm_button(ui, confirm, Clear::SiteData, text::clear()) {
                    let result = match self.engine.clear_site_data() {
                        Ok(()) => text::site_data_cleared().to_string(),
                        Err(e) => text::site_data_not_cleared(e),
                    };
                    self.notify(result);
                }
            });

            ui.add_space(18.0);
            let about = format!("{} {} · {}", crate::NAME, env!("CARGO_PKG_VERSION"), text::engine());
            ui.label(RichText::new(about).small().color(theme::of(ui).weak));
        });
        if self.settings != before {
            if self.settings.sidebar_pinned != before.sidebar_pinned {
                self.sidebar.pinned = self.settings.sidebar_pinned;
            }
            if self.settings.bookmark_bar_pinned != before.bookmark_bar_pinned {
                self.bookmark_bar.pinned = self.settings.bookmark_bar_pinned;
            }
            self.apply_settings(ui.ctx());
            if let Err(e) = self.settings.save(&self.profile_dir) {
                self.notify(format!("{e:#}"));
            }
        }
    }
}

/// What is shown when there is nothing to list.
fn empty(ui: &mut egui::Ui, icon: &str, text: &str) {
    let palette = theme::of(ui);
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.32);
        ui.label(RichText::new(icon).font(theme::icon_font(34.0)).color(palette.weak));
        ui.add_space(6.0);
        ui.label(RichText::new(text).color(palette.weak));
    });
}

/// `true` if it is to be forgotten.
fn visit_row(ui: &mut egui::Ui, visit: &Visit, actions: &mut Vec<Action>) -> bool {
    let palette = theme::of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &visit.title));
    let hovered = ui.rect_contains_pointer(rect);
    if hovered {
        ui.painter().rect_filled(rect, 9.0, palette.hover);
    }
    let font = TextStyle::Small.resolve(ui.style());
    let left = rect.left_center() + vec2(10.0, 0.0);
    ui.painter()
        .text(left, egui::Align2::LEFT_CENTER, &visit.time, font, palette.weak);

    let mut forget = false;
    let mut right = rect.right() - 10.0;
    if hovered {
        let button = Rect::from_center_size(rect.right_center() - vec2(20.0, 0.0), Vec2::splat(28.0));
        right = button.left();
        let mut ui = ui.new_child(egui::UiBuilder::new().id_salt(("forget", &visit.url)).max_rect(button));
        forget = icon_button(&mut ui, icons::X, text::forget_visit(), true).clicked();
    }
    let text = Rect::from_min_max(pos2(rect.left() + 54.0, rect.top()), pos2(right, rect.bottom()));
    link_text(ui, text, &visit.title, &visit.url);

    let in_background = response.middle_clicked() || (response.clicked() && ui.input(|i| i.modifiers.command));
    if in_background {
        actions.push(Action::OpenInBackground(visit.url.clone()));
    } else if response.clicked() {
        actions.push(Action::Go(visit.url.clone(), Target::Current));
    }
    forget
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(12.0);
    ui.label(RichText::new(title).small().color(theme::of(ui).accent));
    ui.add_space(2.0);
}

fn setting(ui: &mut egui::Ui, title: &str, hint: &str, control: impl FnOnce(&mut egui::Ui)) {
    let weak = theme::of(ui).weak;
    let row = |ui: &mut egui::Ui| {
        ui.set_min_height(46.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // Named, so that a control with more or fewer buttons does not change what follows.
            ui.push_id(title, control);
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.add_space(5.0);
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(title);
                ui.label(RichText::new(hint).small().color(weak));
            });
        });
    };
    ui.horizontal(row);
}

/// A setting that is written, on a line of its own. `wrong` marks what it says as a problem.
fn text_setting(ui: &mut egui::Ui, value: &mut String, example: &str, hint: &str, wrong: bool) {
    let palette = theme::of(ui);
    ui.add(
        egui::TextEdit::singleline(value)
            .hint_text(example)
            .margin(egui::Margin::symmetric(12, 8))
            .background_color(palette.hover)
            .desired_width(f32::INFINITY),
    );
    let color = if wrong { palette.warning } else { palette.weak };
    ui.label(RichText::new(hint).small().color(color));
}

/// A few options side by side, of which one is chosen.
fn segmented<T: Copy + PartialEq>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) {
    let palette = theme::of(ui);
    egui::Frame::new()
        .fill(palette.hover)
        .corner_radius(10)
        .inner_margin(3)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            // The layout around it goes from right to left.
            for (option, name) in options.iter().rev() {
                let chosen = *value == *option;
                let color = if chosen { palette.text } else { palette.weak };
                let fill = if chosen { palette.selected } else { Color32::TRANSPARENT };
                let button = egui::Button::new(RichText::new(*name).color(color))
                    .fill(fill)
                    .corner_radius(8);
                if ui.add(button).clicked() {
                    *value = *option;
                }
            }
        });
}

fn switch(ui: &mut egui::Ui, on: &mut bool, name: &str) {
    let palette = theme::of(ui);
    let (rect, mut response) = ui.allocate_exact_size(vec2(38.0, 22.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *on, name));
    let slide = ui.ctx().animate_bool_responsive(response.id, *on);
    let track = palette.selected.lerp_to_gamma(palette.accent, slide);
    ui.painter().rect_filled(rect, rect.height() / 2.0, track);
    let radius = rect.height() / 2.0;
    let x = egui::lerp(rect.left() + radius..=rect.right() - radius, slide);
    let knob = if slide > 0.5 { palette.popup } else { palette.weak };
    ui.painter().circle_filled(pos2(x, rect.center().y), radius - 4.0, knob);
}

/// A button that has to be pressed twice. `true` the second time.
fn confirm_button(ui: &mut egui::Ui, pending: &mut Option<Clear>, what: Clear, text: &str) -> bool {
    let palette = theme::of(ui);
    if *pending != Some(what) {
        if ui.button(text).clicked() {
            *pending = Some(what);
        }
        return false;
    }
    // The layout goes from right to left, so this takes the place of the button that was pressed: a
    // double click by mistake deletes nothing.
    let cancelled = ui.button(text::cancel()).clicked();
    let sure = RichText::new(text::confirm_clear()).color(palette.popup);
    let confirmed = ui.add(egui::Button::new(sure).fill(palette.accent)).clicked();
    if cancelled || confirmed {
        *pending = None;
    }
    confirmed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visit(title: &str, day: &str) -> Visit {
        Visit {
            url: format!("https://{}.test/", title.to_lowercase()),
            title: title.into(),
            day: day.into(),
            time: "10:00".into(),
        }
    }

    #[test]
    fn visits_are_grouped_by_day_and_filtered() {
        let visits = vec![visit("Uno", "Hoy"), visit("Óxido", "Hoy"), visit("Tres", "Ayer")];
        let mut panel = HistoryPanel::new(visits);
        let day = |name: &str| Row::Day(name.into());
        assert_eq!(
            panel.rows,
            [day("Hoy"), Row::Visit(0), Row::Visit(1), day("Ayer"), Row::Visit(2)]
        );

        // By title or by URL, and accents have capitals too.
        panel.query = " óxi".into();
        panel.filter();
        assert_eq!(panel.rows, [day("Hoy"), Row::Visit(1)]);
        panel.query = "tres.test".into();
        panel.filter();
        assert_eq!(panel.rows, [day("Ayer"), Row::Visit(2)]);
        panel.query = "nada".into();
        panel.filter();
        assert!(panel.rows.is_empty());
    }
}
