//! What the bars at the sides have in common. They are hidden and slide over the page when the mouse
//! reaches their edge, unless they are pinned.

use super::ui::{Action, PAGE_RADIUS};
use super::{bookmarks, sidebar, theme, Browser};
use eframe::egui::{self, pos2, vec2, Id, Popup, Pos2, Rect, Sense, Stroke, Vec2};

/// The gap between the page, the bars and the edge of the window.
pub const GAP: f32 = 8.0;

/// The page is not left with less than this to make room for the bookmarks.
const MIN_PAGE: f32 = 320.0;

const SLIDE_TIME: f32 = 0.16;
/// How long it stays once the mouse leaves, in case it comes back.
const LINGER: f64 = 0.3;
/// How long it shows when switching tabs from the keyboard.
const PEEK: f64 = 1.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The sidebar.
    Left,
    /// The bookmark bar.
    Right,
}

impl Side {
    fn width(self) -> f32 {
        match self {
            Self::Left => sidebar::WIDTH,
            Self::Right => bookmarks::WIDTH,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Left => "sidebar",
            Self::Right => "bookmark-bar",
        }
    }

    /// Where it goes when it floats.
    fn panel_rect(self, window: Rect) -> Rect {
        let inside = window.shrink(GAP);
        match self {
            Self::Left => inside.with_max_x(inside.left() + self.width()),
            Self::Right => inside.with_min_x(inside.right() - self.width()),
        }
    }

    /// Where it goes when it is next to the page.
    fn docked_rect(self, window: Rect) -> Rect {
        let strip = match self {
            Self::Left => window.with_max_x(window.left() + self.width()),
            Self::Right => window.with_min_x(window.right() - self.width()),
        };
        strip.shrink(GAP)
    }

    fn at_edge(self, window: Rect, pointer: Pos2) -> bool {
        match self {
            Self::Left => pointer.x <= window.left() + GAP,
            Self::Right => pointer.x >= window.right() - GAP,
        }
    }
}

#[derive(Default)]
pub struct Drawer {
    pub pinned: bool,
    /// Until when it shows if it is not pinned, on egui's clock.
    until: f64,
    /// Some of it is visible, even if it is still sliding in.
    shown: bool,
}

impl Drawer {
    pub fn new(pinned: bool) -> Self {
        Self {
            pinned,
            ..Default::default()
        }
    }

    /// Shows it for a moment, for what happens in it while the mouse is elsewhere.
    pub fn peek(&mut self, ctx: &egui::Context) {
        self.until = self.until.max(ctx.input(|i| i.time) + PEEK);
        ctx.request_repaint();
    }

    fn wanted(&mut self, ctx: &egui::Context, side: Side, window: Rect, page_pressed: bool) -> bool {
        let panel = side.panel_rect(window).expand(GAP);
        let (now, hovered) = ctx.input(|i| {
            // Every movement and not just the last one: with a fast mouse, the one that touches the
            // edge may be in the middle.
            let touched = i
                .events
                .iter()
                .any(|e| matches!(e, egui::Event::PointerMoved(p) if side.at_edge(window, *p)));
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

/// Whether the bookmark bar fits next to the page, with `left` taken at the other side.
fn has_room(window: Rect, left: f32) -> bool {
    window.width() - left - bookmarks::WIDTH >= MIN_PAGE
}

impl Browser {
    fn drawer_state(&mut self, side: Side) -> &mut Drawer {
        match side {
            Side::Left => &mut self.sidebar,
            Side::Right => &mut self.bookmark_bar,
        }
    }

    /// The room for the page, between the bars that are next to it.
    pub(super) fn page_rect(&self, window: Rect) -> Rect {
        let left = if self.sidebar.pinned { sidebar::WIDTH } else { GAP };
        let right = if self.bookmark_bar.pinned && has_room(window, left) {
            bookmarks::WIDTH
        } else {
            GAP
        };
        Rect::from_min_max(window.min + vec2(left, GAP), window.max - vec2(right, GAP))
    }

    pub(super) fn drawer(&mut self, ui: &mut egui::Ui, side: Side, window: Rect, actions: &mut Vec<Action>) {
        let page = self.page_rect(window);
        let docked = match side {
            Side::Left => page.left() - window.left() > GAP,
            Side::Right => window.right() - page.right() > GAP,
        };
        if docked {
            let rect = side.docked_rect(window);
            let mut ui = ui.new_child(egui::UiBuilder::new().id_salt(side.id()).max_rect(rect));
            self.drawer_contents(&mut ui, side, actions);
            return;
        }

        let ctx = ui.ctx().clone();
        let page_pressed = self.tab().pressed;
        let state = self.drawer_state(side);
        let wanted = state.wanted(&ctx, side, window, page_pressed);
        let slide = ctx.animate_bool_with_time_and_easing(
            Id::new(side.id()).with("slide"),
            wanted,
            SLIDE_TIME,
            egui::emath::easing::cubic_out,
        );
        state.shown = slide > 0.0;
        if !state.shown {
            return;
        }
        let rect = side.panel_rect(window);
        let palette = theme::of(ui);
        // Completely out, shadow included.
        let hidden = match side {
            Side::Left => window.left() - side.width() - 40.0,
            Side::Right => window.right() + 40.0,
        };
        egui::Area::new(Id::new(side.id()))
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
                        self.drawer_contents(&mut ui, side, actions);
                    });
            });
    }

    fn drawer_contents(&mut self, ui: &mut egui::Ui, side: Side, actions: &mut Vec<Action>) {
        // Below everything else: it only gets what falls in a gap.
        let id = Id::new(side.id()).with("drag");
        let background = ui.interact(ui.max_rect(), id, Sense::click_and_drag());
        self.drag_window(&background);
        match side {
            Side::Left => self.sidebar_contents(ui, actions),
            Side::Right => self.bookmark_bar_contents(ui, actions),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_bar_answers_to_its_own_edge() {
        let window = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0));
        for (side, inside, outside) in [(Side::Left, 3.0, 1197.0), (Side::Right, 1197.0, 3.0)] {
            assert!(side.at_edge(window, pos2(inside, 400.0)));
            assert!(!side.at_edge(window, pos2(outside, 400.0)));
            assert!(!side.at_edge(window, pos2(600.0, 400.0)));
            assert!(window.contains_rect(side.panel_rect(window)));
            assert_eq!(side.panel_rect(window).width(), side.width());
        }
    }

    #[test]
    fn the_page_comes_before_the_bookmarks() {
        let window = |width| Rect::from_min_size(Pos2::ZERO, vec2(width, 600.0));
        assert!(has_room(window(1200.0), sidebar::WIDTH));
        // The narrowest the window gets.
        assert!(!has_room(window(420.0), GAP));
    }
}
