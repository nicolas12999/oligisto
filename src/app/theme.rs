//! The looks: colours, typeface and icons.

use crate::settings::ThemeChoice;
use eframe::egui::{
    self, vec2, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Response, Sense, Shadow,
    Stroke, TextStyle, Theme, ThemePreference, Vec2,
};
pub use egui_phosphor::regular as icons;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const ICONS: &str = "icons";

pub struct Palette {
    /// The gradient of the window background, from the top left corner to the opposite one.
    pub backdrop: [Color32; 2],
    /// The sidebar when it floats over the page.
    pub panel: Color32,
    pub popup: Color32,
    /// What a page that has not painted anything yet looks like.
    pub page: Color32,
    pub text: Color32,
    pub weak: Color32,
    pub hover: Color32,
    /// What is active on the window background: the current tab.
    pub active: Color32,
    /// What is chosen in menus and floating panels, which are nearly white in the light theme.
    pub selected: Color32,
    pub border: Color32,
    /// The border of what floats over the page. Opaque, or the page would show through.
    pub outline: Color32,
    pub accent: Color32,
    pub warning: Color32,
    pub shadow: Color32,
}

const fn white(alpha: u8) -> Color32 {
    Color32::from_rgba_premultiplied(alpha, alpha, alpha, alpha)
}

const DARK: Palette = Palette {
    backdrop: [Color32::from_rgb(0x33, 0x25, 0x20), Color32::from_rgb(0x1B, 0x17, 0x18)],
    panel: Color32::from_rgb(0x26, 0x1E, 0x1B),
    popup: Color32::from_rgb(0x2C, 0x24, 0x21),
    page: Color32::from_rgb(0x1E, 0x19, 0x17),
    text: Color32::from_rgb(0xEE, 0xE6, 0xE2),
    weak: Color32::from_rgb(0xA8, 0x9A, 0x93),
    hover: white(14),
    active: white(28),
    selected: white(28),
    border: white(20),
    outline: Color32::from_rgb(0x3D, 0x32, 0x2E),
    accent: Color32::from_rgb(0xE5, 0x80, 0x4E),
    warning: Color32::from_rgb(0xF0, 0xB4, 0x5A),
    shadow: Color32::from_black_alpha(110),
};

/// For private windows, which have to be told apart at a glance.
static PRIVATE: Palette = Palette {
    backdrop: [Color32::from_rgb(0x3B, 0x2A, 0x57), Color32::from_rgb(0x1A, 0x15, 0x24)],
    panel: Color32::from_rgb(0x26, 0x1D, 0x35),
    popup: Color32::from_rgb(0x2B, 0x22, 0x3C),
    page: Color32::from_rgb(0x1A, 0x15, 0x23),
    text: Color32::from_rgb(0xEB, 0xE5, 0xF3),
    weak: Color32::from_rgb(0xA1, 0x95, 0xB2),
    outline: Color32::from_rgb(0x3F, 0x33, 0x55),
    accent: Color32::from_rgb(0xB8, 0x96, 0xF5),
    ..DARK
};

static LIGHT: Palette = Palette {
    backdrop: [Color32::from_rgb(0xF5, 0xE3, 0xD8), Color32::from_rgb(0xE5, 0xDB, 0xDD)],
    panel: Color32::from_rgb(0xF5, 0xEB, 0xE5),
    popup: Color32::from_rgb(0xFF, 0xFB, 0xF9),
    page: Color32::WHITE,
    text: Color32::from_rgb(0x2B, 0x23, 0x20),
    weak: Color32::from_rgb(0x7D, 0x6E, 0x67),
    hover: Color32::from_black_alpha(13),
    active: white(190),
    selected: Color32::from_black_alpha(24),
    border: Color32::from_black_alpha(24),
    outline: Color32::from_rgb(0xDF, 0xD3, 0xCC),
    accent: Color32::from_rgb(0xB7, 0x41, 0x0E),
    warning: Color32::from_rgb(0xA8, 0x62, 0x00),
    shadow: Color32::from_black_alpha(45),
};

/// Whether this process is a private window. It is for its whole life, so there is no need to carry
/// it around everywhere something is drawn.
static IS_PRIVATE: AtomicBool = AtomicBool::new(false);

pub fn palette(dark: bool) -> &'static Palette {
    if IS_PRIVATE.load(Ordering::Relaxed) {
        &PRIVATE
    } else if dark {
        const { &DARK }
    } else {
        &LIGHT
    }
}

pub fn of(ui: &egui::Ui) -> &'static Palette {
    palette(ui.visuals().dark_mode)
}

pub fn install(ctx: &egui::Context, private: bool) {
    IS_PRIVATE.store(private, Ordering::Relaxed);
    #[cfg(target_os = "linux")]
    follow_desktop_theme(ctx);

    ctx.set_fonts(fonts());

    for theme in [Theme::Dark, Theme::Light] {
        ctx.style_mut_of(theme, |style| apply(style, palette(theme == Theme::Dark)));
    }
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let inter = FontData::from_static(include_bytes!("../../assets/fonts/Inter-Regular.otf"));
    fonts.font_data.insert("inter".into(), Arc::new(inter));
    // Neither Inter nor egui's own have Chinese. Just the usual characters (GB 2312) and nothing else:
    // the whole typeface takes eight megabytes.
    let noto = FontData::from_static(include_bytes!("../../assets/fonts/NotoSansSC-Subset.otf"));
    fonts.font_data.insert("noto-sc".into(), Arc::new(noto));
    // egui's own stay behind them, for what Inter does not have.
    if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
        family.insert(0, "inter".into());
        family.insert(1, "noto-sc".into());
    }
    // In a family of its own: its codes are for private use, and another typeface may draw
    // something else for them.
    let phosphor = egui_phosphor::Variant::Regular.font_data();
    fonts.font_data.insert(ICONS.into(), Arc::new(phosphor));
    fonts
        .families
        .insert(FontFamily::Name(ICONS.into()), vec![ICONS.into()]);
    fonts
}

pub fn set_theme(ctx: &egui::Context, choice: ThemeChoice) {
    ctx.set_theme(match choice {
        // A private window has a single look, and it is dark.
        _ if IS_PRIVATE.load(Ordering::Relaxed) => ThemePreference::Dark,
        ThemeChoice::System => ThemePreference::System,
        ThemeChoice::Light => ThemePreference::Light,
        ThemeChoice::Dark => ThemePreference::Dark,
    });
}

/// Asks the desktop for its theme and keeps up with it. The window library only knows it on other
/// systems; here egui would always fall back to the same one.
#[cfg(target_os = "linux")]
fn follow_desktop_theme(ctx: &egui::Context) {
    let (first, answered) = std::sync::mpsc::channel();
    let ctx = ctx.clone();
    let listen = move || -> zbus::Result<()> {
        const NAMESPACE: &str = "org.freedesktop.appearance";
        const KEY: &str = "color-scheme";
        let apply = |value: zbus::zvariant::OwnedValue| {
            // 1 is dark, 2 is light and 0 is no preference.
            let theme = match u32::try_from(value) {
                Ok(1) => Theme::Dark,
                Ok(_) => Theme::Light,
                Err(_) => return,
            };
            ctx.options_mut(|o| o.fallback_theme = theme);
            ctx.request_repaint();
        };
        let connection = zbus::blocking::Connection::session()?;
        let portal = zbus::blocking::Proxy::new(
            &connection,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
        )?;
        let changes = portal.receive_signal("SettingChanged")?;
        apply(portal.call("ReadOne", &(NAMESPACE, KEY))?);
        let _ = first.send(());
        for change in changes {
            let body = change.body();
            let (namespace, key, value): (String, String, zbus::zvariant::OwnedValue) = body.deserialize()?;
            if namespace == NAMESPACE && key == KEY {
                apply(value);
            }
        }
        Ok(())
    };
    std::thread::spawn(move || {
        if let Err(e) = listen() {
            log::info!("el escritorio no indica su tema: {e}");
        }
    });
    // Long enough to start in the right theme, and no longer: there may be no portal at all.
    let _ = answered.recv_timeout(std::time::Duration::from_millis(250));
}

fn apply(style: &mut egui::Style, palette: &Palette) {
    for (text, size) in [
        (TextStyle::Body, 13.5),
        (TextStyle::Button, 13.5),
        (TextStyle::Small, 11.5),
        (TextStyle::Heading, 21.0),
    ] {
        style.text_styles.insert(text, FontId::proportional(size));
    }
    style.spacing.item_spacing = vec2(8.0, 4.0);
    style.spacing.button_padding = vec2(10.0, 5.0);
    style.spacing.interact_size.y = 28.0;
    style.spacing.menu_margin = 6.into();

    let visuals = &mut style.visuals;
    visuals.weak_text_color = Some(palette.weak);
    visuals.panel_fill = palette.panel;
    visuals.window_fill = palette.popup;
    visuals.window_stroke = Stroke::new(1.0, palette.outline);
    visuals.menu_corner_radius = CornerRadius::same(12);
    visuals.popup_shadow = shadow(palette, 24);
    visuals.warn_fg_color = palette.warning;
    visuals.selection.bg_fill = palette.accent.gamma_multiply(0.35);
    visuals.selection.stroke.color = palette.text;
    visuals.text_cursor.stroke = Stroke::new(1.5, palette.accent);
    let widgets = &mut visuals.widgets;
    for (widget, fill) in [
        (&mut widgets.noninteractive, Color32::TRANSPARENT),
        (&mut widgets.inactive, palette.hover),
        (&mut widgets.hovered, palette.selected),
        (&mut widgets.active, palette.selected),
        (&mut widgets.open, palette.selected),
    ] {
        widget.corner_radius = CornerRadius::same(8);
        widget.expansion = 0.0;
        widget.weak_bg_fill = fill;
        widget.bg_fill = fill;
        widget.bg_stroke = Stroke::NONE;
        widget.fg_stroke.color = palette.text;
    }
    // The line of the separators.
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.border);
}

pub fn shadow(palette: &Palette, blur: u8) -> Shadow {
    Shadow {
        offset: [0, (blur / 4) as i8],
        blur,
        spread: 0,
        color: palette.shadow,
    }
}

/// The window background, made so that the GPU does the gradient: four pixels, stretched.
pub fn backdrop(ctx: &egui::Context, dark: bool) -> egui::TextureHandle {
    let [from, to] = palette(dark).backdrop;
    let middle = from.lerp_to_gamma(to, 0.5);
    let image = egui::ColorImage::new([2, 2], vec![from, middle, middle, to]);
    ctx.load_texture("backdrop", image, egui::TextureOptions::LINEAR)
}

pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(ICONS.into()))
}

/// Side of the icon buttons.
pub const ICON_BUTTON: f32 = 28.0;

/// A button without a frame, just the icon.
pub fn icon_button(ui: &mut egui::Ui, icon: &str, hint: &str, enabled: bool) -> Response {
    let color = of(ui).weak;
    tinted_icon_button(ui, icon, hint, enabled, color)
}

/// The cross at the right of a row, which only shows while `shown`. `true` if it was pressed.
pub fn row_cross(ui: &mut egui::Ui, shown: bool, rect: egui::Rect, hint: &str) -> bool {
    if !shown {
        // Takes up its id all the same. Otherwise those of everything after it would change as it
        // comes and goes: egui would lose track of them, and frame them in red in debug builds.
        ui.skip_ahead_auto_ids(1);
        return false;
    }
    let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("cross").max_rect(rect));
    icon_button(&mut ui, icons::X, hint, true).clicked()
}

pub fn tinted_icon_button(ui: &mut egui::Ui, icon: &str, hint: &str, enabled: bool, tint: Color32) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(ICON_BUTTON), sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, hint));
    let palette = of(ui);
    let color = if !enabled {
        tint.gamma_multiply(0.4)
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 7.0, palette.hover);
        // Those with a colour of their own keep it.
        if tint == palette.weak {
            palette.text
        } else {
            tint
        }
    } else {
        tint
    };
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, icon, icon_font(17.0), color);
    response.on_hover_text(hint)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text;

    /// Without the typeface, or with a character it does not have, there would be boxes instead.
    #[test]
    fn every_text_can_be_drawn() {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts());
        // The fonts are not there until the first frame.
        let _ = ctx.run_ui(egui::RawInput::default(), |_| {});
        let font = FontId::proportional(13.5);
        let names = text::Language::NAMES.map(|(_, name)| ("language", [name; 3]));
        for (name, texts) in text::ALL.iter().chain(&names) {
            for text in texts {
                assert!(ctx.fonts_mut(|f| f.has_glyphs(&font, text)), "{name}: {text}");
            }
        }
        // One that is not in GB 2312, to know that the question means something.
        assert!(!ctx.fonts_mut(|f| f.has_glyphs(&font, "龘")));
    }
}
