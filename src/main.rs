use imback::{
    away,
    config::Config,
    mac::{Mac, log},
    recovery::{Guard, System, after_start},
    setup::{self, Paths},
    update::{self, Trial},
};
use std::{fs, process::ExitCode};

const HELP: &str =
    "imback: brings your coding agent back after a crash, a restart or an Internet outage, and tells you.

  imback init        write the settings to fill in: ~/.config/imback/config.toml
  imback check       what it sees now; opens nothing, sends nothing
  imback install     start with your session, now and after each restart
  imback rehearse    do everything as after a start, without restarting
  imback on          before you leave: get the Mac ready to come back alone, and say if it is
  imback off         when you are back: put the settings of macOS back
  imback update      install the latest version; it also does it by itself, once a day
  imback uninstall   remove the program, keep the settings
  imback run         what the service runs
  imback --version";

fn main() -> ExitCode {
    let command = std::env::args().nth(1).unwrap_or_default();
    let Some(home) = std::env::home_dir() else {
        eprintln!("no home directory");
        return ExitCode::FAILURE;
    };
    let paths = Paths::new(home);
    let result = match command.as_str() {
        "init" => setup::init(&paths).map(|new| {
            println!("{} {}", if new { "Fill in" } else { "Already there:" }, paths.config.display());
            true
        }),
        "check" => Config::read(&paths.config).map(|c| Mac::new(c, paths).report()),
        "install" => Config::read(&paths.config).and_then(|_| setup::install(&paths)).map(|()| {
            println!("Installed. Try it with: imback rehearse\nLog: {}", paths.log().display());
            true
        }),
        "rehearse" => setup::rehearse(&paths).map(|()| {
            println!(
                "Started, as if the Mac had just been. Allow it to control your terminal if macOS asks.\nLog: {}",
                paths.log().display()
            );
            true
        }),
        "uninstall" => setup::uninstall(&paths).map(|()| {
            println!("Removed. Your settings are still in {}", paths.config.display());
            true
        }),
        "on" => Config::read(&paths.config).and_then(|c| away::on(&paths, &c)),
        "off" => Config::read(&paths.config).and_then(|c| away::off(&paths, &c)),
        "update" => update::update(&paths)
            .and_then(|new| {
                println!("{}", new.as_ref().map_or("Up to date.".into(), |v| format!("imback {v} is installed.")));
                if new.is_some() && paths.agent.exists() { setup::restart() } else { Ok(()) }
            })
            .map(|()| true),
        // Asked to a new version before it is installed.
        "settings" => {
            Ok(match Config::read(&paths.config).or_else(|e| Config::read(&paths.good_config()).map_err(|_| e)) {
                Ok(_) => {
                    println!("ok");
                    true
                }
                Err(e) => {
                    println!("{e}");
                    false
                }
            })
        }
        "run" => run(paths),
        "--version" | "-V" => {
            println!("imback {}", env!("CARGO_PKG_VERSION"));
            Ok(true)
        }
        _ => {
            println!("{HELP}");
            Ok(matches!(command.as_str(), "" | "help" | "--help" | "-h"))
        }
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn run(paths: Paths) -> Result<bool, String> {
    let trial = update::trial(&paths);
    if let Trial::Undone(version) = &trial {
        // Stops here: macOS starts the previous version, now in place.
        log(&format!("{version} did not hold: back to the previous version"));
        return Ok(false);
    }
    let (config, mistake) = setup::settings(&paths).inspect_err(|e| log(e))?;
    let mut mac = Mac::new(config.clone(), paths.clone());
    if let Some(e) = mistake {
        log(&format!("using the last settings that worked: {e}"));
    }
    let boot = setup::boot_id();
    let new = fs::read_to_string(paths.boot()).unwrap_or_default() != boot;
    // Noted before acting: if it stops on the way, it does not announce the same start again.
    if let Err(e) = fs::write(paths.boot(), boot) {
        log(&format!("start not noted: {e}"));
    }
    let mut rest = None;
    // After an update, a closed agent was already closed.
    if new || trial == Trial::None && !mac.running() {
        rest = after_start(&mut mac, &config, setup::boot_time().filter(|_| new));
    }
    log(&format!("imback {} is watching", env!("CARGO_PKG_VERSION")));
    let mut guard = Guard::new(&mut mac, rest);
    let mut on_trial = trial != Trial::None;
    // One built by hand is not signed like the releases: macOS would take the update for another program.
    let updates = config.updates.automatic && update::signed(&paths.program, update::OURS);
    let mut next_update = mac.clock().1 + 900;
    loop {
        guard.pass(&mut mac, &config);
        mac.wait(15);
        let awake = mac.clock().1;
        if on_trial && awake > update::HEALTHY {
            update::keep(&paths);
            on_trial = false;
        }
        if updates && !on_trial && awake >= next_update && guard.quiet() {
            next_update = awake + 24 * 3600;
            match update::update(&paths) {
                Ok(None) => {}
                Ok(Some(version)) => {
                    // macOS starts the new one.
                    log(&format!("updated to {version}"));
                    return Ok(true);
                }
                Err(e) => log(&format!("not updated: {e}")),
            }
        }
    }
}
