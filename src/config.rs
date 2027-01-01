use crate::transport::Client;
use clap::Parser;
use ratatui::style::Color;
use serde::Deserialize;
use std::{env, fs, path::PathBuf};

#[derive(Parser, Default)]
#[command(
    name = "tributary",
    version,
    about = "Keyboard River client. Try --demo without a profile."
)]
pub struct Args {
    /// Backend. Native requires the native feature and isolated Berth lab
    #[arg(long, value_parser=["cli","native"],default_value="cli")]
    pub transport: String,
    /// Expected full member key for the native lab
    #[arg(long)]
    pub member: Option<String>,
    /// Private Berth test protocol (native feature only)
    #[arg(long,value_parser=["session","accept","contention"],hide=true)]
    pub lab: Option<String>,
    /// Write shell completions and exit without loading a profile
    #[arg(long,value_parser=["bash","fish","zsh","powershell","elvish","nushell"],exclusive=true)]
    pub completions: Option<String>,
    #[command(subcommand)]
    pub command: Option<crate::identity::Command>,
    /// Enable room emoji reactions without enabling message text in arguments
    #[arg(long)]
    pub allow_reactions: bool,
    /// Allow private DM bodies in process arguments (separate from room sends)
    #[arg(long)]
    pub allow_dm_argv: bool,
    /// Run entirely in memory with synthetic rooms
    #[arg(long, conflicts_with = "doctor")]
    pub demo: bool,
    /// Check configuration and CLI version without opening a room
    #[arg(long)]
    pub doctor: bool,
    /// Test the configured node WebSocket using a disposable profile
    #[arg(long, requires = "doctor", conflicts_with = "demo")]
    pub probe: bool,
    /// Open this full room owner key
    #[arg(long)]
    pub room: Option<String>,
    /// Choose a named profile from [profiles] at startup
    #[arg(long, conflicts_with = "river_config_dir")]
    pub profile: Option<String>,
    /// Use this absolute River CLI profile directory
    #[arg(long)]
    pub river_config_dir: Option<String>,
    /// Use this ws:// or wss:// Freenet endpoint
    #[arg(long)]
    pub node_url: Option<String>,
    /// Select riverctl 0.2.38 or 0.2.37
    #[arg(long)]
    pub riverctl: Option<String>,
    /// Enable sends. Message text will be visible in process arguments.
    #[arg(long)]
    pub allow_argv: bool,
    /// Use ASCII interface markers
    #[arg(long)]
    pub ascii: bool,
}
#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    profiles: std::collections::HashMap<String, String>,
    river_config_dir: Option<String>,
    node_url: Option<String>,
    riverctl: Option<String>,
    ascii: bool,
    theme: Option<String>,
}
#[derive(Default, Clone, Copy)]
pub struct Theme {
    pub accent: Color,
    pub speaker: Color,
    pub selected: Color,
    pub bg: Color,
    pub text: Color,
    pub footer: Color,
    pub ascii: bool,
}
fn file(path: PathBuf) -> Result<String, String> {
    match fs::read_to_string(&path) {
        Ok(s) => Ok(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && !path.is_symlink() => {
            Ok(String::new())
        }
        _ => Err("Unreadable Tributary configuration".into()),
    }
}
impl Theme {
    pub fn parse(s: &str, mode: &str, ascii: bool) -> Result<Self, String> {
        let t: toml::Table = toml::from_str(s).map_err(|_| "Invalid theme.toml")?;
        let get = |name: &str, default: Color| match t.get(name) {
            None => Ok(default),
            Some(v) => v
                .as_str()
                .and_then(|s| s.parse::<Color>().ok())
                .ok_or_else(|| format!("Invalid {name} color")),
        };
        let light = mode == "light";
        if !matches!(mode, "dark" | "light" | "mono") {
            return Err("Expected dark, light or mono".into());
        }
        if mode == "mono" {
            return Ok(Self {
                ascii,
                ..Self::default()
            });
        }
        Ok(Self {
            accent: get(
                "border_focused",
                if light {
                    Color::Blue
                } else {
                    Color::Rgb(110, 184, 225)
                },
            )?,
            speaker: get(
                "artist_text",
                if light {
                    Color::Magenta
                } else {
                    Color::Rgb(102, 204, 183)
                },
            )?,
            selected: get(
                "text_selected",
                if light {
                    Color::White
                } else {
                    Color::Rgb(255, 241, 211)
                },
            )?,
            bg: get("background_selected", Color::Rgb(36, 72, 94))?,
            text: get("text", Color::Reset)?,
            footer: get("footer_text", Color::Reset)?,
            ascii,
        })
    }
}
pub fn load(a: &Args) -> Result<(Theme, Option<Client>), String> {
    let home = env::var("HOME").map_err(|_| "HOME must be set")?;
    for k in [
        "HOME",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "RIVER_CONFIG_DIR",
    ] {
        if (a.demo && matches!(k, "XDG_DATA_HOME" | "RIVER_CONFIG_DIR")) || env::var_os(k).is_none()
        {
            continue;
        }
        if !env::var(k).is_ok_and(|s| PathBuf::from(s).is_absolute()) {
            return Err(format!("Invalid absolute path for {k}"));
        }
    }
    let dir =
        PathBuf::from(env::var("XDG_CONFIG_HOME").unwrap_or_else(|_| format!("{home}/.config")))
            .join("tributary");
    let cfg: Settings =
        toml::from_str(&file(dir.join("config.toml"))?).map_err(|_| "Invalid config.toml")?;
    let theme = Theme::parse(
        &file(dir.join("theme.toml"))?,
        if env::var_os("NO_COLOR").is_some() {
            "mono"
        } else {
            cfg.theme.as_deref().unwrap_or("dark")
        },
        a.ascii || cfg.ascii,
    )?;
    if a.demo {
        return Ok((theme, None));
    }
    let bin = a
        .riverctl
        .clone()
        .or(cfg.riverctl)
        .unwrap_or_else(|| "riverctl".into());
    let named = a
        .profile
        .as_ref()
        .map(|name| cfg.profiles.get(name).cloned().ok_or("Unknown profile"))
        .transpose()?;
    let dir = a
        .river_config_dir
        .clone()
        .or(named)
        .or(cfg.river_config_dir)
        .or_else(|| env::var("RIVER_CONFIG_DIR").ok())
        .unwrap_or_else(|| {
            format!(
                "{}/river",
                env::var("XDG_DATA_HOME").unwrap_or_else(|_| format!("{home}/.local/share"))
            )
        });
    let url = a.node_url.clone().or(cfg.node_url).unwrap_or_else(|| {
        "ws://127.0.0.1:7509/v1/contract/command?encodingProtocol=native".into()
    });
    let u = url::Url::parse(&url).map_err(|_| "Invalid node URL")?;
    if !(url.starts_with("ws://") || url.starts_with("wss://"))
        || url.contains('\\')
        || url.contains(":///")
        || url.chars().any(char::is_control)
        || !matches!(u.scheme(), "ws" | "wss")
        || u.host().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
        || u.fragment().is_some()
        || url.chars().any(char::is_whitespace)
        || u.port() == Some(0)
    {
        return Err("Invalid WebSocket endpoint".into());
    }
    if bin.trim().is_empty()
        || !PathBuf::from(&dir).is_absolute()
        || dir.chars().any(char::is_control)
        || env::var_os("RIVER_SIGNING_KEY_FILE").is_some()
        || env::var_os("RIVER_SIGNING_KEY").is_some()
    {
        return Err("Select an absolute River directory and unset signing overrides".into());
    }
    Ok((theme, Some(Client { bin, dir, url })))
}
