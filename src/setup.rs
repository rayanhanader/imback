//! Where things are, and the service that macOS starts when the session opens.
use crate::{config::Config, process::output};
use std::{fs, os::unix::fs::symlink, path::PathBuf, process::Command, time::Duration};

pub const LABEL: &str = "io.github.rayanhanader.imback";
const EXAMPLE: &str = include_str!("../examples/config.toml");

#[derive(Debug, Clone)]
pub struct Paths {
    pub home: PathBuf,
    pub config: PathBuf,
    pub state: PathBuf,
    pub program: PathBuf,
    pub agent: PathBuf,
}

impl Paths {
    pub fn new(home: PathBuf) -> Self {
        Self {
            config: home.join(".config/imback/config.toml"),
            state: home.join(".local/state/imback"),
            program: home.join(".local/opt/imback/imback"),
            agent: home.join(format!("Library/LaunchAgents/{LABEL}.plist")),
            home,
        }
    }
    pub fn expand(&self, path: &str) -> String {
        match path.strip_prefix('~') {
            Some(rest) => format!("{}{rest}", self.home.display()),
            None => path.into(),
        }
    }
    pub fn log(&self) -> PathBuf {
        self.state.join("imback.log")
    }
    /// The last settings that worked.
    pub fn good_config(&self) -> PathBuf {
        self.state.join("config.toml")
    }
    /// A new version on trial, and how many times it started.
    pub fn trial(&self) -> PathBuf {
        self.state.join("trial")
    }
    /// A version that did not hold.
    pub fn refused(&self) -> PathBuf {
        self.state.join("refused")
    }
    pub fn previous(&self) -> PathBuf {
        self.program.with_extension("previous")
    }
    pub fn boot(&self) -> PathBuf {
        self.state.join("boot")
    }
}

fn system(program: &str, arguments: &[&str]) -> Result<String, String> {
    output(Command::new(program).args(arguments), Duration::from_secs(20))
}

/// Changes at each start of the Mac.
pub fn boot_id() -> String {
    system("/usr/sbin/sysctl", &["-n", "kern.bootsessionuuid"]).unwrap_or_default()
}

pub fn boot_time() -> Option<u64> {
    let text = system("/usr/sbin/sysctl", &["-n", "kern.boottime"]).ok()?;
    text.split("sec = ").nth(1)?.split(',').next()?.trim().parse().ok()
}

fn service() -> Result<(String, String), String> {
    let domain = format!("gui/{}", system("/usr/bin/id", &["-u"])?);
    Ok((format!("{domain}/{LABEL}"), domain))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// KeepAlive: it watches the Internet for as long as the session is open. Interactive: macOS would otherwise stretch its
/// pauses. AbandonProcessGroup: what it started must survive it.
pub fn plist(paths: &Paths) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>{LABEL}</string>
	<key>ProgramArguments</key>
	<array>
		<string>{}</string>
		<string>run</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>KeepAlive</key>
	<true/>
	<key>ThrottleInterval</key>
	<integer>30</integer>
	<key>AbandonProcessGroup</key>
	<true/>
	<key>ProcessType</key>
	<string>Interactive</string>
	<key>StandardErrorPath</key>
	<string>{}</string>
</dict>
</plist>
"#,
        escape(&paths.program.to_string_lossy()),
        escape(&paths.log().to_string_lossy())
    )
}

/// The settings, or the last ones that worked: a typing mistake must not keep the agent down at the next restart.
/// Gives the mistake too, to be told.
pub fn settings(paths: &Paths) -> Result<(Config, Option<String>), String> {
    match Config::read(&paths.config) {
        Ok(config) => {
            let _ = fs::copy(&paths.config, paths.good_config());
            Ok((config, None))
        }
        Err(e) => Config::read(&paths.good_config()).map(|c| (c, Some(e.clone()))).map_err(|_| e),
    }
}

/// Writes the settings to fill in, unless there are some.
pub fn init(paths: &Paths) -> Result<bool, String> {
    if paths.config.exists() {
        return Ok(false);
    }
    let write = || {
        fs::create_dir_all(paths.config.parent().unwrap_or(&paths.home))?;
        fs::write(&paths.config, EXAMPLE)
    };
    write().map_err(|e: std::io::Error| format!("{}: {e}", paths.config.display()))?;
    Ok(true)
}

pub fn install(paths: &Paths) -> Result<(), String> {
    let (service, domain) = service()?;
    let place = || -> std::io::Result<()> {
        for f in [&paths.program, &paths.agent, &paths.boot(), &paths.home.join(".local/bin/x")] {
            fs::create_dir_all(f.parent().unwrap_or(&paths.home))?;
        }
        let current = std::env::current_exe()?.canonicalize()?;
        // The same program is left alone, to keep the permissions that macOS gave it.
        if fs::read(&current)? != fs::read(&paths.program).unwrap_or_default() {
            // Never written in place: macOS kills a program whose file changes.
            let new = paths.program.with_extension("new");
            fs::copy(&current, &new)?;
            fs::rename(&new, &paths.program)?;
        }
        let link = paths.home.join(".local/bin/imback");
        if fs::symlink_metadata(&link).is_ok_and(|m| m.is_symlink()) {
            fs::remove_file(&link)?;
        }
        if !link.exists() {
            symlink(&paths.program, &link)?;
        }
        fs::write(&paths.agent, plist(paths))?;
        // The Mac is already running: this is not a start to announce.
        fs::write(paths.boot(), boot_id())
    };
    // First the files: if that fails, the one that runs keeps running.
    place().map_err(|e| e.to_string())?;
    let _ = system("/bin/launchctl", &["bootout", &service]);
    load(paths, &domain)
}

/// Right after a bootout, macOS may still be stopping the old one.
fn load(paths: &Paths, domain: &str) -> Result<(), String> {
    let mut last = String::new();
    for _ in 0..10 {
        match system("/bin/launchctl", &["bootstrap", domain, &paths.agent.to_string_lossy()]) {
            Ok(_) => return Ok(()),
            Err(e) => last = e,
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Err(last)
}

/// Starts the program that is now in place.
pub fn restart() -> Result<(), String> {
    system("/bin/launchctl", &["kickstart", "-k", &service()?.0]).map(drop)
}

/// Does everything as after a start, without the restart.
pub fn rehearse(paths: &Paths) -> Result<(), String> {
    let _ = fs::remove_file(paths.boot());
    // A tab it is still opening would come on top of the new one.
    if let Ok(pid) = system("/usr/bin/pgrep", &["-f", &format!("^{} run$", paths.program.display())]) {
        let _ = system("/usr/bin/pkill", &["-P", &pid]);
    }
    restart()
}

/// Keeps the settings and the log.
pub fn uninstall(paths: &Paths) -> Result<(), String> {
    let (service, _) = service()?;
    let _ = system("/bin/launchctl", &["bootout", &service]);
    let link = paths.home.join(".local/bin/imback");
    if fs::read_link(&link).is_ok_and(|to| to == paths.program) {
        let _ = fs::remove_file(link);
    }
    for f in [&paths.agent, &paths.program, &paths.previous(), &paths.trial(), &paths.boot()] {
        match fs::remove_file(f) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("{}: {e}", f.display())),
            _ => {}
        }
    }
    Ok(())
}
