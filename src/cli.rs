use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CliArgs {
    pub start_in_tray: bool,
    pub bind_addresses: Vec<String>,
    pub send_files: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    Run(CliArgs),
    PrintHelp,
    PrintVersion,
}

fn push_bind_values(raw: &str, out: &mut Vec<String>) -> Result<(), String> {
    let mut added = false;
    for part in raw.split(',') {
        let trimmed = part.trim();
        if !trimmed.is_empty() {
            out.push(trimmed.to_string());
            added = true;
        }
    }
    if !added {
        return Err(format!("--bind requires a non-empty address or interface name\n\n{}", help_text()));
    }
    Ok(())
}

/// Parses command-line arguments and returns the action to take.
pub fn parse_args<I, S>(args: I) -> Result<CliAction, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut parsed = CliArgs::default();
    let mut iter = args.into_iter().skip(1);

    while let Some(arg) = iter.next() {
        let s = arg.as_ref();
        match s {
            "-h" | "--help" => return Ok(CliAction::PrintHelp),
            "-V" | "--version" => return Ok(CliAction::PrintVersion),
            "--tray" | "--minimized" => {
                parsed.start_in_tray = true;
            }
            "--bind" => {
                let value = iter.next().ok_or_else(|| {
                    format!(
                        "--bind requires an IP address or interface name\n\n{}",
                        help_text()
                    )
                })?;
                push_bind_values(value.as_ref(), &mut parsed.bind_addresses)?;
            }
            _ if s.starts_with("--bind=") => {
                let value = &s["--bind=".len()..];
                push_bind_values(value, &mut parsed.bind_addresses)?;
            }
            "--send" => {
                let value = iter.next().ok_or_else(|| {
                    format!(
                        "--send requires a file path\n\n{}",
                        help_text()
                    )
                })?;
                let trimmed = value.as_ref().trim();
                if trimmed.is_empty() {
                    return Err(format!("--send requires a non-empty file path\n\n{}", help_text()));
                }
                parsed.send_files.push(PathBuf::from(trimmed));
            }
            _ if s.starts_with("--send=") => {
                let trimmed = s["--send=".len()..].trim();
                if trimmed.is_empty() {
                    return Err(format!("--send requires a non-empty file path\n\n{}", help_text()));
                }
                parsed.send_files.push(PathBuf::from(trimmed));
            }
            other => {
                return Err(format!("Unknown argument: '{}'\n\n{}", other, help_text()));
            }
        }
    }

    Ok(CliAction::Run(parsed))
}

/// Returns the CLI usage and flag documentation.
pub fn help_text() -> String {
    format!(
        "DropBridge v{}\n\n\
         Usage:\n  \
         drop-bridge [OPTIONS]\n\n\
         Options:\n  \
         --tray                 Start minimized in the system tray without opening the window\n  \
         --minimized            Alias for --tray (kept for autostart compatibility)\n  \
         --bind <ADDR|IFACE>    Bind HTTP server to this IP or interface name (repeatable or\n                         \
                                comma-separated, e.g. --bind tailscale0 --bind zt0)\n  \
         --send <PATH>          Share a file to download from your phone (repeatable)\n  \
         -h, --help             Print this help message and exit\n  \
         -V, --version          Print version information and exit",
        env!("CARGO_PKG_VERSION")
    )
}

/// Returns the CLI version string.
pub fn version_text() -> String {
    format!("drop-bridge {}", env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_no_args() {
        let action = parse_args(["drop-bridge"]).unwrap();
        assert_eq!(
            action,
            CliAction::Run(CliArgs {
                start_in_tray: false,
                bind_addresses: Vec::new(),
                send_files: Vec::new(),
            })
        );
    }

    #[test]
    fn test_parse_tray_and_minimized() {
        assert_eq!(
            parse_args(["drop-bridge", "--tray"]).unwrap(),
            CliAction::Run(CliArgs {
                start_in_tray: true,
                bind_addresses: Vec::new(),
                send_files: Vec::new(),
            })
        );
        assert_eq!(
            parse_args(["drop-bridge", "--minimized"]).unwrap(),
            CliAction::Run(CliArgs {
                start_in_tray: true,
                bind_addresses: Vec::new(),
                send_files: Vec::new(),
            })
        );
    }

    #[test]
    fn test_parse_bind_flags() {
        assert_eq!(
            parse_args(["drop-bridge", "--bind", "tailscale0", "--bind", "zt0"]).unwrap(),
            CliAction::Run(CliArgs {
                start_in_tray: false,
                bind_addresses: vec!["tailscale0".to_string(), "zt0".to_string()],
                send_files: Vec::new(),
            })
        );
        assert_eq!(
            parse_args(["drop-bridge", "--bind=100.80.1.5,10.147.20.12"]).unwrap(),
            CliAction::Run(CliArgs {
                start_in_tray: false,
                bind_addresses: vec!["100.80.1.5".to_string(), "10.147.20.12".to_string()],
                send_files: Vec::new(),
            })
        );
    }

    #[test]
    fn test_parse_send_flags() {
        assert_eq!(
            parse_args([
                "drop-bridge",
                "--send",
                "/tmp/a.png",
                "--send=/tmp/b.pdf",
            ])
            .unwrap(),
            CliAction::Run(CliArgs {
                start_in_tray: false,
                bind_addresses: Vec::new(),
                send_files: vec![PathBuf::from("/tmp/a.png"), PathBuf::from("/tmp/b.pdf")],
            })
        );
    }

    #[test]
    fn test_parse_send_missing_value_returns_error() {
        assert!(parse_args(["drop-bridge", "--send"]).is_err());
        assert!(parse_args(["drop-bridge", "--send="]).is_err());
        assert!(parse_args(["drop-bridge", "--send", "   "]).is_err());
    }

    #[test]
    fn test_parse_bind_missing_or_empty_value_returns_error() {
        assert!(parse_args(["drop-bridge", "--bind"]).is_err());
        assert!(parse_args(["drop-bridge", "--bind="]).is_err());
        assert!(parse_args(["drop-bridge", "--bind", " , "]).is_err());
    }

    #[test]
    fn test_parse_help_flags() {
        assert_eq!(
            parse_args(["drop-bridge", "-h"]).unwrap(),
            CliAction::PrintHelp
        );
        assert_eq!(
            parse_args(["drop-bridge", "--help"]).unwrap(),
            CliAction::PrintHelp
        );
        assert_eq!(
            parse_args(["drop-bridge", "--tray", "--help"]).unwrap(),
            CliAction::PrintHelp
        );
    }

    #[test]
    fn test_parse_version_flags() {
        assert_eq!(
            parse_args(["drop-bridge", "-V"]).unwrap(),
            CliAction::PrintVersion
        );
        assert_eq!(
            parse_args(["drop-bridge", "--version"]).unwrap(),
            CliAction::PrintVersion
        );
    }

    #[test]
    fn test_parse_unknown_flag_returns_error() {
        let err = parse_args(["drop-bridge", "--unknown-flag"]).unwrap_err();
        assert!(err.contains("Unknown argument: '--unknown-flag'"));
        assert!(err.contains("Usage:"));
    }

    #[test]
    fn test_help_text_documents_expected_flags() {
        let help = help_text();
        assert!(help.contains("--tray"));
        assert!(help.contains("--minimized"));
        assert!(help.contains("--bind"));
        assert!(help.contains("--send"));
        assert!(help.contains("-h, --help"));
        assert!(help.contains("-V, --version"));
    }
}
