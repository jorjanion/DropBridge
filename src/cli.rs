#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CliArgs {
    pub start_in_tray: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    Run(CliArgs),
    PrintHelp,
    PrintVersion,
}

/// Parses command-line arguments and returns the action to take.
pub fn parse_args<I, S>(args: I) -> Result<CliAction, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut parsed = CliArgs::default();

    for arg in args.into_iter().skip(1) {
        match arg.as_ref() {
            "-h" | "--help" => return Ok(CliAction::PrintHelp),
            "-V" | "--version" => return Ok(CliAction::PrintVersion),
            "--tray" | "--minimized" => {
                parsed.start_in_tray = true;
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
         --tray         Start minimized in the system tray without opening the window\n  \
         --minimized    Alias for --tray (kept for autostart compatibility)\n  \
         -h, --help     Print this help message and exit\n  \
         -V, --version  Print version information and exit",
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
                start_in_tray: false
            })
        );
    }

    #[test]
    fn test_parse_tray_and_minimized() {
        assert_eq!(
            parse_args(["drop-bridge", "--tray"]).unwrap(),
            CliAction::Run(CliArgs {
                start_in_tray: true
            })
        );
        assert_eq!(
            parse_args(["drop-bridge", "--minimized"]).unwrap(),
            CliAction::Run(CliArgs {
                start_in_tray: true
            })
        );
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
        assert!(help.contains("-h, --help"));
        assert!(help.contains("-V, --version"));
    }
}
