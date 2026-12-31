//! `imback on` before you leave, `imback off` when you are back. FileVault stays on: the Mac is only given the key for its
//! next start, so that it reaches the login window, where a remote desktop can type the password.
use crate::{
    config::{Before, Config},
    process::{output, run, shell},
    setup::{Paths, boot_id},
};
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
    time::Duration,
};

pub const SCRIPT: &str = include_str!("scripts/away.sh");
const SHORT: Duration = Duration::from_secs(20);

#[derive(Debug, PartialEq, Eq)]
pub enum Away {
    Off,
    /// The next start will get past FileVault.
    Ready,
    /// The Mac has started since: the next one would stop at FileVault.
    Used,
}

impl Paths {
    fn away(&self) -> std::path::PathBuf {
        self.state.join("away")
    }
}

pub fn state(paths: &Paths, boot: &str) -> Away {
    match fs::read_to_string(paths.away()) {
        Err(_) => Away::Off,
        Ok(prepared) if prepared == boot => Away::Ready,
        Ok(_) => Away::Used,
    }
}

fn ask_password() -> Result<String, String> {
    print!("Password of this Mac: ");
    let _ = std::io::stdout().flush();
    // bash puts the terminal back as it was, even after Control-C.
    let mut c = Command::new("/bin/bash");
    let c = c.args(["-c", "IFS= read -rs p < /dev/tty && printf %s \"$p\""]).stderr(Stdio::inherit());
    let answer = c.output().map_err(|e| e.to_string())?;
    println!();
    match String::from_utf8(answer.stdout) {
        Ok(p) if answer.status.success() && !p.is_empty() => Ok(p),
        _ => Err("no password given: nothing was changed".into()),
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// What `fdesetup -inputplist` reads.
pub fn credentials(user: &str, password: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict><key>Username</key><string>{}</string><key>Password</key><string>{}</string></dict></plist>\n",
        escape(user),
        escape(password)
    )
}

/// The password goes to sudo then to fdesetup through a pipe: never on a command line, never on the disk.
fn as_root(action: &str, password: &str, rest: &str) -> Result<String, String> {
    // Checked alone first, so that a typing mistake changes nothing.
    let sudo = |arguments: &[&str], input: String| -> Result<(bool, String), String> {
        let mut c = Command::new("/usr/bin/sudo");
        c.args(["-k", "-S", "-p", ""]).args(arguments);
        let c = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = c.spawn().map_err(|e| e.to_string())?;
        if let Some(mut pipe) = child.stdin.take() {
            let _ = pipe.write_all(input.as_bytes());
        }
        let done = child.wait_with_output().map_err(|e| e.to_string())?;
        Ok((done.status.success(), String::from_utf8_lossy(&done.stdout).trim().to_owned()))
    };
    if !sudo(&["/usr/bin/true"], format!("{password}\n"))?.0 {
        return Err("wrong password, or not an administrator: nothing was changed".into());
    }
    let (fine, said) = sudo(&["/bin/bash", "-c", SCRIPT, "imback", action], format!("{password}\n{rest}"))?;
    if fine { Ok(said) } else { Err(said) }
}

fn say(ok: bool, name: &str, text: &str) -> bool {
    println!("{}  {name}{}{text}", if ok { "ok     " } else { "MISSING" }, if text.is_empty() { "" } else { ": " });
    ok
}

fn works(line: &str) -> bool {
    run(&mut shell(line, None), SHORT).0 == Some(0)
}

fn start(b: &Before) -> bool {
    if works(&b.check) {
        return true;
    }
    let _ = run(&mut shell(&b.run, None), SHORT);
    works(&b.check)
}

pub fn on(paths: &Paths, config: &Config) -> Result<bool, String> {
    let vault = output(Command::new("/usr/bin/fdesetup").arg("status"), SHORT)?.contains("FileVault is On");
    let user = output(Command::new("/usr/bin/id").arg("-un"), SHORT)?;
    let password = ask_password()?;
    let address = config.away.heartbeat.as_deref().unwrap_or_default();
    let key = if vault { credentials(&user, &password) } else { String::new() };
    let done = as_root("on", &password, &format!("{address}\n{key}"));
    drop((password, key));
    let (said, mut ready) = match done {
        Ok(said) => (said, true),
        Err(e) if e.contains("nothing was changed") => return Err(e),
        Err(said) => (said, false),
    };
    let prepared = said.contains("prepared");
    // Kept even if something failed: `imback off` has things to put back.
    fs::write(paths.away(), if prepared || !vault { boot_id() } else { "not prepared".into() })
        .map_err(|e| e.to_string())?;
    for line in said.lines().filter(|l| *l != "prepared") {
        ready &= say(false, line, "");
    }
    if vault {
        ready &= say(
            prepared,
            "FileVault",
            if prepared { "on, and ready for one restart" } else { "not ready for a restart" },
        );
    } else {
        ready &= say(false, "FileVault", "it is off, anyone who takes this Mac can read the disk");
    }
    say(ready || !said.contains("updates:"), "macOS updates", "will not restart the Mac");
    ready &= match address {
        "" => say(false, "heartbeat", "no address in the settings, nobody tells you if the Mac is off"),
        _ => say(!said.contains("heartbeat:"), "heartbeat", "you are told if the Mac stops, or waits for its password"),
    };
    for b in &config.before {
        ready &= say(start(b), &b.name, "");
    }
    for r in &config.away.require {
        ready &= say(works(&r.check), &r.name, "");
    }
    ready &= say(works("pmset -g batt | grep -q 'AC Power'"), "charger", "");
    ready &=
        say(works("[ \"$(defaults read /Library/Preferences/com.apple.FindMyMac FMMEnabled)\" = 1 ]"), "Find My", "");
    ready &= say(
        paths.agent.exists(),
        "imback",
        if paths.agent.exists() { "starts with the session" } else { "run: imback install" },
    );
    println!(
        "\n{}",
        if ready { "Ready. You can leave." } else { "Not ready: see what is missing above, then run imback on again." }
    );
    println!("After a crash or a restart, type the password from your phone, then run imback on again.");
    Ok(ready)
}

pub fn off(paths: &Paths, config: &Config) -> Result<bool, String> {
    let was = state(paths, &boot_id());
    let password = ask_password()?;
    as_root("off", &password, "")?;
    drop(password);
    let mut fine = say(true, "macOS updates", "as before") & say(true, "heartbeat", "stopped");
    for b in &config.before {
        if let Some(stop) = &b.stop {
            fine &= say(run(&mut shell(stop, None), SHORT).0 == Some(0), &b.name, "stopped");
        }
    }
    fs::remove_file(paths.away())
        .or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e.to_string()) })?;
    if was == Away::Ready {
        println!("\nThe next start will still get past FileVault, once. Restart this Mac before you travel with it.");
    }
    Ok(fine)
}
