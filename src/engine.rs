//! The layer over `GosubEngine`: starts it, creates tabs and brings its events to the interface
//! thread.

use crate::gpu::Gpu;
use crate::history::History;
use crate::pages::Look;
use crate::profile::Profile;
use crate::text;
use anyhow::{anyhow, Context as _, Result};
use eframe::egui;
use eframe::egui_wgpu::RenderState;
use gosub_engine::cookies::{CookieJarHandle, CookieStoreHandle};
use gosub_engine::events::{EngineEvent, TabCommand};
use gosub_engine::storage::StorageService;
use gosub_engine::tab::{ColorScheme, MediaOverrides, TabHandle, TabId};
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

/// The zone is the profile: with another identifier, the saved cookies would not be found.
const ZONE: Uuid = Uuid::from_u128(0x6f78_6964_6f00_4000_8000_0000_0000_0001);

const MAX_TABS: usize = 256;

/// A tab of the engine and the queue of commands for it.
pub struct EngineTab {
    pub handle: TabHandle,
    commands: UnboundedSender<TabCommand>,
}

impl EngineTab {
    /// Sends a command without waiting. Commands arrive in the order they were sent, which is what
    /// keeps letters in place when typing fast.
    pub fn send(&self, command: TabCommand) {
        let _ = self.commands.send(command);
    }

    /// What `prefers-color-scheme` answers to the page, which is styled again if it is already
    /// there. It holds from one page to the next.
    pub fn set_dark(&self, dark: bool) {
        let color_scheme = Some(if dark { ColorScheme::Dark } else { ColorScheme::Light });
        self.send(TabCommand::SetMediaOverrides {
            overrides: MediaOverrides {
                color_scheme,
                ..Default::default()
            },
        });
    }
}

pub struct Engine {
    engine: GosubEngine<AppConfig>,
    zone: Zone<AppConfig>,
    compositor: Arc<DefaultCompositor>,
    gpu: Arc<Gpu>,
    history: Arc<History>,
    storage: Arc<StorageService>,
    cookies: Option<CookieStoreHandle>,
    events: mpsc::Receiver<EngineEvent>,
    // Last, so that it is dropped after everything that runs on it.
    runtime: Runtime,
}

impl Engine {
    pub fn start(ctx: &egui::Context, render_state: &RenderState, profile: Profile, look: Arc<Look>) -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_name("oligisto-engine")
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
        crate::pages::register(engine.internal_pages(), profile.history.clone(), look);

        // Before `start`: the channel only delivers what is sent after subscribing.
        let events = forward_events(&runtime, &engine, ctx.clone());
        let run = engine.start().map_err(|e| anyhow!("motor: {e}"))?;
        runtime.spawn(run);

        let config = ZoneConfig::builder()
            .max_tabs(MAX_TABS)
            // The engine is built without it: this makes pages show what they have for browsers that
            // do not run it, such as the redirect of DuckDuckGo's results.
            .javascript_enabled(false)
            .build()
            .map_err(|e| anyhow!("zona: {e}"))?;
        let storage = profile.services.storage.clone();
        let cookies = profile.services.cookie_store.clone();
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
            storage,
            cookies,
            events,
            runtime,
        })
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    /// Deletes the cookies and the `localStorage` of every site.
    pub fn clear_site_data(&self) -> Result<()> {
        if let Some(jar) = self.cookie_jar() {
            jar.write().clear();
        }
        let zone = ZoneId::from(ZONE);
        for (partition, origin) in self.storage.local_areas(zone)? {
            self.storage.local_for(zone, &partition, &origin)?.clear()?;
        }
        Ok(())
    }

    /// The jar in use, which the engine keeps in an isolated process where it can.
    fn cookie_jar(&self) -> Option<CookieJarHandle> {
        #[cfg(target_os = "linux")]
        if let Some(vault) = self.engine.cookie_vault() {
            use gosub_engine::cookie_vault::client::VaultCookieJar;
            return Some(VaultCookieJar::new(vault.clone(), ZoneId::from(ZONE)).handle());
        }
        self.cookies.as_ref()?.jar_for(ZoneId::from(ZONE))
    }

    pub fn next_event(&self) -> Option<EngineEvent> {
        self.events.try_recv().ok()
    }

    pub fn open_tab(&mut self, width: u32, height: u32, dark: bool) -> Result<EngineTab> {
        let handle = self
            .runtime
            .block_on(
                self.zone
                    .tab_builder()
                    .title("")
                    // Vello needs a size other than zero to create the texture.
                    .viewport(Viewport::new(0, 0, width.max(1), height.max(1)))
                    .create(),
            )
            .map_err(|e| anyhow!(text::cannot_open_tab(e)))?;

        let (commands, mut queue) = unbounded_channel();
        let target = handle.clone();
        self.runtime.spawn(async move {
            while let Some(command) = queue.recv().await {
                if target.send(command).await.is_err() {
                    break;
                }
            }
        });
        let tab = EngineTab { handle, commands };
        // Before any page, or it would show in the other theme first.
        tab.set_dark(dark);
        Ok(tab)
    }

    pub fn close_tab(&mut self, id: TabId) {
        if let Some(closing) = self.zone.detach_tab(id) {
            self.runtime.spawn(closing);
        }
        self.compositor.frames_arc().write().remove(&id);
    }

    /// The texture with the latest frame of the tab: its identifier and its size in pixels.
    pub fn frame(&self, id: TabId) -> Option<(u64, [u32; 2])> {
        match self.compositor.frame_for(id)? {
            ExternalHandle::WgpuTextureId { id, width, height, .. } => Some((id, [width, height])),
            // Vello only hands out textures; anything else would be a change in the engine.
            other => {
                log::warn!("fotograma de un tipo inesperado: {other:?}");
                None
            }
        }
    }

    pub fn texture_view(&self, id: u64) -> Option<wgpu::TextureView> {
        self.gpu.get_texture(id).map(|(_, view)| view)
    }

    /// Stops the engine and writes what is pending. With a limit: closing the window cannot wait
    /// for a server that does not answer.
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
                // The compositor already asks for a repaint with every frame.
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
