//! What the interface knows about each tab.

use crate::address;
use crate::engine::{Engine, EngineTab};
use crate::text;
use eframe::egui;
use gosub_engine::events::{CursorShape, HitTestResponse, HitTestToken, TabCommand};
use gosub_engine::tab::TabId;
use gosub_engine::NavigationId;

const DRAW_FPS: u16 = 60;

pub const ZOOM_STEPS: [f32; 13] = [0.3, 0.5, 0.67, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];

/// The size the engine has been told to paint at.
#[derive(Clone, Copy, PartialEq)]
struct Geometry {
    width: u32,
    height: u32,
    /// Device pixels per CSS pixel: the scale of the screen times the zoom.
    scale: f32,
}

/// The engine's texture, registered in egui.
struct PageTexture {
    engine_id: u64,
    egui_id: egui::TextureId,
    size: [u32; 2],
}

/// The error page takes the same path as any other and has the address of the one that failed, so
/// somebody has to keep track of which of the two is loading.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ErrorPage {
    None,
    /// The engine has been asked for it, but has not started yet.
    Requested,
    Loading(NavigationId),
    Shown,
}

pub struct Tab {
    pub engine: EngineTab,
    pub title: String,
    /// The address of the page, or that of the navigation under way.
    pub url: String,
    pub loading: bool,
    pub error_page: ErrorPage,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub zoom: f32,
    pub favicon: Option<egui::TextureHandle>,
    /// The icon just as the site sends it, to save it with the bookmark.
    pub favicon_bytes: Option<Vec<u8>>,
    pub hover_url: Option<String>,
    pub cursor: CursorShape,
    /// The focus of the page is in a text field.
    pub editable: bool,
    /// The last mouse position sent to the page, in CSS pixels.
    pub pointer: Option<egui::Pos2>,
    /// The main button was pressed over the page and is still down.
    pub pressed: bool,
    /// What is under the last right click.
    pub hit: Option<HitTestResponse>,
    hit_token: u64,
    /// The reason, if the tab has crashed.
    pub crashed: Option<String>,
    geometry: Option<Geometry>,
    texture: Option<PageTexture>,
}

impl Tab {
    pub fn new(engine: EngineTab, zoom: f32) -> Self {
        Self {
            engine,
            title: String::new(),
            url: String::new(),
            loading: false,
            error_page: ErrorPage::None,
            can_go_back: false,
            can_go_forward: false,
            zoom,
            favicon: None,
            favicon_bytes: None,
            hover_url: None,
            cursor: CursorShape::default(),
            editable: false,
            pointer: None,
            pressed: false,
            hit: None,
            hit_token: 0,
            crashed: None,
            geometry: None,
            texture: None,
        }
    }

    pub fn id(&self) -> TabId {
        self.engine.handle.tab_id
    }

    pub fn send(&self, command: TabCommand) {
        self.engine.send(command);
    }

    pub fn navigate(&mut self, url: String) {
        self.url.clone_from(&url);
        self.loading = true;
        self.send(TabCommand::Navigate { url });
    }

    pub fn reload(&mut self, ignore_cache: bool) {
        self.loading = true;
        self.send(TabCommand::Reload { ignore_cache });
    }

    pub fn label(&self) -> &str {
        if !self.title.trim().is_empty() {
            &self.title
        } else if address::display(&self.url).is_empty() {
            text::new_tab()
        } else {
            &self.url
        }
    }

    /// A tab that is not visible uses no GPU.
    pub fn set_visible(&self, visible: bool) {
        self.send(if visible {
            TabCommand::ResumeDrawing { fps: DRAW_FPS }
        } else {
            TabCommand::SuspendDrawing
        });
    }

    pub fn zoom_step(&mut self, up: bool) {
        let current = self.zoom;
        let next = if up {
            ZOOM_STEPS.iter().find(|z| **z > current + 0.001)
        } else {
            ZOOM_STEPS.iter().rev().find(|z| **z < current - 0.001)
        };
        self.zoom = next.copied().unwrap_or(current);
    }

    /// Fits the engine to the room for the page, in egui points. Zoom reduces the size in CSS
    /// pixels and increases the scale, so text is laid out again and stays sharp.
    pub fn set_geometry(&mut self, area: egui::Vec2, pixels_per_point: f32) {
        let geometry = Geometry {
            width: (area.x / self.zoom).round().max(1.0) as u32,
            height: (area.y / self.zoom).round().max(1.0) as u32,
            scale: pixels_per_point * self.zoom,
        };
        if self.geometry == Some(geometry) {
            return;
        }
        self.geometry = Some(geometry);
        self.send(TabCommand::SetDisplayScale { scale: geometry.scale });
        self.send(TabCommand::SetViewport {
            x: 0,
            y: 0,
            width: geometry.width,
            height: geometry.height,
        });
        self.set_visible(true);
    }

    pub fn query_hit(&mut self, x: f32, y: f32) {
        self.hit = None;
        self.hit_token += 1;
        self.send(TabCommand::QueryHitTest {
            x,
            y,
            token: HitTestToken(self.hit_token),
        });
    }

    pub fn set_hit(&mut self, token: HitTestToken, hit: HitTestResponse) {
        // The answer to an earlier click does not matter any more.
        if token.0 == self.hit_token {
            self.hit = Some(hit);
        }
    }

    /// The texture with the latest frame and its size in pixels.
    pub fn texture(&mut self, engine: &Engine, frame: &eframe::Frame) -> Option<(egui::TextureId, [u32; 2])> {
        if let Some((engine_id, size)) = engine.frame(self.id()) {
            // The engine reuses the texture while the size stays the same, and registering it on
            // every frame would be expensive.
            if self.texture.as_ref().is_none_or(|t| t.engine_id != engine_id) {
                if let (Some(view), Some(state)) = (engine.texture_view(engine_id), frame.wgpu_render_state()) {
                    self.free_texture(frame);
                    let egui_id = state.renderer.write().register_native_texture(
                        &state.device,
                        &view,
                        eframe::wgpu::FilterMode::Linear,
                    );
                    self.texture = Some(PageTexture {
                        engine_id,
                        egui_id,
                        size,
                    });
                }
            }
        }
        self.texture.as_ref().map(|t| (t.egui_id, t.size))
    }

    pub fn free_texture(&mut self, frame: &eframe::Frame) {
        if let (Some(texture), Some(state)) = (self.texture.take(), frame.wgpu_render_state()) {
            state.renderer.write().free_texture(&texture.egui_id);
        }
    }
}

/// Decodes the icon of a site. These are bytes from the web, so what they may take up is limited.
pub fn decode_favicon(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(1024);
    limits.max_image_height = Some(1024);
    limits.max_alloc = Some(16 * 1024 * 1024);
    reader.limits(limits);
    let icon = reader.decode().ok()?.thumbnail(32, 32).to_rgba8();
    let size = [icon.width() as usize, icon.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, icon.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_favicons_are_ignored() {
        assert!(decode_favicon(b"").is_none());
        assert!(decode_favicon(b"<svg xmlns='http://www.w3.org/2000/svg'/>").is_none());
    }

    #[test]
    fn favicons_are_scaled_down() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(128, 64)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        assert_eq!(decode_favicon(png.get_ref()).unwrap().size, [32, 16]);
    }

    #[test]
    fn zoom_steps_include_the_default() {
        assert!(ZOOM_STEPS.contains(&1.0));
        assert!(ZOOM_STEPS.is_sorted());
    }
}
