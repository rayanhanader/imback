<h1 align="center">imback</h1>
<p align="center"><b>Your Mac crashes at 3 a.m. At 3:01, your coding agent is back at work, and you know it.</b></p>

<p align="center">
  <a href="https://github.com/rayanhanader/imback/releases"><img alt="Latest release" src="https://img.shields.io/github/v/release/rayanhanader/imback?label=release"></a>
  <a href="https://github.com/rayanhanader/imback/actions/workflows/ci.yml"><img alt="Tests" src="https://github.com/rayanhanader/imback/actions/workflows/ci.yml/badge.svg"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-green"></a>
  <img alt="macOS" src="https://img.shields.io/badge/platform-macOS-lightgrey">
</p>

You leave a Mac at home with an agent that works while you are away. Then it runs out of memory, restarts for an update, or the box drops the Internet. Everything stops, and you find out days later.

`imback` is a small program that starts with your session:

| What happens | What it does |
|---|---|
| **The Mac starts again**, after a crash, a power cut or an update | Waits for the Internet, tells you, reopens **the same conversation** in your terminal, and asks the agent to pick up where it was |
| **The Internet drops**, then comes back | Tells you from when to when, and asks the agent to check what was interrupted |
| **The agent does not answer** | Tells you once, and keeps trying, about every half hour |

It does not stop at opening a tab. It reads the conversation until the model has **really answered**, never opens the same session twice, and never types while the agent is working, waiting for your choice, or while you are using its tab.

It is about 1,700 lines of Rust, uses around 10 MB of memory, and has no telemetry.

## Install

You need a Mac with Apple silicon or Intel, and [Claude Code](https://code.claude.com). [Another agent](docs/configuration.md#another-agent) works too, with fewer checks.

```bash
curl -fsSL https://raw.githubusercontent.com/rayanhanader/imback/main/scripts/install.sh | bash
```

It downloads the latest release, checks it, and puts it in `~/.local`. Nothing starts yet. Then:

1. **Fill in the settings**, at least the name of your session, in `~/.config/imback/config.toml`.
2. **Check:** `imback check` shows what it would open. It opens and sends nothing.
3. **Start it**, with your agent already open: `imback install`. From now on, it starts with your session.
4. **Rehearse:** `imback rehearse` does everything as after a restart, without the restart. macOS asks whether `imback` may control your terminal: **accept now, while you are in front of the Mac.** Nobody will be there to click later.

<details><summary>Build it yourself</summary>

With [Rust](https://rustup.rs) 1.95 or newer:

```bash
cargo install --git https://github.com/rayanhanader/imback
imback init
```

</details>

## Before you leave, and when you are back

```bash
imback on      # before you leave: asks for your password, gets the Mac ready, and tells you if it is
imback off     # when you are back: puts everything back as it was
```

A Mac with FileVault stops at each start until someone types the password, before Wi-Fi even works. `imback on` gives it the key **for its next start only**. It then gets past FileVault alone, joins the Wi-Fi and waits at the login window, where you type the password from your phone with a remote desktop. We tried it with [Chrome Remote Desktop](https://remotedesktop.google.com/access), from an iPhone, after holding the power button, after a crash of the display and after running out of memory.

| | `on` | `off` |
|---|---|---|
| FileVault | Stays on. Ready for one restart | Stays on |
| Automatic macOS updates | Off | As before |
| [Your commands](docs/configuration.md#before), such as `awake` | Started | Stopped |
| [Heartbeat](docs/configuration.md#away) | On: you get an alert when the Mac waits for its password, and when it is off or offline | Off |

It changes nothing else, and never writes your password anywhere. After each crash or restart, run `imback on` again: the message you receive reminds you.

**While it is on, the Mac is a little less protected.** If someone takes it and starts it, it gets past FileVault to the login window, though not further without your password. So turn it on where you leave the Mac, not on the way there, and restart the Mac after `imback off`.

## What it cannot do

- **Ghostty is what we use every day.** Terminal is supported, but has been tried much less: rehearse, and [tell us](https://github.com/rayanhanader/imback/issues) what happens.
- **A frozen Mac stays frozen.** It cannot press the power button.
- **It cannot tell you itself that the Mac is off or offline.** A service that expects a sign of life does, such as [Healthchecks](https://healthchecks.io), with the [heartbeat](docs/configuration.md#away).
- **The program is not notarized by Apple.** The script above works, but a copy downloaded with a browser is blocked by macOS.

## Updates

Nothing to do: once a day, `imback` installs the latest release, only if it is signed with the same certificate. macOS then sees the same program, and keeps its permissions. If the new version does not hold, the previous one comes back. [You can turn it off](docs/configuration.md#updates).

## How to be told

Without settings, you get a macOS notification, which is only useful in front of the Mac. Any command that sends a message will do:

```toml
[notify]
command = 'curl -fsS -d "$1" https://ntfy.sh/your-own-secret-topic'
```

With [Erudi Phone](https://github.com/erudi-app/erudi-phone), it is an iMessage, and you can answer the agent. [All the settings](docs/configuration.md) are on one page, and [this example](examples/ghostty-erudi-phone.toml) uses most of them.

## Documentation

[Settings](docs/configuration.md) · [How it works](docs/how-it-works.md) · [Contribute](CONTRIBUTING.md) · [Changelog](CHANGELOG.md)

[MIT](LICENSE)
