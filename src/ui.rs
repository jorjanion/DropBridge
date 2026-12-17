#[cfg(windows)]
pub mod win_ui {
    use crate::auth::PairingManager;
    use crate::autostart::AutostartManager;
    use crate::config::{AppConfig, SharedConfig, read_config, write_config};
    use crate::notification::NotificationManager;
    use crate::qr::QrManager;
    use crate::server::routes_share::ShareStore;
    use crate::tray::TrayCommand;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::atomic::{AtomicPtr, Ordering};
    use std::sync::{Arc, OnceLock};
    use tokio::sync::mpsc::UnboundedSender;
    use tracing::error;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, CreateFontW, CreateSolidBrush,
        DIB_RGB_COLORS, DeleteObject, EndPaint, FW_BOLD, FW_NORMAL, FillRect, InvalidateRect,
        PAINTSTRUCT, SRCCOPY, SelectObject, SetBkMode, SetTextColor, StretchDIBits, TRANSPARENT,
        TextOutW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BS_PUSHBUTTON, CreateIconFromResourceEx, CreateWindowExW, DefWindowProcW, DestroyWindow,
        DispatchMessageW, FindWindowW, GetClientRect, GetDlgItem, GetMessageW, GetSystemMetrics,
        HMENU, ICON_BIG, ICON_SMALL, IDI_APPLICATION, IMAGE_ICON, LR_DEFAULTCOLOR, LoadIconW,
        LoadImageW, MSG, PostMessageW, PostQuitMessage, RegisterClassExW, SM_CXICON, SM_CXSMICON,
        SM_CYICON, SM_CYSMICON, SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL, SendMessageW,
        SetForegroundWindow, SetWindowTextW, ShowWindow, TranslateMessage, WM_APP, WM_CLOSE,
        WM_COMMAND, WM_CREATE, WM_DESTROY, WM_PAINT, WM_SETFONT, WM_SETICON, WNDCLASSEXW,
        WS_CHILD, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_VISIBLE,
    };

    pub const UI_WINDOW_CLASS: &str = "DropBridgeUIWindow";
    pub(crate) const WM_APP_SHOW_WINDOW: u32 = WM_APP + 1;
    const WM_APP_HIDE_WINDOW: u32 = WM_APP + 2;
    const WM_APP_CLOSE_WINDOW: u32 = WM_APP + 3;
    const WM_APP_UPDATE_LANG: u32 = WM_APP + 4;
    const WM_APP_REFRESH_PAINT: u32 = WM_APP + 5;

    static WINDOW_HWND: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

    const BTN_OPEN_DOWNLOADS: usize = 101;
    const BTN_SEND_FILES: usize = 102;
    const BTN_OPEN_BROWSER: usize = 103;
    const BTN_MINIMIZE: usize = 104;
    const BTN_TOGGLE_AUTOSTART: usize = 105;

    struct UiState {
        config: SharedConfig,
        pairing: Arc<PairingManager>,
        shared_files: Arc<ShareStore>,
        cmd_tx: UnboundedSender<TrayCommand>,
        qr_rgba: std::sync::RwLock<Vec<u8>>,
        qr_size: std::sync::RwLock<u32>,
        pairing_url: std::sync::RwLock<String>,
        connection_label: std::sync::RwLock<String>,
    }

    static GLOBAL_STATE: OnceLock<UiState> = OnceLock::new();

    fn detect_connection_label() -> String {
        let endpoints = AppConfig::get_available_endpoints();
        let has_lan = endpoints.iter().any(|e| e.is_lan);
        let has_ts = endpoints.iter().any(|e| e.is_tailscale);
        match (has_lan, has_ts) {
            (true, true) => "Wi-Fi + Tailscale".to_string(),
            (false, true) => "Tailscale".to_string(),
            _ => "Wi-Fi / LAN".to_string(),
        }
    }

    pub fn start_ui_thread(
        config: SharedConfig,
        pairing: Arc<PairingManager>,
        shared_files: Arc<ShareStore>,
        cmd_tx: UnboundedSender<TrayCommand>,
        start_minimized: bool,
    ) {
        std::thread::spawn(move || {
            if let Err(e) = run_ui_window(config, pairing, shared_files, cmd_tx, start_minimized) {
                error!("UI Window error: {}", e);
            }
        });
    }

    pub fn focus_existing_instance() {
        let class_name: Vec<u16> = OsStr::new(UI_WINDOW_CLASS)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let hwnd = FindWindowW(class_name.as_ptr(), std::ptr::null());
            if !hwnd.is_null() {
                PostMessageW(hwnd, WM_APP_SHOW_WINDOW, 0, 0);
            }
        }
    }

    pub fn refresh_pairing_state() {
        if let Some(state) = GLOBAL_STATE.get() {
            let (primary_host, port) = {
                let conf = read_config(&state.config);
                (conf.resolve_primary_host(), conf.port)
            };
            let pair_token = state.pairing.current_token();
            let pairing_url = QrManager::pairing_url(&primary_host, port, &pair_token);

            let conn_label = detect_connection_label();
            *state.connection_label.write().unwrap_or_else(|e| e.into_inner()) = conn_label;

            let current_url = state
                .pairing_url
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            if current_url != pairing_url
                && let Ok(qr_code) = qrcode::QrCode::new(pairing_url.as_bytes())
            {
                let qr_image = qr_code
                    .render::<image::Rgba<u8>>()
                    .max_dimensions(240, 240)
                    .build();
                *state.qr_size.write().unwrap_or_else(|e| e.into_inner()) = qr_image.width();
                *state.qr_rgba.write().unwrap_or_else(|e| e.into_inner()) = qr_image.into_raw();
                *state.pairing_url.write().unwrap_or_else(|e| e.into_inner()) = pairing_url;

                let hwnd = WINDOW_HWND.load(Ordering::SeqCst) as HWND;
                if !hwnd.is_null() {
                    unsafe {
                        PostMessageW(hwnd, WM_APP_REFRESH_PAINT, 0, 0);
                    }
                }
            }
        }
    }

    pub fn show_window() {
        refresh_pairing_state();
        let hwnd = WINDOW_HWND.load(Ordering::SeqCst) as HWND;
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WM_APP_SHOW_WINDOW, 0, 0);
            }
        }
    }

    pub fn repaint() {
        let hwnd = WINDOW_HWND.load(Ordering::SeqCst) as HWND;
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WM_APP_REFRESH_PAINT, 0, 0);
            }
        }
    }

    pub fn update_language() {
        let hwnd = WINDOW_HWND.load(Ordering::SeqCst) as HWND;
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WM_APP_UPDATE_LANG, 0, 0);
            }
        }
    }

    pub fn hide_window() {
        let hwnd = WINDOW_HWND.load(Ordering::SeqCst) as HWND;
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WM_APP_HIDE_WINDOW, 0, 0);
            }
        }
    }

    pub fn close_window() {
        let hwnd = WINDOW_HWND.load(Ordering::SeqCst) as HWND;
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WM_APP_CLOSE_WINDOW, 0, 0);
            }
        }
    }

    unsafe fn apply_language_to_controls(hwnd: HWND) {
        if let Some(state) = GLOBAL_STATE.get() {
            let lang = read_config(&state.config).language;
            let strings = crate::i18n::t(lang);

            let set_btn = |id: usize, text: &str| {
                let h_btn = unsafe { GetDlgItem(hwnd, id as i32) };
                if !h_btn.is_null() {
                    let wide: Vec<u16> = OsStr::new(text)
                        .encode_wide()
                        .chain(std::iter::once(0))
                        .collect();
                    unsafe {
                        SetWindowTextW(h_btn, wide.as_ptr());
                    }
                }
            };

            let autostart_label = if AutostartManager::is_enabled() {
                format!("✓ {}", strings.tray_autostart)
            } else {
                format!("○ {}", strings.tray_autostart)
            };

            set_btn(BTN_OPEN_DOWNLOADS, strings.ui_btn_downloads);
            set_btn(BTN_SEND_FILES, strings.ui_btn_send_files);
            set_btn(BTN_OPEN_BROWSER, strings.ui_btn_browser);
            set_btn(BTN_MINIMIZE, strings.ui_btn_minimize);
            set_btn(BTN_TOGGLE_AUTOSTART, &autostart_label);

            unsafe {
                InvalidateRect(hwnd, std::ptr::null(), 1);
            }
        }
    }

    fn run_ui_window(
        config: SharedConfig,
        pairing: Arc<PairingManager>,
        shared_files: Arc<ShareStore>,
        cmd_tx: UnboundedSender<TrayCommand>,
        start_minimized: bool,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let (local_ip_str, port) = {
            let conf = read_config(&config);
            (conf.resolve_primary_host(), conf.port)
        };
        let pair_token = pairing.current_token();
        let pairing_url = QrManager::pairing_url(&local_ip_str, port, &pair_token);
        let conn_label = detect_connection_label();

        // Generate QR code bitmap
        let qr_code = qrcode::QrCode::new(pairing_url.as_bytes())
            .map_err(|e| format!("QR Generation failed: {}", e))?;
        let qr_image = qr_code
            .render::<image::Rgba<u8>>()
            .max_dimensions(240, 240)
            .build();
        let qr_size = qr_image.width();
        let qr_rgba = qr_image.into_raw();

        let _ = GLOBAL_STATE.set(UiState {
            config,
            pairing,
            shared_files,
            cmd_tx,
            qr_rgba: std::sync::RwLock::new(qr_rgba),
            qr_size: std::sync::RwLock::new(qr_size),
            pairing_url: std::sync::RwLock::new(pairing_url),
            connection_label: std::sync::RwLock::new(conn_label),
        });

        let class_name: Vec<u16> = OsStr::new(UI_WINDOW_CLASS)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let title_with_ver = format!("Drop Bridge v{}", env!("CARGO_PKG_VERSION"));
        let window_title: Vec<u16> = OsStr::new(&title_with_ver)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        unsafe {
            let h_instance =
                windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());

            let bg_brush = CreateSolidBrush(0x00170F); // #0f172a in BGR

            let cx_icon = GetSystemMetrics(SM_CXICON);
            let cy_icon = GetSystemMetrics(SM_CYICON);
            let cx_smicon = GetSystemMetrics(SM_CXSMICON);
            let cy_smicon = GetSystemMetrics(SM_CYSMICON);

            let mut h_icon_big = LoadImageW(
                h_instance,
                1 as *const u16,
                IMAGE_ICON,
                cx_icon,
                cy_icon,
                LR_DEFAULTCOLOR,
            );
            let mut h_icon_small = LoadImageW(
                h_instance,
                1 as *const u16,
                IMAGE_ICON,
                cx_smicon,
                cy_smicon,
                LR_DEFAULTCOLOR,
            );

            // Fallback: load directly from embedded PNG bytes if resource isn't found
            let png_bytes = include_bytes!("../resources/icon.png");
            if h_icon_big.is_null() {
                h_icon_big = CreateIconFromResourceEx(
                    png_bytes.as_ptr() as *mut u8,
                    png_bytes.len() as u32,
                    1,
                    0x00030000,
                    cx_icon,
                    cy_icon,
                    LR_DEFAULTCOLOR,
                );
            }
            if h_icon_small.is_null() {
                h_icon_small = CreateIconFromResourceEx(
                    png_bytes.as_ptr() as *mut u8,
                    png_bytes.len() as u32,
                    1,
                    0x00030000,
                    cx_smicon,
                    cy_smicon,
                    LR_DEFAULTCOLOR,
                );
            }

            let final_icon_big = if !h_icon_big.is_null() {
                h_icon_big
            } else {
                LoadIconW(0 as _, IDI_APPLICATION)
            };
            let final_icon_small = if !h_icon_small.is_null() {
                h_icon_small
            } else {
                final_icon_big
            };

            let wnd_class = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: h_instance,
                hIcon: final_icon_big,
                hCursor: std::ptr::null_mut(),
                hbrBackground: bg_brush,
                lpszMenuName: std::ptr::null(),
                lpszClassName: class_name.as_ptr(),
                hIconSm: final_icon_small,
            };

            RegisterClassExW(&wnd_class);

            // Window size 480 x 665 centered
            let win_w = 480;
            let win_h = 665;
            let screen_w = windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(0);
            let screen_h = windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(1);
            let win_x = (screen_w - win_w) / 2;
            let win_y = (screen_h - win_h) / 2;

            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                window_title.as_ptr(),
                WS_OVERLAPPED | WS_SYSMENU | WS_MINIMIZEBOX,
                win_x,
                win_y,
                win_w,
                win_h,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                h_instance,
                std::ptr::null_mut(),
            );

            if hwnd.is_null() {
                return Err("Failed to create UI window".into());
            }

            // Set big and small window icons explicitly (for Taskbar, Alt-Tab, and Titlebar)
            if !final_icon_big.is_null() {
                SendMessageW(hwnd, WM_SETICON, ICON_BIG as _, final_icon_big as _);
            }
            if !final_icon_small.is_null() {
                SendMessageW(hwnd, WM_SETICON, ICON_SMALL as _, final_icon_small as _);
            }

            // Enable Windows 10/11 Immersive Dark Mode for title bar
            let dark_mode: i32 = 1;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                &dark_mode as *const _ as *const _,
                std::mem::size_of::<i32>() as u32,
            );

            WINDOW_HWND.store(hwnd as *mut _, Ordering::SeqCst);

            // Start initially visible on manual launch, or hidden in tray on --minimized
            if !start_minimized {
                ShowWindow(hwnd, SW_SHOWNORMAL);
            }

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        Ok(())
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe {
            match msg {
                WM_CREATE => {
                    let h_instance = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(
                        std::ptr::null(),
                    );

                    let btn_class: Vec<u16> = OsStr::new("BUTTON")
                        .encode_wide()
                        .chain(std::iter::once(0))
                        .collect();

                    let font = CreateFontW(
                        16,
                        0,
                        0,
                        0,
                        FW_NORMAL as i32,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        OsStr::new("Segoe UI")
                            .encode_wide()
                            .chain(std::iter::once(0))
                            .collect::<Vec<_>>()
                            .as_ptr(),
                    );

                    let lang = GLOBAL_STATE
                        .get()
                        .map(|s| read_config(&s.config).language)
                        .unwrap_or_default();
                    let strings = crate::i18n::t(lang);

                    // Button 1: Open Downloads
                    let txt_dl = OsStr::new(strings.ui_btn_downloads)
                        .encode_wide()
                        .chain(std::iter::once(0))
                        .collect::<Vec<_>>();
                    let btn1 = CreateWindowExW(
                        0,
                        btn_class.as_ptr(),
                        txt_dl.as_ptr(),
                        WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
                        40,
                        470,
                        180,
                        38,
                        hwnd,
                        BTN_OPEN_DOWNLOADS as HMENU,
                        h_instance,
                        std::ptr::null_mut(),
                    );
                    SendMessageW(btn1, WM_SETFONT, font as WPARAM, 1);

                    // Button 2: Send Files to Phone
                    let txt_send = OsStr::new(strings.ui_btn_send_files)
                        .encode_wide()
                        .chain(std::iter::once(0))
                        .collect::<Vec<_>>();
                    let btn2 = CreateWindowExW(
                        0,
                        btn_class.as_ptr(),
                        txt_send.as_ptr(),
                        WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
                        240,
                        470,
                        180,
                        38,
                        hwnd,
                        BTN_SEND_FILES as HMENU,
                        h_instance,
                        std::ptr::null_mut(),
                    );
                    SendMessageW(btn2, WM_SETFONT, font as WPARAM, 1);

                    // Button 3: Open in browser
                    let txt_web = OsStr::new(strings.ui_btn_browser)
                        .encode_wide()
                        .chain(std::iter::once(0))
                        .collect::<Vec<_>>();
                    let btn3 = CreateWindowExW(
                        0,
                        btn_class.as_ptr(),
                        txt_web.as_ptr(),
                        WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
                        40,
                        520,
                        180,
                        38,
                        hwnd,
                        BTN_OPEN_BROWSER as HMENU,
                        h_instance,
                        std::ptr::null_mut(),
                    );
                    SendMessageW(btn3, WM_SETFONT, font as WPARAM, 1);

                    // Button 4: Minimize / Hide to tray
                    let txt_hide = OsStr::new(strings.ui_btn_minimize)
                        .encode_wide()
                        .chain(std::iter::once(0))
                        .collect::<Vec<_>>();
                    let btn4 = CreateWindowExW(
                        0,
                        btn_class.as_ptr(),
                        txt_hide.as_ptr(),
                        WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
                        240,
                        520,
                        180,
                        38,
                        hwnd,
                        BTN_MINIMIZE as HMENU,
                        h_instance,
                        std::ptr::null_mut(),
                    );
                    SendMessageW(btn4, WM_SETFONT, font as WPARAM, 1);

                    // Button 5: Toggle Start with Windows
                    let autostart_label = if AutostartManager::is_enabled() {
                        format!("✓ {}", strings.tray_autostart)
                    } else {
                        format!("○ {}", strings.tray_autostart)
                    };
                    let txt_autostart = OsStr::new(&autostart_label)
                        .encode_wide()
                        .chain(std::iter::once(0))
                        .collect::<Vec<_>>();
                    let btn5 = CreateWindowExW(
                        0,
                        btn_class.as_ptr(),
                        txt_autostart.as_ptr(),
                        WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32,
                        40,
                        570,
                        380,
                        36,
                        hwnd,
                        BTN_TOGGLE_AUTOSTART as HMENU,
                        h_instance,
                        std::ptr::null_mut(),
                    );
                    SendMessageW(btn5, WM_SETFONT, font as WPARAM, 1);

                    0
                }

                WM_COMMAND => {
                    let id = wparam & 0xFFFF;
                    if let Some(state) = GLOBAL_STATE.get() {
                        match id {
                            BTN_OPEN_DOWNLOADS => {
                                let dir = read_config(&state.config).download_dir.clone();
                                NotificationManager::open_directory(&dir);
                            }
                            BTN_SEND_FILES => {
                                let _ = state.cmd_tx.send(TrayCommand::ShareFiles);
                            }
                            BTN_OPEN_BROWSER => {
                                refresh_pairing_state();
                                let url = state
                                    .pairing_url
                                    .read()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .clone();
                                NotificationManager::open_directory(&std::path::PathBuf::from(
                                    &url,
                                ));
                            }
                            BTN_MINIMIZE => {
                                ShowWindow(hwnd, SW_HIDE);
                            }
                            BTN_TOGGLE_AUTOSTART => {
                                let new_state = !AutostartManager::is_enabled();
                                if let Err(e) = AutostartManager::set_enabled(new_state) {
                                    error!("Failed to toggle autostart from UI: {}", e);
                                } else {
                                    {
                                        let mut conf = write_config(&state.config);
                                        conf.autostart = new_state;
                                        let _ = conf.save();
                                    }
                                    apply_language_to_controls(hwnd);
                                }
                            }
                            _ => {}
                        }
                    }
                    0
                }

                WM_PAINT => {
                    let mut ps: PAINTSTRUCT = std::mem::zeroed();
                    let hdc = BeginPaint(hwnd, &mut ps);

                    let mut rect: RECT = std::mem::zeroed();
                    GetClientRect(hwnd, &mut rect);

                    // Fill background: dark slate #0f172a (BGR: 0x002A170F)
                    let bg_brush = CreateSolidBrush(0x002a170f);
                    FillRect(hdc, &rect, bg_brush);
                    DeleteObject(bg_brush as _);

                    SetBkMode(hdc, TRANSPARENT as i32);

                    // Draw Header Title
                    let font_title = CreateFontW(
                        26,
                        0,
                        0,
                        0,
                        FW_BOLD as i32,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        OsStr::new("Segoe UI")
                            .encode_wide()
                            .chain(std::iter::once(0))
                            .collect::<Vec<_>>()
                            .as_ptr(),
                    );
                    let old_font = SelectObject(hdc, font_title as _);

                    let (lang, device_name) = GLOBAL_STATE
                        .get()
                        .map(|s| {
                            let c = read_config(&s.config);
                            (c.language, c.device_name.clone())
                        })
                        .unwrap_or_default();
                    let strings = crate::i18n::t(lang);

                    SetTextColor(hdc, 0x00f8fafc); // White
                    let title_text_str = format!("{} v{}", strings.ui_title, env!("CARGO_PKG_VERSION"));
                    let title_text = OsStr::new(&title_text_str)
                        .encode_wide()
                        .collect::<Vec<_>>();
                    TextOutW(hdc, 40, 24, title_text.as_ptr(), title_text.len() as i32);

                    // Draw Status & Device Name
                    let font_sub = CreateFontW(
                        15,
                        0,
                        0,
                        0,
                        FW_NORMAL as i32,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        OsStr::new("Segoe UI")
                            .encode_wide()
                            .chain(std::iter::once(0))
                            .collect::<Vec<_>>()
                            .as_ptr(),
                    );
                    SelectObject(hdc, font_sub as _);

                    SetTextColor(hdc, 0x0081b910); // Emerald Green in BGR
                    let status_line = format!("{}  ·  {}", strings.ui_status_online, device_name);
                    let status_text = OsStr::new(&status_line)
                        .encode_wide()
                        .collect::<Vec<_>>();
                    TextOutW(hdc, 40, 60, status_text.as_ptr(), status_text.len() as i32);

                    if let Some(state) = GLOBAL_STATE.get() {
                        let conn_label = state
                            .connection_label
                            .read()
                            .unwrap_or_else(|e| e.into_inner())
                            .clone();
                        let qr_rgba = state
                            .qr_rgba
                            .read()
                            .unwrap_or_else(|e| e.into_inner())
                            .clone();
                        let qr_size = *state.qr_size.read().unwrap_or_else(|e| e.into_inner());

                        SetTextColor(hdc, 0x00b8a394); // Muted grey in BGR (#94a3b8)
                        let info_wide = OsStr::new(&conn_label).encode_wide().collect::<Vec<_>>();
                        TextOutW(hdc, 40, 84, info_wide.as_ptr(), info_wide.len() as i32);

                        let scan_tip = OsStr::new(strings.ui_scan_tip)
                            .encode_wide()
                            .collect::<Vec<_>>();
                        SetTextColor(hdc, 0x00f8fafc);
                        TextOutW(hdc, 40, 120, scan_tip.as_ptr(), scan_tip.len() as i32);

                        // Draw White background container for QR code
                        let qr_x = (rect.right - 240) / 2;
                        let qr_y = 155;
                        let qr_rect = RECT {
                            left: qr_x - 12,
                            top: qr_y - 12,
                            right: qr_x + 240 + 12,
                            bottom: qr_y + 240 + 12,
                        };
                        let white_brush = CreateSolidBrush(0x00ffffff);
                        FillRect(hdc, &qr_rect, white_brush);
                        DeleteObject(white_brush as _);

                        // Render QR Code onto HDC using StretchDIBits
                        // Convert RGBA to 32-bit BGRA for Win32 GDI
                        let mut bgra = Vec::with_capacity(qr_rgba.len());
                        for chunk in qr_rgba.chunks(4) {
                            bgra.push(chunk[2]); // B
                            bgra.push(chunk[1]); // G
                            bgra.push(chunk[0]); // R
                            bgra.push(chunk[3]); // A
                        }

                        let mut bmi: BITMAPINFO = std::mem::zeroed();
                        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                        bmi.bmiHeader.biWidth = qr_size as i32;
                        bmi.bmiHeader.biHeight = -(qr_size as i32); // Negative for top-down DIB
                        bmi.bmiHeader.biPlanes = 1;
                        bmi.bmiHeader.biBitCount = 32;
                        bmi.bmiHeader.biCompression = BI_RGB;

                        StretchDIBits(
                            hdc,
                            qr_x,
                            qr_y,
                            240,
                            240,
                            0,
                            0,
                            qr_size as i32,
                            qr_size as i32,
                            bgra.as_ptr() as _,
                            &bmi,
                            DIB_RGB_COLORS,
                            SRCCOPY,
                        );
                    }

                    // Shared files status or version badge directly under QR code container
                    let shared_count = GLOBAL_STATE
                        .get()
                        .map(|s| s.shared_files.list_files().len())
                        .unwrap_or(0);
                    let badge_text = if shared_count > 0 {
                        strings
                            .notif_files_shared_fmt
                            .replacen("{}", &shared_count.to_string(), 1)
                    } else {
                        format!("v{}", env!("CARGO_PKG_VERSION"))
                    };
                    let badge_wide = OsStr::new(&badge_text).encode_wide().collect::<Vec<_>>();
                    SetTextColor(hdc, 0x0081b910); // Emerald Green
                    let badge_x = if shared_count > 0 { 40 } else { (rect.right - 40) / 2 };
                    TextOutW(hdc, badge_x, 415, badge_wide.as_ptr(), badge_wide.len() as i32);

                    // Instructions footer
                    let hint = OsStr::new(strings.ui_footer_hint)
                        .encode_wide()
                        .collect::<Vec<_>>();
                    SetTextColor(hdc, 0x00b8a394);
                    TextOutW(hdc, 40, 436, hint.as_ptr(), hint.len() as i32);

                    SelectObject(hdc, old_font);
                    DeleteObject(font_title as _);
                    DeleteObject(font_sub as _);

                    EndPaint(hwnd, &ps);
                    0
                }

                WM_APP_SHOW_WINDOW => {
                    apply_language_to_controls(hwnd);
                    ShowWindow(hwnd, SW_SHOW);
                    ShowWindow(hwnd, SW_RESTORE);
                    SetForegroundWindow(hwnd);
                    0
                }

                WM_APP_HIDE_WINDOW => {
                    ShowWindow(hwnd, SW_HIDE);
                    0
                }

                WM_APP_CLOSE_WINDOW => {
                    DestroyWindow(hwnd);
                    0
                }

                WM_APP_UPDATE_LANG => {
                    apply_language_to_controls(hwnd);
                    0
                }

                WM_APP_REFRESH_PAINT => {
                    InvalidateRect(hwnd, std::ptr::null(), 1);
                    0
                }

                WM_CLOSE => {
                    // Intercept closing: hide to system tray instead of exiting!
                    ShowWindow(hwnd, SW_HIDE);
                    0
                }

                WM_DESTROY => {
                    WINDOW_HWND.store(std::ptr::null_mut(), Ordering::SeqCst);
                    PostQuitMessage(0);
                    0
                }

                _ => DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub mod win_ui {
    use crate::auth::PairingManager;
    use crate::autostart::AutostartManager;
    use crate::config::{AppConfig, SharedConfig, read_config, write_config};
    use crate::notification::NotificationManager;
    use crate::qr::QrManager;
    use crate::server::routes_share::ShareStore;
    use crate::tray::TrayCommand;
    use gtk::gdk_pixbuf::PixbufLoader;
    use gtk::gdk_pixbuf::prelude::*;
    use gtk::prelude::*;
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, OnceLock};
    use tokio::sync::mpsc::UnboundedSender;
    use tracing::error;

    static CONFIG_STATE: OnceLock<SharedConfig> = OnceLock::new();
    static PAIRING_STATE: OnceLock<Arc<PairingManager>> = OnceLock::new();
    static SHARED_FILES_STATE: OnceLock<Arc<ShareStore>> = OnceLock::new();
    static CMD_TX_STATE: OnceLock<UnboundedSender<TrayCommand>> = OnceLock::new();
    static START_MINIMIZED: AtomicBool = AtomicBool::new(false);

    const LINUX_CSS: &str = r#"
        window.dropbridge-window {
            background-color: #0f172a;
        }
        .dropbridge-title {
            color: #f8fafc;
            font-size: 20px;
            font-weight: 700;
        }
        .dropbridge-status {
            color: #10b981;
            font-size: 13px;
            font-weight: 600;
        }
        .dropbridge-muted {
            color: #94a3b8;
            font-size: 12px;
        }
        .dropbridge-tip {
            color: #f8fafc;
            font-size: 13px;
        }
        .dropbridge-qr-box {
            background-color: #ffffff;
            border-radius: 8px;
            padding: 12px;
        }
        .dropbridge-url {
            color: #94a3b8;
            font-size: 11px;
        }
        button.dropbridge-btn {
            background-image: none;
            background-color: #1e293b;
            color: #f8fafc;
            border: 1px solid #334155;
            border-radius: 6px;
            padding: 8px 12px;
            font-size: 12px;
            font-weight: 600;
        }
        button.dropbridge-btn:hover {
            background-color: #334155;
        }
    "#;

    struct LinuxUiWidgets {
        window: gtk::Window,
        title_label: gtk::Label,
        status_label: gtk::Label,
        host_label: gtk::Label,
        scan_tip_label: gtk::Label,
        qr_image: gtk::Image,
        url_label: gtk::Label,
        footer_label: gtk::Label,
        btn_downloads: gtk::Button,
        btn_send_files: gtk::Button,
        btn_browser: gtk::Button,
        btn_minimize: gtk::Button,
        btn_autostart: gtk::Button,
        last_pairing_url: String,
    }

    thread_local! {
        static GTK_UI: RefCell<Option<LinuxUiWidgets>> = const { RefCell::new(None) };
    }

    fn run_on_gtk_thread<F: FnOnce() + Send + 'static>(f: F) {
        if !gtk::is_initialized() {
            return;
        }
        if gtk::is_initialized_main_thread() {
            f();
        } else {
            let mut task = Some(f);
            gtk::glib::idle_add(move || {
                if let Some(func) = task.take() {
                    func();
                }
                gtk::glib::ControlFlow::Break
            });
        }
    }

    fn build_linux_ui() -> LinuxUiWidgets {
        let provider = gtk::CssProvider::new();
        if let Err(e) = provider.load_from_data(LINUX_CSS.as_bytes()) {
            error!("Failed to load GTK CSS: {}", e);
        } else if let Some(screen) = gtk::gdk::Screen::default() {
            gtk::StyleContext::add_provider_for_screen(
                &screen,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }

        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_title("Drop Bridge");
        window.set_default_size(420, 605);
        window.set_resizable(false);
        window.set_position(gtk::WindowPosition::Center);
        window.style_context().add_class("dropbridge-window");

        // Hide to tray instead of destroying the window when closed
        window.connect_delete_event(|win, _| {
            win.hide();
            gtk::glib::Propagation::Stop
        });

        let root = gtk::Box::new(gtk::Orientation::Vertical, 10);
        root.set_margin_top(24);
        root.set_margin_bottom(20);
        root.set_margin_start(28);
        root.set_margin_end(28);

        let title_label = gtk::Label::new(None);
        title_label.set_halign(gtk::Align::Start);
        title_label.style_context().add_class("dropbridge-title");

        let status_label = gtk::Label::new(None);
        status_label.set_halign(gtk::Align::Start);
        status_label.style_context().add_class("dropbridge-status");

        let host_label = gtk::Label::new(None);
        host_label.set_halign(gtk::Align::Start);
        host_label.style_context().add_class("dropbridge-muted");

        let scan_tip_label = gtk::Label::new(None);
        scan_tip_label.set_halign(gtk::Align::Start);
        scan_tip_label.set_line_wrap(true);
        scan_tip_label.set_margin_top(6);
        scan_tip_label.style_context().add_class("dropbridge-tip");

        let qr_image = gtk::Image::new();
        let qr_box = gtk::EventBox::new();
        qr_box.set_halign(gtk::Align::Center);
        qr_box.set_margin_top(8);
        qr_box.set_margin_bottom(4);
        qr_box.style_context().add_class("dropbridge-qr-box");
        qr_box.add(&qr_image);

        let url_label = gtk::Label::new(None);
        url_label.set_halign(gtk::Align::Center);
        url_label.set_selectable(true);
        url_label.set_line_wrap(true);
        url_label.set_max_width_chars(46);
        url_label.style_context().add_class("dropbridge-url");

        let row1 = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        row1.set_homogeneous(true);
        row1.set_margin_top(8);
        let btn_downloads = gtk::Button::with_label("");
        btn_downloads.style_context().add_class("dropbridge-btn");
        let btn_send_files = gtk::Button::with_label("");
        btn_send_files.style_context().add_class("dropbridge-btn");
        row1.pack_start(&btn_downloads, true, true, 0);
        row1.pack_start(&btn_send_files, true, true, 0);

        let row2 = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        row2.set_homogeneous(true);
        let btn_browser = gtk::Button::with_label("");
        btn_browser.style_context().add_class("dropbridge-btn");
        let btn_minimize = gtk::Button::with_label("");
        btn_minimize.style_context().add_class("dropbridge-btn");
        row2.pack_start(&btn_browser, true, true, 0);
        row2.pack_start(&btn_minimize, true, true, 0);

        let btn_autostart = gtk::Button::with_label("");
        btn_autostart.style_context().add_class("dropbridge-btn");

        let footer_label = gtk::Label::new(None);
        footer_label.set_halign(gtk::Align::Center);
        footer_label.set_margin_top(6);
        footer_label.style_context().add_class("dropbridge-muted");

        root.pack_start(&title_label, false, false, 0);
        root.pack_start(&status_label, false, false, 0);
        root.pack_start(&host_label, false, false, 0);
        root.pack_start(&scan_tip_label, false, false, 0);
        root.pack_start(&qr_box, false, false, 0);
        root.pack_start(&url_label, false, false, 0);
        root.pack_start(&row1, false, false, 0);
        root.pack_start(&row2, false, false, 0);
        root.pack_start(&btn_autostart, false, false, 0);
        root.pack_start(&footer_label, false, false, 0);

        window.add(&root);

        btn_downloads.connect_clicked(|_| {
            if let Some(cfg) = CONFIG_STATE.get() {
                let conf = read_config(cfg);
                NotificationManager::open_directory(&conf.download_dir);
            }
        });

        btn_send_files.connect_clicked(|_| {
            if let Some(tx) = CMD_TX_STATE.get() {
                let _ = tx.send(TrayCommand::ShareFiles);
            }
        });

        btn_browser.connect_clicked(|_| {
            if let (Some(cfg), Some(pairing)) = (CONFIG_STATE.get(), PAIRING_STATE.get()) {
                let (host, port) = {
                    let conf = read_config(cfg);
                    (conf.resolve_primary_host(), conf.port)
                };
                let pair_token = pairing.current_token();
                let url = QrManager::pairing_url(&host, port, &pair_token);
                NotificationManager::open_directory(&std::path::PathBuf::from(&url));
            }
        });

        let win_weak = window.downgrade();
        btn_minimize.connect_clicked(move |_| {
            if let Some(win) = win_weak.upgrade() {
                win.hide();
            }
        });

        btn_autostart.connect_clicked(|_| {
            if let Some(cfg) = CONFIG_STATE.get() {
                let new_state = !AutostartManager::is_enabled();
                if let Err(e) = AutostartManager::set_enabled(new_state) {
                    error!("Failed to toggle autostart from UI: {}", e);
                } else {
                    {
                        let mut conf = write_config(cfg);
                        conf.autostart = new_state;
                        let _ = conf.save();
                    }
                    update_language();
                }
            }
        });

        LinuxUiWidgets {
            window,
            title_label,
            status_label,
            host_label,
            scan_tip_label,
            qr_image,
            url_label,
            footer_label,
            btn_downloads,
            btn_send_files,
            btn_browser,
            btn_minimize,
            btn_autostart,
            last_pairing_url: String::new(),
        }
    }

    fn sync_ui_content(ui: &mut LinuxUiWidgets, force_qr: bool) {
        let (Some(cfg), Some(pairing)) = (CONFIG_STATE.get(), PAIRING_STATE.get()) else {
            return;
        };
        let (strings, primary_host, port, device_name) = {
            let conf = read_config(cfg);
            (
                crate::i18n::t(conf.language),
                conf.resolve_primary_host(),
                conf.port,
                conf.device_name.clone(),
            )
        };
        let pair_token = pairing.current_token();
        let pair_url = QrManager::pairing_url(&primary_host, port, &pair_token);

        ui.window.set_title(strings.ui_title);
        ui.title_label
            .set_text(&format!("{} v{}", strings.ui_title, env!("CARGO_PKG_VERSION")));
        ui.status_label
            .set_text(&format!("{}  ·  {}", strings.ui_status_online, device_name));

        let endpoints = AppConfig::get_available_endpoints();
        let has_lan = endpoints.iter().any(|e| e.is_lan);
        let has_ts = endpoints.iter().any(|e| e.is_tailscale);
        let conn_label = match (has_lan, has_ts) {
            (true, true) => "Wi-Fi + Tailscale",
            (false, true) => "Tailscale",
            _ => "Wi-Fi / LAN",
        };
        ui.host_label.set_text(conn_label);
        ui.scan_tip_label.set_text(strings.ui_scan_tip);
        let shared_count = SHARED_FILES_STATE
            .get()
            .map(|s| s.list_files().len())
            .unwrap_or(0);
        if shared_count > 0 {
            ui.url_label.set_text(
                &strings
                    .notif_files_shared_fmt
                    .replacen("{}", &shared_count.to_string(), 1),
            );
        } else {
            ui.url_label.set_text(&format!("v{}", env!("CARGO_PKG_VERSION")));
        }
        ui.footer_label.set_text(strings.ui_footer_hint);

        let autostart_label = if AutostartManager::is_enabled() {
            format!("✓ {}", strings.tray_autostart)
        } else {
            format!("○ {}", strings.tray_autostart)
        };

        ui.btn_downloads.set_label(strings.ui_btn_downloads);
        ui.btn_send_files.set_label(strings.ui_btn_send_files);
        ui.btn_browser.set_label(strings.ui_btn_browser);
        ui.btn_minimize.set_label(strings.ui_btn_minimize);
        ui.btn_autostart.set_label(&autostart_label);

        if force_qr || ui.last_pairing_url != pair_url {
            match QrManager::render_png(&pair_url, 240) {
                Ok(png_bytes) => {
                    let loader = PixbufLoader::new();
                    if let Err(e) = loader.write(&png_bytes).and_then(|_| loader.close()) {
                        error!("Failed to decode QR PNG for GTK window: {}", e);
                    } else if let Some(pixbuf) = loader.pixbuf() {
                        ui.qr_image.set_from_pixbuf(Some(&pixbuf));
                        ui.last_pairing_url = pair_url;
                    }
                }
                Err(e) => error!("Failed to render QR PNG: {}", e),
            }
        }
    }

    pub fn start_ui_thread(
        config: SharedConfig,
        pairing: Arc<PairingManager>,
        shared_files: Arc<ShareStore>,
        cmd_tx: UnboundedSender<TrayCommand>,
        start_minimized: bool,
    ) {
        START_MINIMIZED.store(start_minimized, Ordering::SeqCst);
        let _ = CONFIG_STATE.set(config);
        let _ = PAIRING_STATE.set(pairing);
        let _ = SHARED_FILES_STATE.set(shared_files);
        let _ = CMD_TX_STATE.set(cmd_tx);
    }

    pub fn repaint() {
        update_language();
    }

    pub fn show_if_not_minimized() {
        if !START_MINIMIZED.load(Ordering::SeqCst) {
            show_window();
        }
    }

    pub fn show_window() {
        run_on_gtk_thread(|| {
            GTK_UI.with(|cell| {
                let mut slot = cell.borrow_mut();
                let force_qr = slot.is_none();
                let ui = slot.get_or_insert_with(build_linux_ui);
                sync_ui_content(ui, force_qr);
                ui.window.show_all();
                ui.window.deiconify();
                ui.window.present();
            });
        });
    }

    pub fn hide_window() {
        run_on_gtk_thread(|| {
            GTK_UI.with(|cell| {
                if let Some(ui) = cell.borrow().as_ref() {
                    ui.window.hide();
                }
            });
        });
    }

    pub fn close_window() {
        run_on_gtk_thread(|| {
            GTK_UI.with(|cell| {
                if let Some(ui) = cell.borrow_mut().take() {
                    ui.window.close();
                }
            });
        });
    }

    pub fn repaint() {
        let hwnd = WINDOW_HWND.load(Ordering::SeqCst) as HWND;
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WM_APP_REFRESH_PAINT, 0, 0);
            }
        }
    }

    pub fn update_language() {
        run_on_gtk_thread(|| {
            GTK_UI.with(|cell| {
                if let Some(ui) = cell.borrow_mut().as_mut() {
                    sync_ui_content(ui, false);
                }
            });
        });
    }

    pub fn refresh_pairing_state() {
        run_on_gtk_thread(|| {
            GTK_UI.with(|cell| {
                if let Some(ui) = cell.borrow_mut().as_mut() {
                    sync_ui_content(ui, false);
                }
            });
        });
    }
}

#[cfg(all(not(windows), not(target_os = "linux")))]
pub mod win_ui {
    use crate::auth::PairingManager;
    use crate::config::SharedConfig;
    use crate::server::routes_share::ShareStore;
    use crate::tray::TrayCommand;
    use std::sync::Arc;
    use tokio::sync::mpsc::UnboundedSender;

    pub fn start_ui_thread(
        _config: SharedConfig,
        _pairing: Arc<PairingManager>,
        _shared_files: Arc<ShareStore>,
        _cmd_tx: UnboundedSender<TrayCommand>,
        _start_minimized: bool,
    ) {}
    pub fn focus_existing_instance() {}
    pub fn show_window() {}
    pub fn hide_window() {}
    pub fn close_window() {}
    pub fn repaint() {}
    pub fn update_language() {}
    pub fn refresh_pairing_state() {}
}

#[cfg(test)]
mod tests {
    use super::win_ui;
    use crate::config::{AppConfig, read_config};
    use crate::i18n::Language;
    use std::path::PathBuf;
    use std::sync::{Arc, RwLock};

    #[tokio::test]
    async fn test_ui_refresh_and_config_read_inside_tokio_worker_does_not_panic() {
        let config = Arc::new(RwLock::new(AppConfig {
            device_name: "TestPC".to_string(),
            port: 53317,
            token: "secret123".to_string(),
            device_tokens: Vec::new(),
            download_dir: PathBuf::from("./downloads"),
            auto_update: false,
            autostart: false,
            shortcut_url: None,
            notifications_enabled: false,
            play_sound: false,
            open_folder_on_receive: false,
            clipboard_sync: true,
            language: Language::En,
            custom_host: None,
            bind_addresses: Vec::new(),
            runtime_bind_override: None,
            config_path: None,
        }));

        let handle = tokio::spawn(async move {
            let port = read_config(&config).port;
            assert_eq!(port, 53317);
            win_ui::refresh_pairing_state();
            win_ui::show_window();
            win_ui::update_language();
        });

        handle.await.unwrap();
    }
}
