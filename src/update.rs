//! Keeps the program up to date. A new version is installed only if it is signed with our certificate, like this one:
//! that is also how macOS knows it is the same program, and keeps the permission to control the terminal.
use crate::{
    process::{output, run},
    setup::Paths,
};
use std::{fs, path::Path, process::Command, time::Duration};

pub const RELEASES: &str = "https://github.com/rayanhanader/imback/releases";
pub const OURS: &str =
    r#"=identifier "io.github.rayanhanader.imback" and certificate leaf = H"288e196cde90ca5cdfe34388e6b543eaa1dd6581""#;
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// Starts that a new version gets to run for `HEALTHY` seconds, before the previous one comes back.
const STARTS: u32 = 3;
pub const HEALTHY: u64 = 300;
const LIMIT: Duration = Duration::from_secs(120);

fn numbers(version: &str) -> Option<Vec<u32>> {
    let numbers: Option<Vec<u32>> = version.split('.').map(|n| n.parse().ok()).collect();
    numbers.filter(|n| n.len() == 3)
}

pub fn newer(version: &str, than: &str) -> bool {
    matches!((numbers(version), numbers(than)), (Some(a), Some(b)) if a > b)
}

pub fn signed(program: &Path, requirement: &str) -> bool {
    let mut c = Command::new("/usr/bin/codesign");
    output(c.args(["--verify", "--strict", "-R", requirement]).arg(program), LIMIT).is_ok()
}

fn latest(releases: &str) -> Result<String, String> {
    let mut c = Command::new("/usr/bin/curl");
    c.args(["-sS", "-m", "30", "-o", "/dev/null", "-w", "%{redirect_url}"]).arg(format!("{releases}/latest"));
    let url = output(&mut c, LIMIT)?;
    url.rsplit_once("/tag/v").map(|(_, v)| v.to_owned()).ok_or_else(|| "no release found".into())
}

/// Installs the latest version. Gives its number, None when there is nothing newer. The service must then restart.
pub fn update(paths: &Paths) -> Result<Option<String>, String> {
    let version = latest(RELEASES)?;
    if !newer(&version, CURRENT) || fs::read_to_string(paths.refused()).is_ok_and(|v| v == version) {
        return Ok(None);
    }
    let folder = paths.state.join("update");
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let archive = folder.join("imback.zip");
    let mut curl = Command::new("/usr/bin/curl");
    curl.args(["-fsSL", "-m", "100", "-o"]).arg(&archive);
    output(curl.arg(format!("{RELEASES}/download/v{version}/imback-macos.zip")), LIMIT)?;
    output(Command::new("/usr/bin/unzip").arg("-q").arg(&archive).arg("imback").arg("-d").arg(&folder), LIMIT)?;
    let done = replace(paths, &folder.join("imback"), &version, OURS);
    let _ = fs::remove_dir_all(&folder);
    done.map(|()| Some(version))
}

/// Puts `new` in place, and keeps the one that works until the new one has proved itself.
pub fn replace(paths: &Paths, new: &Path, version: &str, requirement: &str) -> Result<(), String> {
    if !signed(new, requirement) {
        return Err(format!("{version} is not signed by us: refused"));
    }
    if output(Command::new(new).arg("--version"), LIMIT)? != format!("imback {version}") {
        return Err(format!("{version} is not the version it claims to be: refused"));
    }
    if let (_, text) = run(Command::new(new).arg("settings"), LIMIT)
        && text != "ok"
    {
        return Err(format!("{version} does not accept the settings: {text}"));
    }
    let place = || -> std::io::Result<()> {
        fs::copy(&paths.program, paths.previous())?;
        fs::write(paths.trial(), format!("{version} 0"))?;
        // Moved, never written in place: macOS kills a program whose file changes.
        let next = paths.program.with_extension("new");
        fs::copy(new, &next)?;
        fs::rename(next, &paths.program)
    };
    place().map_err(|e| e.to_string())
}

#[derive(Debug, PartialEq, Eq)]
pub enum Trial {
    None,
    /// A new version, or the previous one back: this start is not one of the Mac.
    Running,
    /// The new version did not hold: the previous one is in place, and has to be started.
    Undone(String),
}

/// At each start of the service.
pub fn trial(paths: &Paths) -> Trial {
    let Ok(text) = fs::read_to_string(paths.trial()) else { return Trial::None };
    let (version, starts) = text.split_once(' ').unwrap_or((&text, "0"));
    let starts = starts.parse::<u32>().unwrap_or(0) + 1;
    if starts > STARTS && paths.previous().exists() && fs::rename(paths.previous(), &paths.program).is_ok() {
        let _ = fs::write(paths.refused(), version);
        let _ = fs::write(paths.trial(), format!("{version} 0"));
        return Trial::Undone(version.into());
    }
    let _ = fs::write(paths.trial(), format!("{version} {starts}"));
    Trial::Running
}

/// It has run long enough.
pub fn keep(paths: &Paths) {
    let _ = fs::remove_file(paths.trial());
    let _ = fs::remove_file(paths.previous());
}
