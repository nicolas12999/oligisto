//! What the interface says, in each of its languages.
//!
//! The log, the command line and the errors that keep the browser from starting are not here: they
//! go to the terminal, and always in Spanish.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "es")]
    Spanish,
    #[serde(rename = "en")]
    English,
    /// Mandarin, in simplified characters.
    #[serde(rename = "zh")]
    Chinese,
}

impl Language {
    /// Each one with its own name, so that it can be found from a language one cannot read.
    pub const NAMES: [(Self, &'static str); 3] = [
        (Self::Spanish, "Español"),
        (Self::English, "English"),
        (Self::Chinese, "中文"),
    ];
}

/// The language in use. There is one for the whole process, and the home page needs it from the
/// threads of the engine.
static CURRENT: AtomicU8 = AtomicU8::new(Language::Spanish as u8);

pub fn language() -> Language {
    match CURRENT.load(Ordering::Relaxed) {
        x if x == Language::English as u8 => Language::English,
        x if x == Language::Chinese as u8 => Language::Chinese,
        _ => Language::Spanish,
    }
}

/// `true` if it was another one.
pub fn set_language(language: Language) -> bool {
    CURRENT.swap(language as u8, Ordering::Relaxed) != language as u8
}

/// A function for each text, in Spanish, English and Chinese. Those with parameters give a `String`.
macro_rules! texts {
    (@one $name:ident $es:literal $en:literal $zh:literal) => {
        pub fn $name() -> &'static str {
            match language() {
                Language::Spanish => $es,
                Language::English => $en,
                Language::Chinese => $zh,
            }
        }
    };
    (@one $name:ident ($($arg:ident),+) $es:literal $en:literal $zh:literal) => {
        pub fn $name($($arg: impl std::fmt::Display),+) -> String {
            match language() {
                Language::Spanish => format!($es),
                Language::English => format!($en),
                Language::Chinese => format!($zh),
            }
        }
    };
    ($($name:ident $(($($arg:ident),+))?: $es:literal, $en:literal, $zh:literal;)+) => {
        $(texts!(@one $name $(($($arg),+))? $es $en $zh);)+

        #[cfg(test)]
        pub const ALL: &[(&str, [&str; 3])] = &[$((stringify!($name), [$es, $en, $zh])),+];
    };
}

texts! {
    // Shared.
    cancel: "Cancelar", "Cancel", "取消";
    close: "Cerrar", "Close", "关闭";
    settings: "Ajustes", "Settings", "设置";
    history: "Historial", "History", "历史记录";
    bookmarks: "Marcadores", "Bookmarks", "书签";
    new_tab: "Nueva pestaña", "New tab", "新建标签页";
    open_in_new_tab: "Abrir en una pestaña nueva", "Open in new tab", "在新标签页中打开";
    not_encrypted:
        "La conexión con este sitio no está cifrada",
        "The connection to this site is not encrypted",
        "与此网站的连接未加密";

    // Window.
    close_window: "Cerrar la ventana", "Close window", "关闭窗口";
    restore: "Restaurar", "Restore", "还原";
    maximize: "Maximizar", "Maximize", "最大化";
    minimize: "Minimizar", "Minimize", "最小化";
    private_title: " (incógnito)", " (private)", "（无痕）";

    // Sidebar.
    hide_sidebar: "Ocultar la barra lateral", "Hide sidebar", "隐藏侧边栏";
    pin_sidebar: "Dejar fija la barra lateral", "Pin sidebar", "固定侧边栏";
    back: "Atrás", "Back", "后退";
    forward: "Adelante", "Forward", "前进";
    stop: "Detener", "Stop", "停止";
    reload: "Recargar", "Reload", "重新加载";
    address_bar: "Barra de direcciones", "Address bar", "地址栏";
    search_short: "Busca o escribe…", "Search or type…", "搜索或输入…";
    remove_from_bookmarks: "Quitar de marcadores", "Remove bookmark", "移除书签";
    add_to_bookmarks: "Añadir a marcadores", "Add bookmark", "添加书签";
    delete: "Eliminar", "Delete", "删除";
    menu: "Menú", "Menu", "菜单";
    private: "Incógnito", "Private", "无痕";
    reset_zoom: "Restablecer el zoom", "Reset zoom", "重置缩放";
    new_private_window: "Nueva ventana de incógnito", "New private window", "新建无痕窗口";
    reopen_tab: "Reabrir pestaña cerrada", "Reopen closed tab", "重新打开关闭的标签页";
    home_page: "Página de inicio", "Home page", "主页";
    zoom: "Zoom", "Zoom", "缩放";
    zoom_in: "Ampliar", "Zoom in", "放大";
    zoom_out: "Reducir", "Zoom out", "缩小";
    key_shift: "Mayús", "Shift", "Shift";
    key_home: "Inicio", "Home", "Home";

    // Bookmark bar.
    hide_bookmark_bar: "Ocultar la barra de marcadores", "Hide bookmark bar", "隐藏书签栏";
    pin_bookmark_bar: "Dejar fija la barra de marcadores", "Pin bookmark bar", "固定书签栏";
    no_bookmarks:
        "Aquí aparecerán tus marcadores. Ctrl+D añade la página actual",
        "Your bookmarks will appear here. Ctrl+D adds the current page",
        "您的书签将显示在这里。按 Ctrl+D 添加当前页面";

    // Address bar.
    not_secure: "No seguro", "Not secure", "不安全";
    search_or_address: "Busca o escribe una dirección", "Search or type an address", "搜索或输入网址";

    // Page.
    tab_crashed: "Esta pestaña ha dejado de funcionar", "This tab has crashed", "此标签页已崩溃";
    open_again: "Volver a abrirla", "Open it again", "重新打开";
    open_link: "Abrir enlace en una pestaña nueva", "Open link in new tab", "在新标签页中打开链接";
    copy_link: "Copiar enlace", "Copy link", "复制链接";
    open_image: "Abrir imagen en una pestaña nueva", "Open image in new tab", "在新标签页中打开图片";
    copy_image_address: "Copiar dirección de la imagen", "Copy image address", "复制图片地址";
    paste: "Pegar", "Paste", "粘贴";

    // Downloads.
    more(count): "Y {count} más", "And {count} more", "还有 {count} 项";
    save: "Guardar", "Save", "保存";
    discard: "Descartar", "Discard", "放弃";
    of_total(total): " de {total}", " of {total}", " / {total}";
    saved_in(folder): "Guardado en {folder}", "Saved in {folder}", "已保存到 {folder}";
    download_failed(error): "Ha fallado: {error}", "Failed: {error}", "下载失败：{error}";
    download_name: "descarga", "download", "下载";
    no_download_dir:
        "No se encuentra la carpeta de descargas",
        "The downloads folder cannot be found",
        "找不到下载文件夹";

    // Notices.
    history_cleared: "Historial borrado", "History cleared", "历史记录已清除";
    bookmark_removed: "Marcador eliminado", "Bookmark removed", "书签已删除";
    bookmark_added: "Añadido a marcadores", "Bookmark added", "已添加书签";
    no_pickers:
        "Los selectores de fecha y color todavía no están disponibles",
        "Date and colour pickers are not available yet",
        "日期和颜色选择器尚不可用";
    renderer_crashed(site):
        "Ha fallado el proceso que muestra {site}. Recarga la página.",
        "The process that shows {site} has failed. Reload the page.",
        "显示 {site} 的进程出错。请重新加载页面。";
    wrong_address(url): "La dirección no es válida: {url}", "The address is not valid: {url}", "网址无效：{url}";
    cannot_open_private(error):
        "No se puede abrir la ventana de incógnito: {error}",
        "The private window cannot be opened: {error}",
        "无法打开无痕窗口：{error}";
    cannot_open_tab(error):
        "No se puede abrir la pestaña: {error}",
        "The tab cannot be opened: {error}",
        "无法打开标签页：{error}";
    cannot_save(file): "No se puede guardar {file}", "{file} cannot be saved", "无法保存 {file}";
    site_data_cleared: "Cookies y datos borrados", "Cookies and data deleted", "Cookie 和数据已删除";
    site_data_not_cleared(error):
        "No se han podido borrar todos los datos: {error}",
        "Not all the data could be deleted: {error}",
        "无法删除全部数据：{error}";

    // History panel.
    today: "Hoy", "Today", "今天";
    yesterday: "Ayer", "Yesterday", "昨天";
    no_private_history:
        "En una ventana de incógnito no se guarda el historial",
        "A private window keeps no history",
        "无痕窗口不保存历史记录";
    delete_all: "Borrar todo", "Delete all", "全部删除";
    search_history: "Buscar en el historial", "Search history", "搜索历史记录";
    history_empty:
        "Aquí aparecerán las páginas que visites",
        "The pages you visit will appear here",
        "您访问过的页面将显示在这里";
    no_matches: "Ninguna página coincide", "No page matches", "没有匹配的页面";
    forget_visit: "Quitar del historial", "Remove from history", "从历史记录中移除";

    // Settings panel.
    appearance: "Apariencia", "Appearance", "外观";
    language_title: "Idioma", "Language", "语言";
    language_hint: "El de la interfaz, no el de las páginas", "For the interface, not for the pages", "仅用于界面，不影响网页";
    theme: "Tema", "Theme", "主题";
    theme_private_hint:
        "En las ventanas de incógnito es siempre el mismo",
        "Private windows always have the same one",
        "无痕窗口始终使用同一主题";
    theme_hint: "El del sistema cambia con el escritorio", "System follows the desktop", "“系统”会跟随桌面主题";
    theme_system: "Sistema", "System", "系统";
    theme_light: "Claro", "Light", "浅色";
    theme_dark: "Oscuro", "Dark", "深色";
    sidebar_pinned: "Barra lateral fija", "Pinned sidebar", "固定侧边栏";
    sidebar_pinned_hint:
        "Si no, sale al llevar el ratón al borde izquierdo",
        "Otherwise it shows when the mouse reaches the left edge",
        "否则，鼠标移到左边缘时才会显示";
    bookmark_bar_pinned: "Barra de marcadores fija", "Pinned bookmark bar", "固定书签栏";
    bookmark_bar_pinned_hint:
        "Si no, sale al llevar el ratón al borde derecho",
        "Otherwise it shows when the mouse reaches the right edge",
        "否则，鼠标移到右边缘时才会显示";
    default_zoom: "Zoom de las páginas", "Page zoom", "页面缩放";
    default_zoom_hint: "El que tienen al abrir una pestaña", "What new tabs start with", "新标签页的初始缩放";
    search: "Búsqueda", "Search", "搜索";
    search_engine: "Buscador", "Search engine", "搜索引擎";
    search_engine_hint:
        "Para lo que escribas en la barra de direcciones",
        "For what you type in the address bar",
        "用于地址栏中输入的内容";
    other: "Otro", "Other", "其他";
    custom_search_hint: "Tiene que funcionar sin JavaScript", "It has to work without JavaScript", "必须能在没有 JavaScript 的情况下使用";
    custom_search_wrong:
        "Escribe su dirección con %s en el parámetro de la búsqueda. Hasta entonces se usa DuckDuckGo",
        "Type its address with %s in the search parameter. Until then, DuckDuckGo is used",
        "请输入其网址，并在搜索参数处写 %s。在此之前将使用 DuckDuckGo";
    custom_search_example:
        "https://ejemplo.com/buscar?q=%s",
        "https://example.com/search?q=%s",
        "https://example.com/search?q=%s";
    downloads: "Descargas", "Downloads", "下载";
    download_dir_missing(default):
        "Esa carpeta no existe. Se usa {default}",
        "That folder does not exist. {default} is used",
        "该文件夹不存在。将使用 {default}";
    download_dir_hint:
        "La carpeta donde se guardan. Vacío, la del sistema",
        "The folder they are saved in. Empty for the system's",
        "保存文件的文件夹。留空则使用系统默认";
    privacy: "Privacidad", "Privacy", "隐私";
    clear_history_hint:
        "Las páginas visitadas. Los marcadores se conservan",
        "The visited pages. Bookmarks are kept",
        "访问过的页面。书签会保留";
    clear: "Borrar", "Delete", "删除";
    confirm_clear: "Sí, borrar", "Yes, delete", "确认删除";
    site_data: "Cookies y datos de los sitios", "Cookies and site data", "Cookie 和网站数据";
    site_data_hint: "Se cerrará la sesión en todos los sitios", "You will be signed out of every site", "您将退出所有网站的登录";
    engine: "motor Gosub", "Gosub engine", "Gosub 引擎";

    // Home page.
    html_language: "es", "en", "zh-CN";
    home_title: "Inicio", "Home", "主页";
    private_mode: "Modo incógnito", "Private mode", "无痕模式";
    private_forgets:
        "Al cerrar esta ventana se olvidan las páginas visitadas, las cookies y los datos de los sitios. Se conservan los marcadores y los archivos que descargues.",
        "When this window closes, the visited pages, the cookies and the site data are forgotten. Bookmarks and the files you download are kept.",
        "关闭此窗口后，访问过的页面、Cookie 和网站数据都会被清除。书签和下载的文件会保留。";
    private_limits:
        "Los sitios y tu proveedor de internet sí pueden ver lo que haces.",
        "Sites and your internet provider can still see what you do.",
        "网站和您的网络服务提供商仍然可以看到您的活动。";
    most_visited: "Más visitados", "Most visited", "最常访问";
    search_web: "Buscar en la web", "Search the web", "搜索网页";

    // Error pages.
    try_again: "Volver a intentarlo", "Try again", "重试";
    connect_error: "No se puede conectar", "Cannot connect", "无法连接";
    connect_error_why:
        "El servidor no existe o no responde. Comprueba la dirección y tu conexión a internet.",
        "The server does not exist or does not answer. Check the address and your internet connection.",
        "服务器不存在或没有响应。请检查网址和网络连接。";
    timeout_error: "El servidor tarda demasiado", "The server takes too long", "服务器响应超时";
    timeout_error_why: "No ha respondido a tiempo.", "It has not answered in time.", "服务器未能及时响应。";
    tls_error: "La conexión no es segura", "The connection is not secure", "连接不安全";
    tls_expired: "El certificado del sitio ha caducado.", "The site's certificate has expired.", "该网站的证书已过期。";
    tls_not_yet_valid:
        "El certificado del sitio todavía no es válido.",
        "The site's certificate is not valid yet.",
        "该网站的证书尚未生效。";
    tls_unknown_issuer:
        "No se reconoce a quien ha emitido el certificado del sitio.",
        "The issuer of the site's certificate is not known.",
        "无法识别该网站证书的颁发者。";
    tls_wrong_host: "El certificado es de otro sitio.", "The certificate belongs to another site.", "该证书属于其他网站。";
    tls_revoked:
        "El certificado del sitio ha sido revocado.",
        "The site's certificate has been revoked.",
        "该网站的证书已被吊销。";
    tls_other:
        "No se ha podido establecer una conexión cifrada con el sitio.",
        "An encrypted connection to the site could not be made.",
        "无法与该网站建立加密连接。";
    blocked_error: "Página bloqueada", "Page blocked", "页面已被阻止";
    blocked_port:
        "Ese puerto está reservado para otros servicios.",
        "That port is reserved for other services.",
        "该端口保留给其他服务使用。";
    blocked_scheme:
        "El navegador no conoce ese tipo de dirección.",
        "The browser does not know that kind of address.",
        "浏览器不支持此类网址。";
    blocked_policy:
        "Una política de seguridad impide cargarla.",
        "A security policy keeps it from loading.",
        "安全策略阻止加载此页面。";
    url_error: "La dirección no es válida", "The address is not valid", "网址无效";
    url_error_why: "Revisa que esté bien escrita.", "Check that it is well written.", "请检查网址是否正确。";
    redirect_error: "Redirección incorrecta", "Wrong redirect", "重定向错误";
    redirect_error_why:
        "El sitio redirige a un lugar al que no se puede llegar.",
        "The site redirects to a place that cannot be reached.",
        "该网站重定向到了无法访问的位置。";
    transfer_error: "Conexión interrumpida", "Connection interrupted", "连接中断";
    transfer_error_why:
        "La conexión se ha cortado antes de terminar.",
        "The connection was cut before the end.",
        "连接在完成之前已断开。";
    file_error: "No se puede leer", "Cannot read", "无法读取";
    file_error_why:
        "Ha fallado el acceso a un archivo local.",
        "A local file could not be accessed.",
        "访问本地文件失败。";
    content_error: "No se puede mostrar", "Cannot show the page", "无法显示";
    content_error_why:
        "La respuesta no se ha podido interpretar como una página.",
        "The answer could not be understood as a page.",
        "无法将响应解析为网页。";
    other_error: "No se puede cargar la página", "The page cannot be loaded", "无法加载页面";
    other_error_why: "Ha ocurrido un error inesperado.", "An unexpected error has occurred.", "发生了意外错误。";
}

/// `month` goes from 1 to 12.
pub fn date(year: usize, month: usize, day: usize) -> String {
    const SPANISH: [&str; 12] = [
        "enero",
        "febrero",
        "marzo",
        "abril",
        "mayo",
        "junio",
        "julio",
        "agosto",
        "septiembre",
        "octubre",
        "noviembre",
        "diciembre",
    ];
    const ENGLISH: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    match language() {
        Language::Spanish => format!("{day} de {} de {year}", SPANISH[month - 1]),
        Language::English => format!("{} {day}, {year}", ENGLISH[month - 1]),
        Language::Chinese => format!("{year}年{month}月{day}日"),
    }
}

/// A number with one decimal.
pub fn decimal(number: f64) -> String {
    let text = format!("{number:.1}");
    match language() {
        Language::Spanish => text.replace('.', ","),
        Language::English | Language::Chinese => text,
    }
}

/// `1.0` is 100 %.
pub fn percent(ratio: f32) -> String {
    let number = ratio * 100.0;
    match language() {
        Language::Spanish => format!("{number:.0} %"),
        Language::English | Language::Chinese => format!("{number:.0}%"),
    }
}

/// What a button does and the keys that do the same.
pub fn with_keys(text: &str, keys: &str) -> String {
    match language() {
        Language::Spanish | Language::English => format!("{text} ({keys})"),
        Language::Chinese => format!("{text}（{keys}）"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parameters of a text: what goes between braces.
    fn parameters(text: &str) -> Vec<&str> {
        let mut found: Vec<_> = text
            .split('{')
            .skip(1)
            .filter_map(|rest| rest.split_once('}'))
            .map(|(name, _)| name)
            .collect();
        found.sort_unstable();
        found
    }

    #[test]
    fn every_language_says_the_same() {
        for (name, [es, en, zh]) in ALL {
            for text in [es, en, zh] {
                assert!(!text.is_empty(), "{name}");
                assert_eq!(parameters(text), parameters(es), "{name}: {text}");
                assert_eq!(text.contains("%s"), es.contains("%s"), "{name}: {text}");
            }
        }
    }

    #[test]
    fn languages_are_saved_by_their_code() {
        for (language, code) in [
            (Language::Spanish, "\"es\""),
            (Language::English, "\"en\""),
            (Language::Chinese, "\"zh\""),
        ] {
            assert_eq!(serde_json::to_string(&language).unwrap(), code);
            assert_eq!(serde_json::from_str::<Language>(code).unwrap(), language);
        }
    }
}
