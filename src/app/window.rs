//! The window, which goes without the system frame: its background, how it moves and how it is
//! resized.

use super::theme::{self, icon_button, icons};
use super::Browser;
use crate::text;
use eframe::egui::{
    self, epaint::RectShape, pos2, Color32, CursorIcon, Id, PointerButton, Rect, Response, Sense, Stroke, StrokeKind,
    ViewportCommand,
};
use egui::viewport::ResizeDirection;

/// Thickness of the edge that resizes it.
const EDGE: f32 = 5.0;
/// Corners are made easier to hit.
const CORNER: f32 = 14.0;
const RADIUS: f32 = 14.0;

fn maximized(ctx: &egui::Context) -> bool {
    ctx.input(|i| {
        let viewport = i.viewport();
        viewport.maximized == Some(true) || viewport.fullscreen == Some(true)
    })
}

impl Browser {
    pub(super) fn window_frame(&mut self, ui: &mut egui::Ui, window: Rect) {
        let filled = maximized(ui.ctx());
        let palette = theme::of(ui);
        let radius = if filled { 0.0 } else { RADIUS };
        let texture = &self.backdrops[usize::from(ui.visuals().dark_mode)];
        // From centre to centre of the four pixels, which is where the gradient is.
        let uv = Rect::from_min_max(pos2(0.25, 0.25), pos2(0.75, 0.75));
        ui.painter()
            .add(RectShape::filled(window, radius, Color32::WHITE).with_texture(texture.id(), uv));
        if !filled {
            let stroke = Stroke::new(1.0, palette.border);
            ui.painter().rect_stroke(window, radius, stroke, StrokeKind::Inside);
        }

        let background = ui.interact(window, Id::new("window-drag"), Sense::click_and_drag());
        self.drag_window(&background);
        if !filled {
            self.resize_edges(ui, window);
        }
    }

    /// Acts as a title bar: dragging it moves the window, and a double click maximizes it.
    pub(super) fn drag_window(&mut self, response: &Response) {
        let ctx = &response.ctx;
        if response.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized(ctx)));
        } else if response.drag_started_by(PointerButton::Primary) {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            self.pointer_taken = true;
        }
    }

    fn resize_edges(&mut self, ui: &mut egui::Ui, window: Rect) {
        use ResizeDirection::*;
        let (min, max) = (window.min, window.max);
        let zone = |x0, y0, x1, y1| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
        // Corners last: they win over the sides where they overlap.
        let zones = [
            (North, CursorIcon::ResizeNorth, zone(min.x, min.y, max.x, min.y + EDGE)),
            (South, CursorIcon::ResizeSouth, zone(min.x, max.y - EDGE, max.x, max.y)),
            (West, CursorIcon::ResizeWest, zone(min.x, min.y, min.x + EDGE, max.y)),
            (East, CursorIcon::ResizeEast, zone(max.x - EDGE, min.y, max.x, max.y)),
            (
                NorthWest,
                CursorIcon::ResizeNorthWest,
                zone(min.x, min.y, min.x + CORNER, min.y + EDGE),
            ),
            (
                NorthEast,
                CursorIcon::ResizeNorthEast,
                zone(max.x - CORNER, min.y, max.x, min.y + EDGE),
            ),
            (
                SouthWest,
                CursorIcon::ResizeSouthWest,
                zone(min.x, max.y - EDGE, min.x + CORNER, max.y),
            ),
            (
                SouthEast,
                CursorIcon::ResizeSouthEast,
                zone(max.x - CORNER, max.y - EDGE, max.x, max.y),
            ),
        ];
        for (index, (direction, cursor, rect)) in zones.into_iter().enumerate() {
            let response = ui
                .interact(rect, Id::new("window-edge").with(index), Sense::drag())
                .on_hover_cursor(cursor);
            let pressed = ui.input(|i| i.pointer.button_pressed(PointerButton::Primary));
            if pressed && response.is_pointer_button_down_on() {
                ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(direction));
                self.pointer_taken = true;
            }
        }
    }

    /// While the window moves the desktop is in charge, and the application is not told that the
    /// button was released. Unless we say so, egui would think the drag goes on until the next
    /// click.
    pub(super) fn release_taken_pointer(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        if std::mem::take(&mut self.pointer_taken) {
            input.events.push(egui::Event::PointerButton {
                pos: ctx.pointer_latest_pos().unwrap_or_default(),
                button: PointerButton::Primary,
                pressed: false,
                modifiers: input.modifiers,
            });
        }
    }

    /// From left to right: close, maximize and minimize.
    pub(super) fn window_buttons(&self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if icon_button(ui, icons::X, text::close_window(), true).clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        let filled = maximized(&ctx);
        let (icon, hint) = if filled {
            (icons::CORNERS_IN, text::restore())
        } else {
            (icons::CORNERS_OUT, text::maximize())
        };
        if icon_button(ui, icon, hint, true).clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!filled));
        }
        if icon_button(ui, icons::MINUS, text::minimize(), true).clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }
    }
}
