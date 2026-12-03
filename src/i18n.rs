use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Es,
    Zh,
    Pt,
    Fr,
    De,
    It,
    Ja,
}

impl Language {
    pub const ALL: &'static [Language] = &[
        Language::En,
        Language::Es,
        Language::Zh,
        Language::Pt,
        Language::Fr,
        Language::De,
        Language::It,
        Language::Ja,
    ];

    pub fn code(&self) -> &'static str {
        match self {
            Language::En => "en",
            Language::Es => "es",
            Language::Zh => "zh",
            Language::Pt => "pt",
            Language::Fr => "fr",
            Language::De => "de",
            Language::It => "it",
            Language::Ja => "ja",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Language::En => "English",
            Language::Es => "Español",
            Language::Zh => "简体中文",
            Language::Pt => "Português",
            Language::Fr => "Français",
            Language::De => "Deutsch",
            Language::It => "Italiano",
            Language::Ja => "日本語",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code.to_lowercase().trim() {
            "es" | "es-es" | "es-mx" | "es-ar" | "spanish" => Language::Es,
            "zh" | "zh-cn" | "zh-hans" | "zh-tw" | "zh-hant" | "chinese" => Language::Zh,
            "pt" | "pt-pt" | "pt-br" | "portuguese" => Language::Pt,
            "fr" | "fr-fr" | "fr-ca" | "french" => Language::Fr,
            "de" | "de-de" | "de-at" | "de-ch" | "german" => Language::De,
            "it" | "it-it" | "italian" => Language::It,
            "ja" | "ja-jp" | "japanese" => Language::Ja,
            "en" | "en-us" | "en-gb" | "english" => Language::En,
            _ => Language::En,
        }
    }
}

pub struct Translations {
    // Tray Menu
    pub tray_open: &'static str,
    pub tray_downloads: &'static str,
    pub tray_copy_token: &'static str,
    pub tray_regenerate_token: &'static str,
    pub tray_browser: &'static str,
    pub tray_settings: &'static str,
    pub tray_autostart: &'static str,
    pub tray_notifications: &'static str,
    pub tray_sound: &'static str,
    pub tray_open_folder: &'static str,
    pub tray_clipboard: &'static str,
    pub tray_quickshare: &'static str,
    pub tray_auto_update: &'static str,
    pub tray_language: &'static str,
    pub tray_check_updates: &'static str,
    pub tray_exit: &'static str,
    pub tray_tooltip: &'static str,
    pub token_copied: &'static str,
    pub token_regenerated: &'static str,

    // UI Window
    pub ui_title: &'static str,
    pub ui_status_online: &'static str,
    pub ui_host_prefix: &'static str,
    pub ui_scan_tip: &'static str,
    pub ui_footer_hint: &'static str,
    pub ui_btn_downloads: &'static str,
    pub ui_btn_token: &'static str,
    pub ui_btn_browser: &'static str,
    pub ui_btn_minimize: &'static str,
    pub ui_btn_regenerate_token: &'static str,

    // Notifications
    pub notif_file_received_title: &'static str,
    pub notif_clipboard_title: &'static str,
    pub notif_copied: &'static str,
    pub notif_saved_in: &'static str,

    // Updater
    pub update_offline: &'static str,
    pub update_latest_prefix: &'static str,
    pub update_silent_done_fmt: &'static str,

    // Web Setup
    pub setup_version: &'static str,
    pub setup_online_badge: &'static str,
    pub setup_connection_with: &'static str,
    pub setup_host_mdns: &'static str,
    pub setup_lan_ip: &'static str,
    pub setup_security: &'static str,
    pub setup_authenticated: &'static str,
    pub setup_pending: &'static str,
    pub setup_btn_install: &'static str,
    pub setup_btn_connect: &'static str,
    pub setup_btn_download_file: &'static str,
    pub setup_instructions_title: &'static str,
    pub setup_step1: &'static str,
    pub setup_step2: &'static str,
    pub setup_step3: &'static str,
    pub setup_tab_ios: &'static str,
    pub setup_tab_android: &'static str,
    pub setup_web_files_title: &'static str,
    pub setup_web_drop_hint: &'static str,
    pub setup_web_send_files: &'static str,
    pub setup_web_sending: &'static str,
    pub setup_web_sent_ok: &'static str,
    pub setup_web_clipboard_title: &'static str,
    pub setup_web_clipboard_placeholder: &'static str,
    pub setup_web_send_text: &'static str,
    pub setup_web_get_clipboard: &'static str,
    pub setup_web_token_label: &'static str,
    pub setup_web_token_placeholder: &'static str,
    pub setup_web_auth_required: &'static str,
    pub setup_web_quickshare_title: &'static str,
    pub setup_web_quickshare_body: &'static str,
    pub setup_web_error_prefix: &'static str,
    pub setup_web_empty_text: &'static str,
    pub setup_web_no_files: &'static str,
    pub setup_web_invalid_token: &'static str,
    pub setup_web_clipboard_disabled: &'static str,
    pub setup_web_clipboard_empty: &'static str,
    pub setup_web_clipboard_copied: &'static str,
    pub setup_pairing_expired: &'static str,
    pub setup_ios_auth_required: &'static str,
    pub tray_send_files: &'static str,
    pub tray_send_quickshare: &'static str,
    pub tray_clear_shared: &'static str,
    pub setup_web_download_title: &'static str,
    pub setup_web_download_empty: &'static str,
    pub setup_web_download_btn: &'static str,
    pub setup_web_refresh_btn: &'static str,
    pub notif_files_shared_fmt: &'static str,
    pub notif_quickshare_searching: &'static str,
    pub notif_quickshare_none_found: &'static str,
    pub notif_quickshare_sent_fmt: &'static str,
}

pub const EN_TRANSLATIONS: Translations = Translations {
    tray_open: "📱 Open Drop Bridge",
    tray_downloads: "📂 Open Downloads",
    tray_copy_token: "📋 Copy Token",
    tray_regenerate_token: "🔄 Regenerate Token",
    tray_browser: "🌐 Open in Browser",
    tray_settings: "⚙️ Settings",
    tray_autostart: "Start with Windows",
    tray_notifications: "System Notifications",
    tray_sound: "Sound on Receive",
    tray_open_folder: "Open Folder on Receive",
    tray_clipboard: "Sync Clipboard",
    tray_quickshare: "Quick Share (Android)",
    tray_auto_update: "Automatic Updates",
    tray_language: "🌐 Language",
    tray_check_updates: "🔄 Check for Updates...",
    tray_exit: "❌ Exit",
    tray_tooltip: "Drop Bridge - Online",
    token_copied: "Security token copied to clipboard",
    token_regenerated: "Security tokens regenerated. Previously paired devices have been revoked.",

    ui_title: "Drop Bridge",
    ui_status_online: "● Online  -  Ready to receive",
    ui_host_prefix: "Host:",
    ui_scan_tip: "Scan with your phone camera:",
    ui_footer_hint: "Works with iOS Shortcuts and Android / Web transfer.",
    ui_btn_downloads: "Open Downloads",
    ui_btn_token: "Copy Token",
    ui_btn_browser: "Open in Browser",
    ui_btn_minimize: "Minimize to Tray",
    ui_btn_regenerate_token: "Regenerate Token",

    notif_file_received_title: "Drop Bridge - File received",
    notif_clipboard_title: "Drop Bridge - Clipboard",
    notif_copied: "Copied to clipboard:",
    notif_saved_in: "Saved in",

    update_offline: "Could not check for updates (offline)",
    update_latest_prefix: "Drop Bridge is up to date",
    update_silent_done_fmt: "Drop Bridge was silently updated to {}. Changes will apply on next launch.",

    setup_version: "Version:",
    setup_online_badge: "Online",
    setup_connection_with: "Connection with",
    setup_host_mdns: "mDNS Host:",
    setup_lan_ip: "LAN IP:",
    setup_security: "Security:",
    setup_authenticated: "Authenticated ✓",
    setup_pending: "Pending",
    setup_btn_install: "1. Download & Install Drop Bridge Shortcut",
    setup_btn_connect: "2. Link & Configure this PC",
    setup_btn_download_file: "Download .shortcut file directly",
    setup_instructions_title: "Instructions:",
    setup_step1: "1. Tap step 1 to download and install the Drop Bridge Shortcut on your iPhone.",
    setup_step2: "2. Tap step 2 to import the security token and link this PC automatically.",
    setup_step3: "3. Ready! Share photos, videos, or documents directly from the iOS Share Sheet.",
    setup_tab_ios: "iPhone / iPad",
    setup_tab_android: "Android / Web",
    setup_web_files_title: "Send Files to PC",
    setup_web_drop_hint: "Tap to choose files or drag and drop here",
    setup_web_send_files: "Send Files",
    setup_web_sending: "Sending...",
    setup_web_sent_ok: "Sent successfully",
    setup_web_clipboard_title: "Clipboard Sync",
    setup_web_clipboard_placeholder: "Paste text or a link to send to your PC...",
    setup_web_send_text: "Send Text",
    setup_web_get_clipboard: "Read PC Clipboard",
    setup_web_token_label: "Security Token",
    setup_web_token_placeholder: "Paste the token from Drop Bridge",
    setup_web_auth_required: "Scan the QR code or enter the security token to send files.",
    setup_web_quickshare_title: "Android Quick Share (Same Wi-Fi)",
    setup_web_quickshare_body: "On local Wi-Fi, you do not need this page. Use Android Share -> Quick Share directly while Drop Bridge is running. Over Tailscale or VPN, use the web upload above and bookmark this page for quick access.",
    setup_web_error_prefix: "Error:",
    setup_web_empty_text: "Enter some text first.",
    setup_web_no_files: "Select at least one file first.",
    setup_web_invalid_token: "Invalid security token. Scan the QR code again or check your token.",
    setup_web_clipboard_disabled: "Clipboard sync is disabled in Drop Bridge settings.",
    setup_web_clipboard_empty: "PC clipboard is empty.",
    setup_web_clipboard_copied: "Loaded PC clipboard.",
    setup_pairing_expired: "This pairing link has expired or was already used. Scan a fresh QR code from Drop Bridge.",
    setup_ios_auth_required: "Scan a fresh QR code or enter a valid token in the Web tab before linking the Shortcut.",
    tray_send_files: "📤 Send Files to Phone...",
    tray_send_quickshare: "📡 Send via Quick Share (Android)...",
    tray_clear_shared: "🧹 Clear Shared Files",
    setup_web_download_title: "Files from PC",
    setup_web_download_empty: "No files shared from this PC yet. Choose 'Send Files to Phone' in the tray menu or launch with --send.",
    setup_web_download_btn: "Download",
    setup_web_refresh_btn: "Refresh",
    notif_files_shared_fmt: "{} file(s) ready to download on your phone.",
    notif_quickshare_searching: "Searching for nearby Android Quick Share devices...",
    notif_quickshare_none_found: "No nearby Quick Share device found. Enable Quick Share visibility (Everyone) on your phone, or download the files from the web portal.",
    notif_quickshare_sent_fmt: "Sending {} file(s) via Quick Share to {}...",
};

pub const ES_TRANSLATIONS: Translations = Translations {
    tray_open: "📱 Abrir Drop Bridge",
    tray_downloads: "📂 Abrir descargas",
    tray_copy_token: "📋 Copiar token",
    tray_regenerate_token: "🔄 Regenerar token",
    tray_browser: "🌐 Abrir en navegador",
    tray_settings: "⚙️ Ajustes",
    tray_autostart: "Iniciar con Windows",
    tray_notifications: "Notificaciones del sistema",
    tray_sound: "Sonido al recibir",
    tray_open_folder: "Abrir carpeta al recibir",
    tray_clipboard: "Sincronizar portapapeles",
    tray_quickshare: "Quick Share (Android)",
    tray_auto_update: "Actualizaciones automáticas",
    tray_language: "🌐 Idioma",
    tray_check_updates: "🔄 Buscar actualizaciones...",
    tray_exit: "❌ Salir",
    tray_tooltip: "Drop Bridge - En línea",
    token_copied: "Token copiado al portapapeles",
    token_regenerated: "Tokens de seguridad regenerados. Se ha revocado el acceso a los dispositivos anteriores.",

    ui_title: "Drop Bridge",
    ui_status_online: "● En línea  -  Listo para recibir",
    ui_host_prefix: "Host:",
    ui_scan_tip: "Escanea con la cámara de tu móvil:",
    ui_footer_hint: "Compatible con iOS Shortcuts y envío web en Android.",
    ui_btn_downloads: "Abrir Descargas",
    ui_btn_token: "Copiar Token",
    ui_btn_browser: "Abrir en Navegador",
    ui_btn_minimize: "Minimizar a la Bandeja",
    ui_btn_regenerate_token: "Regenerar Token",

    notif_file_received_title: "Drop Bridge - Archivo recibido",
    notif_clipboard_title: "Drop Bridge - Portapapeles",
    notif_copied: "Copiado al portapapeles:",
    notif_saved_in: "Guardado en",

    update_offline: "No se pudo comprobar actualizaciones (sin conexión)",
    update_latest_prefix: "Drop Bridge ya está actualizado",
    update_silent_done_fmt: "Drop Bridge se ha actualizado silenciosamente a {}. Se aplicará en el próximo inicio.",

    setup_version: "Versión:",
    setup_online_badge: "En línea",
    setup_connection_with: "Conexión con",
    setup_host_mdns: "Host mDNS:",
    setup_lan_ip: "IP LAN:",
    setup_security: "Seguridad:",
    setup_authenticated: "Autenticado ✓",
    setup_pending: "Pendiente",
    setup_btn_install: "1. Descargar e Instalar Atajo Drop Bridge",
    setup_btn_connect: "2. Vincular y Configurar este PC",
    setup_btn_download_file: "Descargar archivo .shortcut directamente",
    setup_instructions_title: "Instrucciones:",
    setup_step1: "1. Pulsa en el paso 1 para descargar e instalar el Atajo Drop Bridge en tu iPhone.",
    setup_step2: "2. Pulsa en el paso 2 para importar el token de seguridad y vincular este PC automáticamente.",
    setup_step3: "3. ¡Listo! Ya puedes compartir fotos, vídeos o documentos desde el menú Compartir de iOS.",
    setup_tab_ios: "iPhone / iPad",
    setup_tab_android: "Android / Web",
    setup_web_files_title: "Enviar archivos al PC",
    setup_web_drop_hint: "Toca para elegir archivos o arrástralos aquí",
    setup_web_send_files: "Enviar archivos",
    setup_web_sending: "Enviando...",
    setup_web_sent_ok: "Enviado correctamente",
    setup_web_clipboard_title: "Sincronizar portapapeles",
    setup_web_clipboard_placeholder: "Pega texto o un enlace para enviarlo al PC...",
    setup_web_send_text: "Enviar texto",
    setup_web_get_clipboard: "Leer portapapeles del PC",
    setup_web_token_label: "Token de seguridad",
    setup_web_token_placeholder: "Pega el token de Drop Bridge",
    setup_web_auth_required: "Escanea el código QR o introduce el token de seguridad para enviar archivos.",
    setup_web_quickshare_title: "Quick Share en Android (mismo Wi-Fi)",
    setup_web_quickshare_body: "En la misma red Wi-Fi no necesitas esta página. Usa Compartir -> Quick Share en Android mientras Drop Bridge esté abierto. Con Tailscale o VPN, usa el envío web de arriba y guarda esta página en marcadores.",
    setup_web_error_prefix: "Error:",
    setup_web_empty_text: "Escribe o pega algún texto primero.",
    setup_web_no_files: "Selecciona al menos un archivo primero.",
    setup_web_invalid_token: "Token de seguridad no válido. Vuelve a escanear el QR o revisa el token.",
    setup_web_clipboard_disabled: "La sincronización del portapapeles está desactivada en Drop Bridge.",
    setup_web_clipboard_empty: "El portapapeles del PC está vacío.",
    setup_web_clipboard_copied: "Portapapeles del PC cargado.",
    setup_pairing_expired: "Este enlace de vinculación ha caducado o ya se ha usado. Escanea un nuevo código QR desde Drop Bridge.",
    setup_ios_auth_required: "Escanea un nuevo código QR o introduce un token válido en la pestaña Web antes de vincular el Atajo.",
    tray_send_files: "📤 Enviar archivos al móvil...",
    tray_send_quickshare: "📡 Enviar por Quick Share (Android)...",
    tray_clear_shared: "🧹 Vaciar archivos compartidos",
    setup_web_download_title: "Archivos desde el PC",
    setup_web_download_empty: "Aún no hay archivos compartidos desde este PC. Usa 'Enviar archivos al móvil' en la bandeja o inicia con --send.",
    setup_web_download_btn: "Descargar",
    setup_web_refresh_btn: "Actualizar",
    notif_files_shared_fmt: "{} archivo(s) listo(s) para descargar en tu móvil.",
    notif_quickshare_searching: "Buscando dispositivos Android Quick Share cercanos...",
    notif_quickshare_none_found: "No se encontró ningún dispositivo Quick Share cercano. Activa la visibilidad (Todos) en Quick Share en tu móvil, o descarga los archivos desde el portal web.",
    notif_quickshare_sent_fmt: "Enviando {} archivo(s) por Quick Share a {}...",
};

pub const ZH_TRANSLATIONS: Translations = Translations {
    tray_open: "📱 打开 Drop Bridge",
    tray_downloads: "📂 打开下载文件夹",
    tray_copy_token: "📋 复制令牌",
    tray_regenerate_token: "🔄 重新生成令牌",
    tray_browser: "🌐 在浏览器中打开",
    tray_settings: "⚙️ 设置",
    tray_autostart: "开机自启动",
    tray_notifications: "系统通知",
    tray_sound: "接收时播放提示音",
    tray_open_folder: "接收后打开文件夹",
    tray_clipboard: "剪贴板同步",
    tray_quickshare: "Quick Share (Android)",
    tray_auto_update: "自动更新",
    tray_language: "🌐 语言",
    tray_check_updates: "🔄 检查更新...",
    tray_exit: "❌ 退出",
    tray_tooltip: "Drop Bridge - 在线",
    token_copied: "安全令牌已复制到剪贴板",
    token_regenerated: "安全令牌已重新生成，先前已配对的设备访问权限已撤销。",

    ui_title: "Drop Bridge",
    ui_status_online: "● 在线  -  随时准备接收",
    ui_host_prefix: "主机:",
    ui_scan_tip: "使用手机相机扫描:",
    ui_footer_hint: "支持 iOS 快捷指令和 Android / 网页端传输。",
    ui_btn_downloads: "打开下载文件夹",
    ui_btn_token: "复制令牌",
    ui_btn_browser: "在浏览器中打开",
    ui_btn_minimize: "最小化到托盘",
    ui_btn_regenerate_token: "重新生成令牌",

    notif_file_received_title: "Drop Bridge - 已收到文件",
    notif_clipboard_title: "Drop Bridge - 剪贴板",
    notif_copied: "已复制到剪贴板:",
    notif_saved_in: "已保存至",

    update_offline: "无法检查更新（离线）",
    update_latest_prefix: "Drop Bridge 已是最新版本",
    update_silent_done_fmt: "Drop Bridge 已静默更新至 {}。下次启动生效。",

    setup_version: "版本:",
    setup_online_badge: "在线",
    setup_connection_with: "连接至",
    setup_host_mdns: "mDNS 主机:",
    setup_lan_ip: "局域网 IP:",
    setup_security: "安全性:",
    setup_authenticated: "已认证 ✓",
    setup_pending: "待配对",
    setup_btn_install: "1. 下载并安装 Drop Bridge 快捷指令",
    setup_btn_connect: "2. 配对并配置此电脑",
    setup_btn_download_file: "直接下载 .shortcut 文件",
    setup_instructions_title: "使用指南:",
    setup_step1: "1. 轻点步骤 1，在 iPhone 上下载并安装 Drop Bridge 快捷指令。",
    setup_step2: "2. 轻点步骤 2，导入安全令牌并自动与此电脑完成配对。",
    setup_step3: "3. 大功告成！直接通过 iOS 分享面板快速发送照片、视频或各类文件。",
    setup_tab_ios: "iPhone / iPad",
    setup_tab_android: "Android / 网页",
    setup_web_files_title: "发送文件到电脑",
    setup_web_drop_hint: "点击选择文件，或将文件拖放到此处",
    setup_web_send_files: "发送文件",
    setup_web_sending: "正在发送...",
    setup_web_sent_ok: "发送成功",
    setup_web_clipboard_title: "剪贴板同步",
    setup_web_clipboard_placeholder: "粘贴文本或链接以发送到电脑...",
    setup_web_send_text: "发送文本",
    setup_web_get_clipboard: "读取电脑剪贴板",
    setup_web_token_label: "安全令牌",
    setup_web_token_placeholder: "粘贴 Drop Bridge 中的令牌",
    setup_web_auth_required: "请扫描二维码或输入安全令牌以发送文件。",
    setup_web_quickshare_title: "Android 快速分享 (同一 Wi-Fi)",
    setup_web_quickshare_body: "在同一局域网 Wi-Fi 下无需打开此页面。在 Drop Bridge 运行时，直接使用 Android 的 分享 -> Quick Share 即可。若通过 Tailscale 或 VPN 连接，请使用上方的网页上传并将此页面加入书签。",
    setup_web_error_prefix: "错误:",
    setup_web_empty_text: "请先输入文本内容。",
    setup_web_no_files: "请先选择至少一个文件。",
    setup_web_invalid_token: "安全令牌无效。请重新扫描二维码或检查令牌。",
    setup_web_clipboard_disabled: "Drop Bridge 设置中已禁用剪贴板同步。",
    setup_web_clipboard_empty: "电脑剪贴板为空。",
    setup_web_clipboard_copied: "已加载电脑剪贴板。",
    setup_pairing_expired: "此配对链接已过期或已被使用。请从 Drop Bridge 重新扫描新的二维码。",
    setup_ios_auth_required: "请先扫描新的二维码，或在网页标签页中输入有效令牌后再关联快捷指令。",
    tray_send_files: "📤 发送文件到手机...",
    tray_send_quickshare: "📡 通过 Quick Share 发送 (Android)...",
    tray_clear_shared: "🧹 清空共享文件",
    setup_web_download_title: "来自电脑的文件",
    setup_web_download_empty: "此电脑暂未分享文件。请在托盘菜单中选择“发送文件到手机”或使用 --send 参数启动。",
    setup_web_download_btn: "下载",
    setup_web_refresh_btn: "刷新",
    notif_files_shared_fmt: "{} 个文件已准备好在手机上下载。",
    notif_quickshare_searching: "正在搜索附近的 Android Quick Share 设备...",
    notif_quickshare_none_found: "未找到附近的 Quick Share 设备。请在手机上开启 Quick Share 可见性（所有人），或从网页端直接下载。",
    notif_quickshare_sent_fmt: "正在通过 Quick Share 发送 {} 个文件到 {}...",
};

pub const PT_TRANSLATIONS: Translations = Translations {
    tray_open: "📱 Abrir Drop Bridge",
    tray_downloads: "📂 Abrir Downloads",
    tray_copy_token: "📋 Copiar Token",
    tray_regenerate_token: "🔄 Regenerar Token",
    tray_browser: "🌐 Abrir no Navegador",
    tray_settings: "⚙️ Configurações",
    tray_autostart: "Iniciar com o Windows",
    tray_notifications: "Notificações do Sistema",
    tray_sound: "Som ao Receber",
    tray_open_folder: "Abrir Pasta ao Receber",
    tray_clipboard: "Sincronizar Área de Transferência",
    tray_quickshare: "Quick Share (Android)",
    tray_auto_update: "Atualizações Automáticas",
    tray_language: "🌐 Idioma",
    tray_check_updates: "🔄 Verificar Atualizações...",
    tray_exit: "❌ Sair",
    tray_tooltip: "Drop Bridge - Online",
    token_copied: "Token copiado para a área de transferência",
    token_regenerated: "Tokens de segurança regenerados. O acesso dos dispositivos anteriores foi revogado.",

    ui_title: "Drop Bridge",
    ui_status_online: "● Online  -  Pronto para receber",
    ui_host_prefix: "Host:",
    ui_scan_tip: "Escaneie com a câmera do celular:",
    ui_footer_hint: "Compatível com Atalhos iOS e envio web no Android.",
    ui_btn_downloads: "Abrir Downloads",
    ui_btn_token: "Copiar Token",
    ui_btn_browser: "Abrir no Navegador",
    ui_btn_minimize: "Minimizar para a Bandeja",
    ui_btn_regenerate_token: "Regenerar Token",

    notif_file_received_title: "Drop Bridge - Arquivo recebido",
    notif_clipboard_title: "Drop Bridge - Área de Transferência",
    notif_copied: "Copiado para a área de transferência:",
    notif_saved_in: "Salvo em",

    update_offline: "Não foi possível verificar atualizações (offline)",
    update_latest_prefix: "O Drop Bridge está atualizado",
    update_silent_done_fmt: "O Drop Bridge foi atualizado silenciosamente para {}. As alterações serão aplicadas na próxima inicialização.",

    setup_version: "Versão:",
    setup_online_badge: "Online",
    setup_connection_with: "Conexão com",
    setup_host_mdns: "Host mDNS:",
    setup_lan_ip: "IP LAN:",
    setup_security: "Segurança:",
    setup_authenticated: "Autenticado ✓",
    setup_pending: "Pendente",
    setup_btn_install: "1. Baixar e Instalar Atalho Drop Bridge",
    setup_btn_connect: "2. Vincular e Configurar este PC",
    setup_btn_download_file: "Baixar arquivo .shortcut diretamente",
    setup_instructions_title: "Instruções:",
    setup_step1: "1. Toque no passo 1 para baixar e instalar o Atalho Drop Bridge no seu iPhone.",
    setup_step2: "2. Toque no passo 2 para importar o token de segurança e vincular este PC automaticamente.",
    setup_step3: "3. Pronto! Compartilhe fotos, vídeos ou documentos direto pelo menu Compartilhar do iOS.",
    setup_tab_ios: "iPhone / iPad",
    setup_tab_android: "Android / Web",
    setup_web_files_title: "Enviar arquivos para o PC",
    setup_web_drop_hint: "Toque para escolher arquivos ou arraste e solte aqui",
    setup_web_send_files: "Enviar arquivos",
    setup_web_sending: "Enviando...",
    setup_web_sent_ok: "Enviado com sucesso",
    setup_web_clipboard_title: "Sincronizar área de transferência",
    setup_web_clipboard_placeholder: "Cole texto ou um link para enviar ao PC...",
    setup_web_send_text: "Enviar texto",
    setup_web_get_clipboard: "Ler área de transferência do PC",
    setup_web_token_label: "Token de segurança",
    setup_web_token_placeholder: "Cole o token do Drop Bridge",
    setup_web_auth_required: "Escaneie o código QR ou insira o token de segurança para enviar arquivos.",
    setup_web_quickshare_title: "Quick Share no Android (mesmo Wi-Fi)",
    setup_web_quickshare_body: "Na mesma rede Wi-Fi, você não precisa desta página. Use Compartilhar -> Quick Share no Android com o Drop Bridge aberto. Pelo Tailscale ou VPN, use o envio web acima e salve esta página nos favoritos.",
    setup_web_error_prefix: "Erro:",
    setup_web_empty_text: "Digite ou cole algum texto primeiro.",
    setup_web_no_files: "Selecione pelo menos um arquivo primeiro.",
    setup_web_invalid_token: "Token de segurança inválido. Escaneie o QR novamente ou verifique o token.",
    setup_web_clipboard_disabled: "A sincronização da área de transferência está desativada no Drop Bridge.",
    setup_web_clipboard_empty: "A área de transferência do PC está vazia.",
    setup_web_clipboard_copied: "Área de transferência do PC carregada.",
    setup_pairing_expired: "Este link de pareamento expirou ou já foi usado. Escaneie um novo código QR no Drop Bridge.",
    setup_ios_auth_required: "Escaneie um novo código QR ou insira um token válido na aba Web antes de vincular o Atalho.",
    tray_send_files: "📤 Enviar arquivos para o celular...",
    tray_send_quickshare: "📡 Enviar via Quick Share (Android)...",
    tray_clear_shared: "🧹 Limpar arquivos compartilhados",
    setup_web_download_title: "Arquivos do PC",
    setup_web_download_empty: "Nenhum arquivo compartilhado deste PC ainda. Escolha 'Enviar arquivos para o celular' na bandeja ou inicie com --send.",
    setup_web_download_btn: "Baixar",
    setup_web_refresh_btn: "Atualizar",
    notif_files_shared_fmt: "{} arquivo(s) pronto(s) para baixar no seu celular.",
    notif_quickshare_searching: "Procurando dispositivos Android Quick Share próximos...",
    notif_quickshare_none_found: "Nenhum dispositivo Quick Share encontrado por perto. Ative a visibilidade (Todos) no Quick Share do celular ou baixe pelo portal web.",
    notif_quickshare_sent_fmt: "Enviando {} arquivo(s) via Quick Share para {}...",
};

pub const FR_TRANSLATIONS: Translations = Translations {
    tray_open: "📱 Ouvrir Drop Bridge",
    tray_downloads: "📂 Ouvrir les Téléchargements",
    tray_copy_token: "📋 Copier le Jeton",
    tray_regenerate_token: "🔄 Régénérer le Jeton",
    tray_browser: "🌐 Ouvrir dans le Navigateur",
    tray_settings: "⚙️ Paramètres",
    tray_autostart: "Lancer avec Windows",
    tray_notifications: "Notifications Système",
    tray_sound: "Son à la Réception",
    tray_open_folder: "Ouvrir le Dossier à la Réception",
    tray_clipboard: "Synchroniser le Presse-papiers",
    tray_quickshare: "Quick Share (Android)",
    tray_auto_update: "Mises à Jour Automatiques",
    tray_language: "🌐 Langue",
    tray_check_updates: "🔄 Rechercher des Mises à Jour...",
    tray_exit: "❌ Quitter",
    tray_tooltip: "Drop Bridge - En ligne",
    token_copied: "Jeton de sécurité copié dans le presse-papiers",
    token_regenerated: "Jetons de sécurité régénérés. L'accès des appareils précédents a été révoqué.",

    ui_title: "Drop Bridge",
    ui_status_online: "● En ligne  -  Prêt à recevoir",
    ui_host_prefix: "Hôte :",
    ui_scan_tip: "Scannez avec la caméra du téléphone :",
    ui_footer_hint: "Compatible raccourcis iOS et envoi web Android.",
    ui_btn_downloads: "Ouvrir les Téléchargements",
    ui_btn_token: "Copier le Jeton",
    ui_btn_browser: "Ouvrir dans le Navigateur",
    ui_btn_minimize: "Réduire dans la Barre des Tâches",
    ui_btn_regenerate_token: "Régénérer le Jeton",

    notif_file_received_title: "Drop Bridge - Fichier reçu",
    notif_clipboard_title: "Drop Bridge - Presse-papiers",
    notif_copied: "Copié dans le presse-papiers :",
    notif_saved_in: "Enregistré dans",

    update_offline: "Impossible de vérifier les mises à jour (hors ligne)",
    update_latest_prefix: "Drop Bridge est à jour",
    update_silent_done_fmt: "Drop Bridge a été mis à jour silencieusement vers {}. Appliqué au prochain démarrage.",

    setup_version: "Version :",
    setup_online_badge: "En ligne",
    setup_connection_with: "Connexion avec",
    setup_host_mdns: "Hôte mDNS :",
    setup_lan_ip: "IP LAN :",
    setup_security: "Sécurité :",
    setup_authenticated: "Authentifié ✓",
    setup_pending: "En attente",
    setup_btn_install: "1. Télécharger et Installer le Raccourci Drop Bridge",
    setup_btn_connect: "2. Associer et Configurer ce PC",
    setup_btn_download_file: "Télécharger directement le fichier .shortcut",
    setup_instructions_title: "Instructions :",
    setup_step1: "1. Touchez l'étape 1 pour télécharger et installer le raccourci Drop Bridge sur votre iPhone.",
    setup_step2: "2. Touchez l'étape 2 pour importer le jeton de sécurité et associer ce PC automatiquement.",
    setup_step3: "3. Prêt ! Partagez vos photos, vidéos ou documents directement depuis le menu Partager d'iOS.",
    setup_tab_ios: "iPhone / iPad",
    setup_tab_android: "Android / Web",
    setup_web_files_title: "Envoyer des fichiers au PC",
    setup_web_drop_hint: "Touchez pour choisir des fichiers ou déposez-les ici",
    setup_web_send_files: "Envoyer les fichiers",
    setup_web_sending: "Envoi en cours...",
    setup_web_sent_ok: "Envoi réussi",
    setup_web_clipboard_title: "Synchronisation du presse-papiers",
    setup_web_clipboard_placeholder: "Collez du texte ou un lien à envoyer vers le PC...",
    setup_web_send_text: "Envoyer le texte",
    setup_web_get_clipboard: "Lire le presse-papiers du PC",
    setup_web_token_label: "Jeton de sécurité",
    setup_web_token_placeholder: "Collez le jeton depuis Drop Bridge",
    setup_web_auth_required: "Scannez le QR code ou saisissez le jeton de sécurité pour envoyer des fichiers.",
    setup_web_quickshare_title: "Android Quick Share (même Wi-Fi)",
    setup_web_quickshare_body: "Sur le même Wi-Fi, cette page est inutile. Utilisez directement Partager -> Quick Share sur Android pendant que Drop Bridge est ouvert. Via Tailscale ou VPN, utilisez l'envoi web ci-dessus et ajoutez cette page aux favoris.",
    setup_web_error_prefix: "Erreur :",
    setup_web_empty_text: "Saisissez d'abord du texte.",
    setup_web_no_files: "Sélectionnez d'abord au moins un fichier.",
    setup_web_invalid_token: "Jeton de sécurité invalide. Scannez à nouveau le QR code ou vérifiez le jeton.",
    setup_web_clipboard_disabled: "La synchronisation du presse-papiers est désactivée dans Drop Bridge.",
    setup_web_clipboard_empty: "Le presse-papiers du PC est vide.",
    setup_web_clipboard_copied: "Presse-papiers du PC chargé.",
    setup_pairing_expired: "Ce lien d'association a expiré ou a déjà été utilisé. Scannez un nouveau QR code depuis Drop Bridge.",
    setup_ios_auth_required: "Scannez un nouveau QR code ou saisissez un jeton valide dans l'onglet Web avant d'associer le Raccourci.",
    tray_send_files: "📤 Envoyer des fichiers au téléphone...",
    tray_send_quickshare: "📡 Envoyer via Quick Share (Android)...",
    tray_clear_shared: "🧹 Vider les fichiers partagés",
    setup_web_download_title: "Fichiers depuis le PC",
    setup_web_download_empty: "Aucun fichier partagé depuis ce PC. Choisissez 'Envoyer des fichiers au téléphone' dans la barre ou lancez avec --send.",
    setup_web_download_btn: "Télécharger",
    setup_web_refresh_btn: "Actualiser",
    notif_files_shared_fmt: "{} fichier(s) prêt(s) à télécharger sur votre téléphone.",
    notif_quickshare_searching: "Recherche d'appareils Android Quick Share à proximité...",
    notif_quickshare_none_found: "Aucun appareil Quick Share trouvé à proximité. Activez la visibilité (Tout le monde) sur votre téléphone, ou téléchargez depuis le portail web.",
    notif_quickshare_sent_fmt: "Envoi de {} fichier(s) via Quick Share vers {}...",
};

pub const DE_TRANSLATIONS: Translations = Translations {
    tray_open: "📱 Drop Bridge öffnen",
    tray_downloads: "📂 Downloads öffnen",
    tray_copy_token: "📋 Token kopieren",
    tray_regenerate_token: "🔄 Token neu generieren",
    tray_browser: "🌐 Im Browser öffnen",
    tray_settings: "⚙️ Einstellungen",
    tray_autostart: "Mit Windows starten",
    tray_notifications: "Systembenachrichtigungen",
    tray_sound: "Ton beim Empfangen",
    tray_open_folder: "Ordner beim Empfangen öffnen",
    tray_clipboard: "Zwischenablage synchronisieren",
    tray_quickshare: "Quick Share (Android)",
    tray_auto_update: "Automatische Updates",
    tray_language: "🌐 Sprache",
    tray_check_updates: "🔄 Nach Updates suchen...",
    tray_exit: "❌ Beenden",
    tray_tooltip: "Drop Bridge - Online",
    token_copied: "Token in die Zwischenablage kopiert",
    token_regenerated: "Sicherheitstokens neu generiert. Zuvor gekoppelte Geräte wurden widerrufen.",

    ui_title: "Drop Bridge",
    ui_status_online: "● Online  -  Bereit zum Empfangen",
    ui_host_prefix: "Host:",
    ui_scan_tip: "Mit der Handykamera scannen:",
    ui_footer_hint: "Für iOS-Kurzbefehl und Android / Web-Upload.",
    ui_btn_downloads: "Downloads öffnen",
    ui_btn_token: "Token kopieren",
    ui_btn_browser: "Im Browser öffnen",
    ui_btn_minimize: "In den Infobereich minimieren",
    ui_btn_regenerate_token: "Token neu generieren",

    notif_file_received_title: "Drop Bridge - Datei empfangen",
    notif_clipboard_title: "Drop Bridge - Zwischenablage",
    notif_copied: "In Zwischenablage kopiert:",
    notif_saved_in: "Gespeichert in",

    update_offline: "Updates konnten nicht geprüft werden (offline)",
    update_latest_prefix: "Drop Bridge ist auf dem neuesten Stand",
    update_silent_done_fmt: "Drop Bridge wurde im Hintergrund auf {} aktualisiert. Wird beim nächsten Start wirksam.",

    setup_version: "Version:",
    setup_online_badge: "Online",
    setup_connection_with: "Verbindung mit",
    setup_host_mdns: "mDNS Host:",
    setup_lan_ip: "LAN IP:",
    setup_security: "Sicherheit:",
    setup_authenticated: "Authentifiziert ✓",
    setup_pending: "Ausstehend",
    setup_btn_install: "1. Drop Bridge Kurzbefehl herunterladen & installieren",
    setup_btn_connect: "2. Diesen PC koppeln & konfigurieren",
    setup_btn_download_file: ".shortcut-Datei direkt herunterladen",
    setup_instructions_title: "Anleitung:",
    setup_step1: "1. Tippe auf Schritt 1, um den Drop Bridge Kurzbefehl auf deinem iPhone zu installieren.",
    setup_step2: "2. Tippe auf Schritt 2, um den Token zu importieren und diesen PC automatisch zu koppeln.",
    setup_step3: "3. Fertig! Teile Fotos, Videos oder Dokumente direkt über das iOS-Teilen-Menü.",
    setup_tab_ios: "iPhone / iPad",
    setup_tab_android: "Android / Web",
    setup_web_files_title: "Dateien an PC senden",
    setup_web_drop_hint: "Tippen zum Auswählen oder Dateien hierher ziehen",
    setup_web_send_files: "Dateien senden",
    setup_web_sending: "Wird gesendet...",
    setup_web_sent_ok: "Erfolgreich gesendet",
    setup_web_clipboard_title: "Zwischenablage synchronisieren",
    setup_web_clipboard_placeholder: "Text oder Link für den PC einfügen...",
    setup_web_send_text: "Text senden",
    setup_web_get_clipboard: "PC-Zwischenablage lesen",
    setup_web_token_label: "Sicherheitstoken",
    setup_web_token_placeholder: "Token aus Drop Bridge einfügen",
    setup_web_auth_required: "QR-Code scannen oder Sicherheitstoken eingeben, um Dateien zu senden.",
    setup_web_quickshare_title: "Android Quick Share (gleiches WLAN)",
    setup_web_quickshare_body: "Im lokalen WLAN wird diese Seite nicht benötigt. Nutze direkt Teilen -> Quick Share auf Android, während Drop Bridge läuft. Über Tailscale oder VPN nutze den Web-Upload oben und setze ein Lesezeichen.",
    setup_web_error_prefix: "Fehler:",
    setup_web_empty_text: "Bitte zuerst Text eingeben.",
    setup_web_no_files: "Bitte zuerst mindestens eine Datei auswählen.",
    setup_web_invalid_token: "Ungültiger Sicherheitstoken. QR-Code erneut scannen oder Token prüfen.",
    setup_web_clipboard_disabled: "Zwischenablage-Synchronisierung ist in Drop Bridge deaktiviert.",
    setup_web_clipboard_empty: "Die PC-Zwischenablage ist leer.",
    setup_web_clipboard_copied: "PC-Zwischenablage geladen.",
    setup_pairing_expired: "Dieser Kopplungslink ist abgelaufen oder wurde bereits verwendet. Scannen Sie einen neuen QR-Code in Drop Bridge.",
    setup_ios_auth_required: "Scannen Sie einen neuen QR-Code oder geben Sie im Web-Tab einen gültigen Token ein, bevor Sie den Kurzbefehl verknüpfen.",
    tray_send_files: "📤 Dateien ans Handy senden...",
    tray_send_quickshare: "📡 Per Quick Share senden (Android)...",
    tray_clear_shared: "🧹 Geteilte Dateien leeren",
    setup_web_download_title: "Dateien vom PC",
    setup_web_download_empty: "Noch keine Dateien von diesem PC geteilt. Wähle 'Dateien ans Handy senden' im Tray-Menü oder starte mit --send.",
    setup_web_download_btn: "Herunterladen",
    setup_web_refresh_btn: "Aktualisieren",
    notif_files_shared_fmt: "{} Datei(en) zum Download auf dem Handy bereit.",
    notif_quickshare_searching: "Suche nach Android Quick Share-Geräten in der Nähe...",
    notif_quickshare_none_found: "Kein Quick Share-Gerät in der Nähe gefunden. Aktiviere die Sichtbarkeit (Alle) auf deinem Handy oder lade die Dateien über das Webportal herunter.",
    notif_quickshare_sent_fmt: "Sende {} Datei(en) per Quick Share an {}...",
};

pub const IT_TRANSLATIONS: Translations = Translations {
    tray_open: "📱 Apri Drop Bridge",
    tray_downloads: "📂 Apri Download",
    tray_copy_token: "📋 Copia Token",
    tray_regenerate_token: "🔄 Rigenera Token",
    tray_browser: "🌐 Apri nel Browser",
    tray_settings: "⚙️ Impostazioni",
    tray_autostart: "Avvia con Windows",
    tray_notifications: "Notifiche di Sistema",
    tray_sound: "Suono alla Ricezione",
    tray_open_folder: "Apri Cartella alla Ricezione",
    tray_clipboard: "Sincronizza Appunti",
    tray_quickshare: "Quick Share (Android)",
    tray_auto_update: "Aggiornamenti Automatici",
    tray_language: "🌐 Lingua",
    tray_check_updates: "🔄 Controlla Aggiornamenti...",
    tray_exit: "❌ Esci",
    tray_tooltip: "Drop Bridge - Online",
    token_copied: "Token copiato negli appunti",
    token_regenerated: "Token di sicurezza rigenerati. I dispositivi associati in precedenza sono stati revocati.",

    ui_title: "Drop Bridge",
    ui_status_online: "● Online  -  Pronto a ricevere",
    ui_host_prefix: "Host:",
    ui_scan_tip: "Scansiona con la fotocamera del telefono:",
    ui_footer_hint: "Compatibile con Comandi iOS e invio web Android.",
    ui_btn_downloads: "Apri Download",
    ui_btn_token: "Copia Token",
    ui_btn_browser: "Apri nel Browser",
    ui_btn_minimize: "Riduci nella Barra delle Applicazioni",
    ui_btn_regenerate_token: "Rigenera Token",

    notif_file_received_title: "Drop Bridge - File ricevuto",
    notif_clipboard_title: "Drop Bridge - Appunti",
    notif_copied: "Copiato negli appunti:",
    notif_saved_in: "Salvato in",

    update_offline: "Impossibile controllare gli aggiornamenti (non in linea)",
    update_latest_prefix: "Drop Bridge è aggiornato",
    update_silent_done_fmt: "Drop Bridge è stato aggiornato in background a {}. Sarà effettivo al prossimo avvio.",

    setup_version: "Versione:",
    setup_online_badge: "Online",
    setup_connection_with: "Connessione con",
    setup_host_mdns: "Host mDNS:",
    setup_lan_ip: "IP LAN:",
    setup_security: "Sicurezza:",
    setup_authenticated: "Autenticato ✓",
    setup_pending: "In attesa",
    setup_btn_install: "1. Scarica e Installa il Comando Drop Bridge",
    setup_btn_connect: "2. Collega e Configura questo PC",
    setup_btn_download_file: "Scarica direttamente il file .shortcut",
    setup_instructions_title: "Istruzioni:",
    setup_step1: "1. Tocca il passaggio 1 per scaricare e installare il comando Drop Bridge sul tuo iPhone.",
    setup_step2: "2. Tocca il passaggio 2 per importare il token di sicurezza e collegare questo PC automaticamente.",
    setup_step3: "3. Fatto! Condividi foto, video o documenti direttamente dal menu di condivisione di iOS.",
    setup_tab_ios: "iPhone / iPad",
    setup_tab_android: "Android / Web",
    setup_web_files_title: "Invia file al PC",
    setup_web_drop_hint: "Tocca per scegliere i file o trascinali qui",
    setup_web_send_files: "Invia file",
    setup_web_sending: "Invio in corso...",
    setup_web_sent_ok: "Inviato correttamente",
    setup_web_clipboard_title: "Sincronizza appunti",
    setup_web_clipboard_placeholder: "Incolla testo o un link da inviare al PC...",
    setup_web_send_text: "Invia testo",
    setup_web_get_clipboard: "Leggi appunti del PC",
    setup_web_token_label: "Token di sicurezza",
    setup_web_token_placeholder: "Incolla il token da Drop Bridge",
    setup_web_auth_required: "Scansiona il codice QR o inserisci il token di sicurezza per inviare file.",
    setup_web_quickshare_title: "Android Quick Share (stesso Wi-Fi)",
    setup_web_quickshare_body: "Sulla stessa rete Wi-Fi questa pagina non serve. Usa direttamente Condividi -> Quick Share su Android mentre Drop Bridge è aperto. Su Tailscale o VPN usa il caricamento web qui sopra e salva la pagina nei preferiti.",
    setup_web_error_prefix: "Errore:",
    setup_web_empty_text: "Inserisci prima del testo.",
    setup_web_no_files: "Seleziona prima almeno un file.",
    setup_web_invalid_token: "Token di sicurezza non valido. Scansiona di nuovo il QR o controlla il token.",
    setup_web_clipboard_disabled: "La sincronizzazione degli appunti è disattivata in Drop Bridge.",
    setup_web_clipboard_empty: "Gli appunti del PC sono vuoti.",
    setup_web_clipboard_copied: "Appunti del PC caricati.",
    setup_pairing_expired: "Questo link di associazione è scaduto o è già stato utilizzato. Scansiona un nuovo codice QR da Drop Bridge.",
    setup_ios_auth_required: "Scansiona un nuovo codice QR o inserisci un token valido nella scheda Web prima di collegare il Comando.",
    tray_send_files: "📤 Invia file al telefono...",
    tray_send_quickshare: "📡 Invia tramite Quick Share (Android)...",
    tray_clear_shared: "🧹 Svuota file condivisi",
    setup_web_download_title: "File dal PC",
    setup_web_download_empty: "Nessun file condiviso da questo PC. Scegli 'Invia file al telefono' nel menu della barra o avvia con --send.",
    setup_web_download_btn: "Scarica",
    setup_web_refresh_btn: "Aggiorna",
    notif_files_shared_fmt: "{} file pronto/i per il download sul telefono.",
    notif_quickshare_searching: "Ricerca di dispositivi Android Quick Share nelle vicinanze...",
    notif_quickshare_none_found: "Nessun dispositivo Quick Share trovato nelle vicinanze. Attiva la visibilità (Tutti) su Quick Share dal telefono oppure scarica dal portale web.",
    notif_quickshare_sent_fmt: "Invio di {} file tramite Quick Share a {}...",
};

pub const JA_TRANSLATIONS: Translations = Translations {
    tray_open: "📱 Drop Bridge を開く",
    tray_downloads: "📂 ダウンロードを開く",
    tray_copy_token: "📋 トークンをコピー",
    tray_regenerate_token: "🔄 トークンを再生成",
    tray_browser: "🌐 ブラウザで開く",
    tray_settings: "⚙️ 設定",
    tray_autostart: "Windows 起動時に実行",
    tray_notifications: "システム通知",
    tray_sound: "受信時にサウンド再生",
    tray_open_folder: "受信時にフォルダを開く",
    tray_clipboard: "クリップボード同期",
    tray_quickshare: "Quick Share (Android)",
    tray_auto_update: "自動アップデート",
    tray_language: "🌐 言語",
    tray_check_updates: "🔄 アップデートを確認...",
    tray_exit: "❌ 終了",
    tray_tooltip: "Drop Bridge - オンライン",
    token_copied: "トークンをクリップボードにコピーしました",
    token_regenerated: "セキュリティトークンを再生成しました。以前ペアリングされたデバイスは失効しました。",

    ui_title: "Drop Bridge",
    ui_status_online: "● オンライン  -  受信待機中",
    ui_host_prefix: "ホスト:",
    ui_scan_tip: "スマホのカメラでスキャン:",
    ui_footer_hint: "iOSショートカットとAndroid / Web送信に対応。",
    ui_btn_downloads: "ダウンロードを開く",
    ui_btn_token: "トークンをコピー",
    ui_btn_browser: "ブラウザで開く",
    ui_btn_minimize: "トレイに最小化",
    ui_btn_regenerate_token: "トークンを再生成",

    notif_file_received_title: "Drop Bridge - ファイルを受信しました",
    notif_clipboard_title: "Drop Bridge - クリップボード",
    notif_copied: "クリップボードにコピー:",
    notif_saved_in: "保存先:",

    update_offline: "アップデートを確認できませんでした（オフライン）",
    update_latest_prefix: "Drop Bridge は最新バージョンです",
    update_silent_done_fmt: "Drop Bridge は {} に自動更新されました。次回起動時に反映されます。",

    setup_version: "バージョン:",
    setup_online_badge: "オンライン",
    setup_connection_with: "接続先:",
    setup_host_mdns: "mDNS ホスト:",
    setup_lan_ip: "LAN IP:",
    setup_security: "セキュリティ:",
    setup_authenticated: "認証済み ✓",
    setup_pending: "保留中",
    setup_btn_install: "1. Drop Bridge ショートカットをダウンロード＆インストール",
    setup_btn_connect: "2. このPCと連携・設定する",
    setup_btn_download_file: ".shortcut ファイルを直接ダウンロード",
    setup_instructions_title: "使用手順:",
    setup_step1: "1. ステップ1をタップして、iPhoneにDrop Bridgeショートカットをダウンロード＆インストールします。",
    setup_step2: "2. ステップ2をタップして、セキュリティトークンをインポートし、このPCと自動的に連携します。",
    setup_step3: "3. 完了！iOSの共有シートから写真、動画、書類を直接Windows PCへ送信できます。",
    setup_tab_ios: "iPhone / iPad",
    setup_tab_android: "Android / Web",
    setup_web_files_title: "PCへファイルを送信",
    setup_web_drop_hint: "タップしてファイルを選択、またはここにドラッグ＆ドロップ",
    setup_web_send_files: "ファイルを送信",
    setup_web_sending: "送信中...",
    setup_web_sent_ok: "送信完了",
    setup_web_clipboard_title: "クリップボード同期",
    setup_web_clipboard_placeholder: "PCへ送信するテキストやリンクを貼り付け...",
    setup_web_send_text: "テキストを送信",
    setup_web_get_clipboard: "PCのクリップボードを取得",
    setup_web_token_label: "セキュリティトークン",
    setup_web_token_placeholder: "Drop Bridgeのトークンを貼り付け",
    setup_web_auth_required: "ファイルを送信するにはQRコードをスキャンするか、トークンを入力してください。",
    setup_web_quickshare_title: "Android Quick Share (同一Wi-Fi)",
    setup_web_quickshare_body: "同じWi-Fi内ではこのページは不要です。Drop Bridgeを起動した状態でAndroidの「共有 -> Quick Share」をそのまま利用できます。TailscaleやVPN経由の場合は上のWebアップロードを使い、このページをブックマークしてください。",
    setup_web_error_prefix: "エラー:",
    setup_web_empty_text: "先にテキストを入力してください。",
    setup_web_no_files: "先に少なくとも1つのファイルを選択してください。",
    setup_web_invalid_token: "トークンが無効です。QRコードを再スキャンするかトークンを確認してください。",
    setup_web_clipboard_disabled: "Drop Bridgeの設定でクリップボード同期が無効になっています。",
    setup_web_clipboard_empty: "PCのクリップボードは空です。",
    setup_web_clipboard_copied: "PCのクリップボードを読み込みました。",
    setup_pairing_expired: "このペアリングリンクは期限切れか、すでに使用されています。Drop Bridge から新しいQRコードをスキャンしてください。",
    setup_ios_auth_required: "ショートカットを連携する前に、新しいQRコードをスキャンするかWebタブで有効なトークンを入力してください。",
    tray_send_files: "📤 スマホへファイルを送信...",
    tray_send_quickshare: "📡 Quick Share で送信 (Android)...",
    tray_clear_shared: "🧹 共有ファイルをクリア",
    setup_web_download_title: "PCからのファイル",
    setup_web_download_empty: "このPCから共有されたファイルはまだありません。トレイの「スマホへファイルを送信」を選ぶか、--send を指定して起動してください。",
    setup_web_download_btn: "ダウンロード",
    setup_web_refresh_btn: "更新",
    notif_files_shared_fmt: "{} 件のファイルをスマホでダウンロードできます。",
    notif_quickshare_searching: "近くの Android Quick Share デバイスを検索しています...",
    notif_quickshare_none_found: "近くに Quick Share デバイスが見つかりませんでした。スマホで Quick Share の公開設定（全員）を有効にするか、Webポータルからダウンロードしてください。",
    notif_quickshare_sent_fmt: "Quick Share で {} 件のファイルを {} へ送信しています...",
};

pub fn t(lang: Language) -> &'static Translations {
    match lang {
        Language::En => &EN_TRANSLATIONS,
        Language::Es => &ES_TRANSLATIONS,
        Language::Zh => &ZH_TRANSLATIONS,
        Language::Pt => &PT_TRANSLATIONS,
        Language::Fr => &FR_TRANSLATIONS,
        Language::De => &DE_TRANSLATIONS,
        Language::It => &IT_TRANSLATIONS,
        Language::Ja => &JA_TRANSLATIONS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_language_is_en() {
        assert_eq!(Language::default(), Language::En);
    }

    #[test]
    fn test_language_codes_and_display() {
        assert_eq!(Language::En.code(), "en");
        assert_eq!(Language::Es.code(), "es");
        assert_eq!(Language::Zh.code(), "zh");
        assert_eq!(Language::Pt.code(), "pt");
        assert_eq!(Language::Fr.code(), "fr");
        assert_eq!(Language::De.code(), "de");
        assert_eq!(Language::It.code(), "it");
        assert_eq!(Language::Ja.code(), "ja");

        assert_eq!(Language::En.display_name(), "English");
        assert_eq!(Language::Es.display_name(), "Español");
        assert_eq!(Language::Zh.display_name(), "简体中文");
        assert_eq!(Language::Pt.display_name(), "Português");
        assert_eq!(Language::Fr.display_name(), "Français");
        assert_eq!(Language::De.display_name(), "Deutsch");
        assert_eq!(Language::It.display_name(), "Italiano");
        assert_eq!(Language::Ja.display_name(), "日本語");
    }

    #[test]
    fn test_from_code_parsing() {
        assert_eq!(Language::from_code("en"), Language::En);
        assert_eq!(Language::from_code("EN"), Language::En);
        assert_eq!(Language::from_code("es"), Language::Es);
        assert_eq!(Language::from_code("ES"), Language::Es);
        assert_eq!(Language::from_code("es-ES"), Language::Es);
        assert_eq!(Language::from_code("es-MX"), Language::Es);
        assert_eq!(Language::from_code("spanish"), Language::Es);
        assert_eq!(Language::from_code("zh"), Language::Zh);
        assert_eq!(Language::from_code("zh-CN"), Language::Zh);
        assert_eq!(Language::from_code("pt"), Language::Pt);
        assert_eq!(Language::from_code("pt-BR"), Language::Pt);
        assert_eq!(Language::from_code("fr"), Language::Fr);
        assert_eq!(Language::from_code("de"), Language::De);
        assert_eq!(Language::from_code("it"), Language::It);
        assert_eq!(Language::from_code("ja"), Language::Ja);
        assert_eq!(Language::from_code("unknown"), Language::En);
    }

    #[test]
    fn test_translations_coverage() {
        for &lang in Language::ALL {
            let tr = t(lang);
            assert!(!tr.tray_open.is_empty());
            assert!(!tr.tray_regenerate_token.is_empty());
            assert!(!tr.token_regenerated.is_empty());
            assert!(!tr.ui_btn_regenerate_token.is_empty());
            assert!(!tr.ui_title.is_empty());
            assert!(!tr.notif_file_received_title.is_empty());
            assert!(!tr.update_offline.is_empty());
            assert!(!tr.setup_btn_install.is_empty());
            assert!(!tr.setup_btn_connect.is_empty());
            assert!(!tr.setup_step1.is_empty());
            assert!(!tr.setup_step2.is_empty());
            assert!(!tr.setup_step3.is_empty());
            assert!(!tr.setup_tab_ios.is_empty());
            assert!(!tr.setup_tab_android.is_empty());
            assert!(!tr.setup_web_files_title.is_empty());
            assert!(!tr.setup_web_drop_hint.is_empty());
            assert!(!tr.setup_web_send_files.is_empty());
            assert!(!tr.setup_web_sending.is_empty());
            assert!(!tr.setup_web_sent_ok.is_empty());
            assert!(!tr.setup_web_clipboard_title.is_empty());
            assert!(!tr.setup_web_clipboard_placeholder.is_empty());
            assert!(!tr.setup_web_send_text.is_empty());
            assert!(!tr.setup_web_get_clipboard.is_empty());
            assert!(!tr.setup_web_token_label.is_empty());
            assert!(!tr.setup_web_token_placeholder.is_empty());
            assert!(!tr.setup_web_auth_required.is_empty());
            assert!(!tr.setup_web_quickshare_title.is_empty());
            assert!(!tr.setup_web_quickshare_body.is_empty());
            assert!(!tr.setup_web_error_prefix.is_empty());
            assert!(!tr.setup_web_empty_text.is_empty());
            assert!(!tr.setup_web_no_files.is_empty());
            assert!(!tr.setup_web_invalid_token.is_empty());
            assert!(!tr.setup_web_clipboard_disabled.is_empty());
            assert!(!tr.setup_web_clipboard_empty.is_empty());
            assert!(!tr.setup_web_clipboard_copied.is_empty());
            assert!(!tr.setup_pairing_expired.is_empty());
            assert!(!tr.setup_ios_auth_required.is_empty());
            assert!(!tr.tray_send_files.is_empty());
            assert!(!tr.tray_send_quickshare.is_empty());
            assert!(!tr.tray_clear_shared.is_empty());
            assert!(!tr.setup_web_download_title.is_empty());
            assert!(!tr.setup_web_download_empty.is_empty());
            assert!(!tr.setup_web_download_btn.is_empty());
            assert!(!tr.setup_web_refresh_btn.is_empty());
            assert!(!tr.notif_files_shared_fmt.is_empty());
            assert!(!tr.notif_quickshare_searching.is_empty());
            assert!(!tr.notif_quickshare_none_found.is_empty());
            assert!(!tr.notif_quickshare_sent_fmt.is_empty());
        }
    }

    #[test]
    fn test_serde_roundtrip() {
        for &lang in Language::ALL {
            let serialized = serde_json::to_string(&lang).unwrap();
            let deserialized: Language = serde_json::from_str(&serialized).unwrap();
            assert_eq!(deserialized, lang);
        }
    }
}
