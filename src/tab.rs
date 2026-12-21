//! Lo que la interfaz sabe de cada pestaña.

use crate::address;
use crate::engine::{Engine, EngineTab};
use eframe::egui;
use gosub_engine::events::{CursorShape, HitTestResponse, HitTestToken, TabCommand};
use gosub_engine::tab::TabId;
use gosub_engine::NavigationId;

const DRAW_FPS: u16 = 60;

pub const ZOOM_STEPS: [f32; 13] = [0.3, 0.5, 0.67, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];

/// El tamaño al que se le ha dicho al motor que pinte.
#[derive(Clone, Copy, PartialEq)]
struct Geometry {
    width: u32,
    height: u32,
    /// Píxeles del dispositivo por píxel CSS: la escala de la pantalla por el zoom.
    scale: f32,
}

/// La textura del motor, registrada en egui.
struct PageTexture {
    engine_id: u64,
    egui_id: egui::TextureId,
    size: [u32; 2],
}

/// La página de error va por el mismo camino que cualquier otra y en la misma dirección que la
/// que ha fallado, así que hay que llevar la cuenta de cuál de las dos es la que se carga.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ErrorPage {
    None,
    /// Se le ha pedido al motor, que todavía no ha empezado.
    Requested,
    Loading(NavigationId),
    Shown,
}

pub struct Tab {
    pub engine: EngineTab,
    pub title: String,
    /// La dirección de la página, o la de la navegación en curso.
    pub url: String,
    /// Lo que hay escrito en la barra de direcciones.
    pub address: String,
    pub loading: bool,
    pub error_page: ErrorPage,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub zoom: f32,
    pub favicon: Option<egui::TextureHandle>,
    pub hover_url: Option<String>,
    pub cursor: CursorShape,
    /// El foco de la página está en un campo de texto.
    pub editable: bool,
    /// La última posición del ratón enviada a la página, en píxeles CSS.
    pub pointer: Option<egui::Pos2>,
    /// El botón principal se pulsó sobre la página y sigue pulsado.
    pub pressed: bool,
    /// Lo que hay bajo el último clic derecho.
    pub hit: Option<HitTestResponse>,
    hit_token: u64,
    /// El motivo, si la pestaña ha dejado de funcionar.
    pub crashed: Option<String>,
    geometry: Option<Geometry>,
    texture: Option<PageTexture>,
}

impl Tab {
    pub fn new(engine: EngineTab) -> Self {
        Self {
            engine,
            title: String::new(),
            url: String::new(),
            address: String::new(),
            loading: false,
            error_page: ErrorPage::None,
            can_go_back: false,
            can_go_forward: false,
            zoom: 1.0,
            favicon: None,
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
        self.set_url(&url);
        self.loading = true;
        self.send(TabCommand::Navigate { url });
    }

    pub fn reload(&mut self, ignore_cache: bool) {
        self.loading = true;
        self.send(TabCommand::Reload { ignore_cache });
    }

    pub fn set_url(&mut self, url: &str) {
        self.url = url.to_string();
        self.address = address::display(url).to_string();
    }

    pub fn label(&self) -> &str {
        if !self.title.trim().is_empty() {
            &self.title
        } else if address::display(&self.url).is_empty() {
            "Nueva pestaña"
        } else {
            &self.url
        }
    }

    /// Una pestaña que no se ve no gasta GPU.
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

    /// Ajusta el motor al hueco de la página, en puntos de egui. El zoom reduce el tamaño en
    /// píxeles CSS y aumenta la escala, así que el texto se vuelve a componer y sale nítido.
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
        // La respuesta a un clic anterior ya no interesa.
        if token.0 == self.hit_token {
            self.hit = Some(hit);
        }
    }

    /// La textura con el último fotograma y su tamaño en píxeles.
    pub fn texture(&mut self, engine: &Engine, frame: &eframe::Frame) -> Option<(egui::TextureId, [u32; 2])> {
        if let Some((engine_id, size)) = engine.frame(self.id()) {
            // El motor reutiliza la textura mientras no cambie el tamaño, y registrarla en cada
            // fotograma sería caro.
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

/// Decodifica el icono de un sitio. Son bytes de la web, así que se limita lo que puede ocupar.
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
