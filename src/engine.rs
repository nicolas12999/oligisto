//! La capa sobre `GosubEngine`: lo arranca, crea pestañas y trae sus eventos al hilo de la
//! interfaz.

use crate::gpu::Gpu;
use crate::profile::{History, Profile};
use anyhow::{anyhow, Context as _, Result};
use eframe::egui;
use eframe::egui_wgpu::RenderState;
use gosub_engine::events::{EngineEvent, TabCommand};
use gosub_engine::tab::{TabHandle, TabId};
use gosub_engine::zone::{Zone, ZoneConfig, ZoneId};
use gosub_engine::{DefaultRenderConfig, GosubEngine, Setting};
use gosub_render_pipeline::render::backend::ExternalHandle;
use gosub_render_pipeline::render::{DefaultCompositor, Viewport};
use gosub_renderer_vello::{VelloBackend, WgpuContextProvider as _};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
use uuid::Uuid;
use vello::wgpu;

pub type AppConfig = DefaultRenderConfig<VelloBackend<Gpu>>;

/// La zona es el perfil: con otro identificador, las cookies guardadas no se encontrarían.
const ZONE: Uuid = Uuid::from_u128(0x6f78_6964_6f00_4000_8000_0000_0000_0001);

const MAX_TABS: usize = 256;

/// Una pestaña del motor y la cola de órdenes que le llegan.
pub struct EngineTab {
    pub handle: TabHandle,
    commands: UnboundedSender<TabCommand>,
}

impl EngineTab {
    /// Manda una orden sin esperar. Las órdenes llegan en el orden en que se mandan, que es lo
    /// que hace que al teclear deprisa no se cambien las letras de sitio.
    pub fn send(&self, command: TabCommand) {
        let _ = self.commands.send(command);
    }
}

pub struct Engine {
    engine: GosubEngine<AppConfig>,
    zone: Zone<AppConfig>,
    compositor: Arc<DefaultCompositor>,
    gpu: Arc<Gpu>,
    history: Arc<History>,
    events: mpsc::Receiver<EngineEvent>,
    // El último, para que se destruya después de todo lo que corre en él.
    runtime: Runtime,
}

impl Engine {
    pub fn start(ctx: &egui::Context, render_state: &RenderState, profile: Profile) -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_name("oxido-engine")
            .build()
            .context("no se puede arrancar tokio")?;
        let guard = runtime.enter();

        let gpu = Arc::new(Gpu::new(render_state));
        let backend = VelloBackend::new(gpu.clone()).map_err(|e| anyhow!("Vello: {e}"))?;
        let compositor = Arc::new(DefaultCompositor::new({
            let ctx = ctx.clone();
            move || ctx.request_repaint()
        }));

        let mut engine = GosubEngine::<AppConfig>::new(None, Arc::new(backend), compositor.clone());
        engine
            .settings()
            .set_transient("engine.zone.max_tabs", Setting::UInt(MAX_TABS))
            .map_err(|e| anyhow!("ajustes del motor: {e}"))?;
        crate::pages::register(engine.internal_pages(), profile.history.clone());

        // Antes de `start`: el canal solo entrega lo que se emite después de suscribirse.
        let events = forward_events(&runtime, &engine, ctx.clone());
        let run = engine.start().map_err(|e| anyhow!("motor: {e}"))?;
        runtime.spawn(run);

        let config = ZoneConfig::builder()
            .max_tabs(MAX_TABS)
            .build()
            .map_err(|e| anyhow!("zona: {e}"))?;
        let zone = engine
            .zone_builder()
            .config(config)
            .id(ZoneId::from(ZONE))
            .services(profile.services)
            .create()
            .map_err(|e| anyhow!("zona: {e}"))?;

        drop(guard);
        Ok(Self {
            engine,
            zone,
            compositor,
            gpu,
            history: profile.history,
            events,
            runtime,
        })
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    pub fn next_event(&self) -> Option<EngineEvent> {
        self.events.try_recv().ok()
    }

    pub fn open_tab(&mut self, width: u32, height: u32) -> Result<EngineTab> {
        let handle = self
            .runtime
            .block_on(
                self.zone
                    .tab_builder()
                    .title("")
                    // Vello necesita un tamaño distinto de cero para crear la textura.
                    .viewport(Viewport::new(0, 0, width.max(1), height.max(1)))
                    .create(),
            )
            .map_err(|e| anyhow!("no se puede abrir la pestaña: {e}"))?;

        let (commands, mut queue) = unbounded_channel();
        let target = handle.clone();
        self.runtime.spawn(async move {
            while let Some(command) = queue.recv().await {
                if target.send(command).await.is_err() {
                    break;
                }
            }
        });
        Ok(EngineTab { handle, commands })
    }

    pub fn close_tab(&mut self, id: TabId) {
        if let Some(closing) = self.zone.detach_tab(id) {
            self.runtime.spawn(closing);
        }
        self.compositor.frames_arc().write().remove(&id);
    }

    /// La textura con el último fotograma de la pestaña: su identificador y su tamaño en píxeles.
    pub fn frame(&self, id: TabId) -> Option<(u64, [u32; 2])> {
        match self.compositor.frame_for(id)? {
            ExternalHandle::WgpuTextureId { id, width, height, .. } => Some((id, [width, height])),
            // Vello solo entrega texturas; cualquier otra cosa sería un cambio del motor.
            other => {
                log::warn!("fotograma de un tipo inesperado: {other:?}");
                None
            }
        }
    }

    pub fn texture_view(&self, id: u64) -> Option<wgpu::TextureView> {
        self.gpu.get_texture(id).map(|(_, view)| view)
    }

    /// Para el motor y escribe lo que quede pendiente. Con límite: cerrar la ventana no puede
    /// quedarse esperando a un servidor que no responde.
    pub fn shutdown(&mut self) {
        let Self { runtime, engine, .. } = self;
        let result = runtime.block_on(async { tokio::time::timeout(Duration::from_secs(5), engine.shutdown()).await });
        match result {
            Ok(Ok(())) => {}
            Ok(Err(e)) => log::warn!("al cerrar el motor: {e}"),
            Err(_) => log::warn!("el motor no se ha cerrado a tiempo"),
        }
    }
}

fn forward_events(
    runtime: &Runtime,
    engine: &GosubEngine<AppConfig>,
    ctx: egui::Context,
) -> mpsc::Receiver<EngineEvent> {
    let (tx, rx) = mpsc::channel();
    let mut events = engine.subscribe_events();
    runtime.spawn(async move {
        loop {
            match events.recv().await {
                // El compositor ya pide repintar con cada fotograma.
                Ok(EngineEvent::Redraw { .. }) => {}
                Ok(event) => {
                    if tx.send(event).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
                Err(RecvError::Lagged(n)) => log::warn!("se han perdido {n} eventos del motor"),
                Err(RecvError::Closed) => break,
            }
        }
    });
    rx
}
