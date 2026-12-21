//! El dispositivo wgpu de eframe, prestado a Vello.
//!
//! La página y la interfaz comparten dispositivo y cola, así que la textura que pinta el motor
//! se le pasa a egui directamente, sin copiarla a la CPU.

use eframe::egui_wgpu::RenderState;
use gosub_renderer_vello::WgpuContextProvider;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use vello::wgpu;

pub struct Gpu {
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    textures: RwLock<HashMap<u64, (wgpu::Texture, wgpu::TextureView)>>,
    next_id: AtomicU64,
}

impl Gpu {
    pub fn new(state: &RenderState) -> Self {
        Self {
            device: Arc::new(state.device.clone()),
            queue: Arc::new(state.queue.clone()),
            textures: RwLock::default(),
            next_id: AtomicU64::new(1),
        }
    }
}

impl WgpuContextProvider for Gpu {
    fn device(&self) -> &wgpu::Device {
        &self.device
    }

    fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    fn device_arc(&self) -> Arc<wgpu::Device> {
        self.device.clone()
    }

    fn queue_arc(&self) -> Arc<wgpu::Queue> {
        self.queue.clone()
    }

    fn create_texture(&self, width: u32, height: u32, format: wgpu::TextureFormat) -> u64 {
        // wgpu trata como error fatal una textura de lado cero o mayor que el límite.
        let max = self.device.limits().max_texture_dimension_2d;
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("oxido-page"),
            size: wgpu::Extent3d {
                width: width.clamp(1, max),
                height: height.clamp(1, max),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.textures.write().insert(id, (texture, view));
        id
    }

    fn get_texture(&self, id: u64) -> Option<(wgpu::Texture, wgpu::TextureView)> {
        self.textures.read().get(&id).cloned()
    }

    fn remove_texture(&self, id: u64) {
        self.textures.write().remove(&id);
    }
}
