//! Everything that depends on the person, the agent and the Mac. See docs/configuration.md.
use serde::Deserialize;
use std::{fs, path::Path};

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub agent: Agent,
    #[serde(default)]
    pub terminal: Terminal,
    /// Commands to have running before the agent, such as one that keeps the Mac awake.
    #[serde(default)]
    pub before: Vec<Before>,
    #[serde(default)]
    pub notify: Notify,
    #[serde(default)]
    pub health: Health,
    #[serde(default)]
    pub internet: Internet,
    #[serde(default)]
    pub away: Away,
    #[serde(default)]
    pub updates: Updates,
    #[serde(default)]
    pub messages: Messages,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agent {
    /// Name of the Claude Code session to bring back.
    #[serde(default)]
    pub name: String,
    pub model: Option<String>,
    /// More options for `claude`, as you would type them.
    #[serde(default)]
    pub options: String,
    /// Another agent: how to open it, and how to know that it runs (success means yes).
    pub open: Option<String>,
    pub running: Option<String>,
    #[serde(default = "home")]
    pub directory: String,
    /// Success means: do not write to the agent now.
    pub do_not_disturb: Option<String>,
    /// First words of a message that the agent already gets by itself when the Internet is back.
    pub own_alert: Option<String>,
}

fn home() -> String {
    "~".into()
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Terminal {
    #[serde(default)]
    pub app: App,
    /// Your own AppleScript files, for another terminal.
    pub open_script: Option<String>,
    pub type_script: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum App {
    Ghostty,
    #[default]
    Terminal,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Before {
    pub name: String,
    /// Success means that it is already running.
    pub check: String,
    pub run: String,
    /// Run by `imback off`.
    pub stop: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notify {
    /// Sends "$1" to you. Without it: a macOS notification.
    pub command: Option<String>,
    /// Waits for this to succeed before sending, five minutes at most.
    pub ready: Option<String>,
    /// Exit codes that mean "nothing was sent, try again".
    #[serde(default)]
    pub retry_codes: Vec<i32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Health {
    /// Run once the agent is back. Failure is reported in the log.
    pub command: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Internet {
    pub watch: bool,
    pub hosts: Vec<String>,
    /// Shorter outages are ignored, in seconds.
    pub outage: u64,
    /// At most one announcement in this time, in seconds.
    pub announce_every: u64,
}

impl Default for Internet {
    fn default() -> Self {
        let hosts = ["api.anthropic.com:443", "www.apple.com:443", "www.google.com:443"].map(String::from).to_vec();
        Self { watch: true, hosts, outage: 60, announce_every: 1800 }
    }
}

/// For `imback on`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Away {
    /// Address to call every five minutes. With "/fail" at the end, it says that the Mac waits for its password.
    pub heartbeat: Option<String>,
    /// What else has to work before you leave.
    pub require: Vec<Require>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Require {
    pub name: String,
    /// Success means yes.
    pub check: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Updates {
    pub automatic: bool,
}

impl Default for Updates {
    fn default() -> Self {
        Self { automatic: true }
    }
}

/// What it says, to you and to the agent. {event}, {time}, {from} and {to} are replaced.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Messages {
    /// As in `man strftime`.
    pub time_format: String,
    pub started: String,
    pub reopened: String,
    pub outage: String,
    /// Added when the next start would stop at FileVault.
    pub used: String,
    pub opening: String,
    pub waking: String,
    /// For another agent, which is not woken up.
    pub still_open: String,
    pub silent: String,
    pub failed: String,
    /// What the agent has to do.
    pub after_start: String,
    pub after_outage: String,
}

impl Default for Messages {
    fn default() -> Self {
        Self {
            time_format: "%H:%M".into(),
            started: "the Mac started at {time}".into(),
            reopened: "the Mac session was opened again, without a restart".into(),
            outage: "the Internet was down from {from} to {to}".into(),
            used: "Run imback on again, or the next restart will stop at FileVault.".into(),
            opening: "I'm back: {event}. Opening your agent.".into(),
            waking: "I'm back: {event}. Your agent is open, I am waking it up.".into(),
            still_open: "I'm back: {event}. Your agent is still open.".into(),
            silent: "imback: your agent is open but does not answer. It may be waiting for a click. I keep trying."
                .into(),
            failed: "imback: I could not open your agent. I keep trying.".into(),
            after_start: "Check what was interrupted, find out why if you can, and carry on with the work in progress."
                .into(),
            after_outage: "Check what was interrupted, and carry on with the work in progress.".into(),
        }
    }
}

impl Config {
    pub fn read(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let config: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        let hosts = &config.internet.hosts;
        let port =
            |h: &String| h.rsplit_once(':').is_some_and(|(name, p)| !name.is_empty() && p.parse::<u16>().is_ok());
        if hosts.is_empty() || !hosts.iter().all(port) {
            return Err("[internet] `hosts` needs at least one address, with its port: \"example.com:443\"".into());
        }
        let plain =
            |a: &String| a.starts_with("https://") && a.chars().all(|c| c.is_ascii_graphic() && c != '"' && c != '\\');
        if !config.away.heartbeat.as_ref().is_none_or(plain) {
            return Err("[away] `heartbeat` must be an https:// address".into());
        }
        match (&config.agent.open, &config.agent.running) {
            (None, None) if config.agent.name.is_empty() => {
                Err("[agent] needs `name`, the name of a Claude Code session, or `open` and `running`".into())
            }
            (None, None) | (Some(_), Some(_)) => Ok(config),
            _ => Err("[agent] `open` and `running` go together".into()),
        }
    }
}
