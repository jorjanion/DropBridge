use crate::i18n::Language;
use std::path::Path;
#[cfg(windows)]
use std::path::PathBuf;
use tracing::{info, warn};

pub struct NotificationManager;

impl NotificationManager {
    /// Plays a subtle native OS notification chime
    pub fn play_chime() {
        #[cfg(windows)]
        {
            use std::ffi::OsStr;
            use std::os::windows::ffi::OsStrExt;
            use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC};

            unsafe {
                let sound_alias: Vec<u16> = OsStr::new("Notification.Default")
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();

                PlaySoundW(
                    sound_alias.as_ptr(),
                    std::ptr::null_mut(),
                    SND_ALIAS | SND_ASYNC,
                );
            }
        }
    }

    /// Opens a validated HTTP/HTTPS URL in the default browser
    pub fn open_url(url: &str) {
        if !is_valid_http_url(url) {
            warn!("Refusing to open invalid or disallowed URL");
            return;
        }

        #[cfg(windows)]
        {
            use std::ffi::OsStr;
            use std::os::windows::ffi::OsStrExt;
            use windows_sys::Win32::UI::Shell::ShellExecuteW;
            use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

            let operation: Vec<u16> = OsStr::new("open")
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let target: Vec<u16> = OsStr::new(url)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();

            unsafe {
                ShellExecuteW(
                    std::ptr::null_mut(),
                    operation.as_ptr(),
                    target.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    SW_SHOWNORMAL,
                );
            }
        }
        #[cfg(not(windows))]
        {
            let _ = std::process::Command::new("xdg-open").arg(url).spawn();
        }
    }

    /// Opens the downloads directory
    pub fn open_directory(dir: &Path) {
        #[cfg(windows)]
        {
            let _ = std::process::Command::new("explorer")
                .arg(dir.as_os_str())
                .spawn();
        }
        #[cfg(not(windows))]
        {
            let _ = std::process::Command::new("xdg-open")
                .arg(dir.as_os_str())
                .spawn();
        }
    }

    /// Displays an interactive native Toast notification when a file is received
    pub fn notify_file_received(filename: &str, _path: &Path, size_bytes: u64, lang: Language) {
        let strings = crate::i18n::t(lang);
        let human_size = format_size(size_bytes);
        let title = strings.notif_file_received_title;
        let message = format!("{} ({})", filename, human_size);

        info!("Notification: {} - {}", title, message);

        #[cfg(windows)]
        {
            let path_clone = _path.to_path_buf();
            let title_clone = title.to_string();
            let msg_clone = message.clone();
            let saved_in_prefix = strings.notif_saved_in.to_string();

            std::thread::spawn(move || {
                show_windows_toast(&title_clone, &msg_clone, Some(&path_clone), Some(&saved_in_prefix));
            });
        }

        #[cfg(not(windows))]
        {
            let _ = notify_rust::Notification::new()
                .summary(title)
                .body(&message)
                .icon("document-save")
                .show();
        }
    }

    /// Displays a notification when text or image is copied to the clipboard
    pub fn notify_clipboard(_content_type: &str, summary: &str, lang: Language) {
        let strings = crate::i18n::t(lang);
        let title = strings.notif_clipboard_title;
        let message = format!("{} {}", strings.notif_copied, summary);

        info!("Notification: {} - {}", title, message);

        #[cfg(windows)]
        {
            let title_clone = title.to_string();
            let msg_clone = message.clone();

            std::thread::spawn(move || {
                show_windows_toast(&title_clone, &msg_clone, None, None);
            });
        }

        #[cfg(not(windows))]
        {
            let _ = notify_rust::Notification::new()
                .summary(title)
                .body(&message)
                .icon("edit-paste")
                .show();
        }
    }

    /// Displays a general application notification
    pub fn notify_message(title: &str, message: &str) {
        info!("Notification: {} - {}", title, message);

        #[cfg(windows)]
        {
            let title_clone = title.to_string();
            let msg_clone = message.to_string();

            std::thread::spawn(move || {
                show_windows_toast(&title_clone, &msg_clone, None, None);
            });
        }

        #[cfg(not(windows))]
        {
            let _ = notify_rust::Notification::new()
                .summary(title)
                .body(message)
                .icon("dialog-information")
                .show();
        }
    }
}

pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;

    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

#[cfg(any(windows, test))]
const WINDOWS_TOAST_SCRIPT: &str = r#"[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] > $null
$template = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02)
$textNodes = $template.GetElementsByTagName("text")
$textNodes.Item(0).AppendChild($template.CreateTextNode([string]$env:DB_TITLE)) > $null
$textNodes.Item(1).AppendChild($template.CreateTextNode([string]$env:DB_MSG)) > $null
$toast = [Windows.UI.Notifications.ToastNotification]::new($template)
$notifier = [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier("DropBridge")
$notifier.Show($toast)"#;

fn is_valid_http_url(url: &str) -> bool {
    let rest = if let Some(r) = url.strip_prefix("https://") {
        r
    } else if let Some(r) = url.strip_prefix("http://") {
        r
    } else {
        return false;
    };

    !rest.is_empty() && !url.chars().any(|c| c.is_control())
}

#[cfg(any(windows, test))]
fn format_toast_message(
    message: &str,
    target_path: Option<&Path>,
    saved_in_prefix: Option<&str>,
) -> String {
    if let Some(p) = target_path {
        let prefix = saved_in_prefix.unwrap_or("Saved in");
        format!("{} ({} {})", message, prefix, p.display())
    } else {
        message.to_string()
    }
}

#[cfg(windows)]
fn show_windows_toast(
    title: &str,
    message: &str,
    target_path: Option<&PathBuf>,
    saved_in_prefix: Option<&str>,
) {
    let full_msg = format_toast_message(
        message,
        target_path.map(|p| p.as_path()),
        saved_in_prefix,
    );

    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let mut cmd = std::process::Command::new("powershell");
    cmd.creation_flags(CREATE_NO_WINDOW);
    let _ = cmd
        .env("DB_TITLE", title)
        .env("DB_MSG", full_msg)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            WINDOWS_TOAST_SCRIPT,
        ])
        .output();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_validation_accepts_http_and_https() {
        assert!(is_valid_http_url("http://example.com"));
        assert!(is_valid_http_url("https://example.com"));
        assert!(is_valid_http_url("http://192.168.1.10:8080/pair?token=abc"));
        assert!(is_valid_http_url("https://github.com/jorjanion/DropBridge"));
    }

    #[test]
    fn url_validation_rejects_disallowed_schemes_and_invalid_inputs() {
        assert!(!is_valid_http_url(""));
        assert!(!is_valid_http_url("http://"));
        assert!(!is_valid_http_url("https://"));
        assert!(!is_valid_http_url("file:///etc/passwd"));
        assert!(!is_valid_http_url("file://C:/Windows/System32/cmd.exe"));
        assert!(!is_valid_http_url("javascript:alert(1)"));
        assert!(!is_valid_http_url("data:text/html,<script>alert(1)</script>"));
        assert!(!is_valid_http_url("vbscript:msgbox(1)"));
        assert!(!is_valid_http_url("ms-msdt:/id"));
        assert!(!is_valid_http_url("HTTP://example.com"));
        assert!(!is_valid_http_url("-e calc.exe"));
        assert!(!is_valid_http_url("--open http://example.com"));
        assert!(!is_valid_http_url(" http://example.com"));
        assert!(!is_valid_http_url("http://example.com\n"));
        assert!(!is_valid_http_url("http://example.com\r\nfoo"));
        assert!(!is_valid_http_url("https://example.com\0"));
        assert!(!is_valid_http_url("https://example.com\tbar"));
    }

    #[test]
    fn windows_toast_script_is_static_and_uses_env_vars() {
        assert!(WINDOWS_TOAST_SCRIPT.contains("[string]$env:DB_TITLE"));
        assert!(WINDOWS_TOAST_SCRIPT.contains("[string]$env:DB_MSG"));
        assert!(!WINDOWS_TOAST_SCRIPT.contains("{title}"));
        assert!(!WINDOWS_TOAST_SCRIPT.contains("{msg}"));

        // Ensure hostile inputs (including Unicode smart quotes U+2018/U+2019) never alter the script
        let hostile_msg = "file\u{2019});Start-Process calc;('";
        let formatted = format_toast_message(
            hostile_msg,
            Some(Path::new(r"C:\tmp\test\u{2018}x.txt")),
            Some("Saved in"),
        );
        assert!(formatted.contains(hostile_msg));
        assert!(!WINDOWS_TOAST_SCRIPT.contains("Start-Process"));
        assert!(!WINDOWS_TOAST_SCRIPT.contains('\u{2018}'));
        assert!(!WINDOWS_TOAST_SCRIPT.contains('\u{2019}'));
    }
}
