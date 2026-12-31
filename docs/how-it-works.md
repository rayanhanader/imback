# How it works

macOS starts `imback run` when your session opens, and again if it stops.

**Is it a start?** macOS gives each start an identifier. If it is a new one, or if the agent does not run, `imback` does this:

1. Start the `[[before]]` commands.
2. Wait for the Internet, three checks in a row. An agent opened too early stops on an error.
3. Send you a message.
4. Open the agent, or type into its tab if it is already open.
5. Wait for a real answer, run the health check, and warn you if there was no answer.

Then it checks the Internet every 15 seconds.

**Which session?** Claude Code keeps each conversation in `~/.claude/projects`. `imback` takes the most recent one with your name, and reopens it in the directory where it began.

**Does it run?** Claude Code keeps a record of each running session, with the start time of its process. After a crash, old records remain, and another program can have the same process number. So both must match.

**Did it answer?** `imback` notes the size of the conversation, gives its message, and reads what is added: the message, then an answer from the model. An error shown by Claude Code does not count.

**The message goes through a file**, `~/.local/state/imback/message.txt`. In our tests, accents typed directly into Ghostty arrived damaged.

These formats belong to Claude Code and can change without notice. Tested with version 2.1.358. If one does, `imback check` shows it.

| File | |
|---|---|
| [`recovery.rs`](../src/recovery.rs) | What to do, and in which order. No access to the Mac, so everything is tested |
| [`outage.rs`](../src/outage.rs) | Tells an outage from sleep and from a line that hesitates |
| [`claude.rs`](../src/claude.rs) | Reads the files of Claude Code |
| [`mac.rs`](../src/mac.rs) | Processes, terminal, network, messages |
| [`away.rs`](../src/away.rs), [`away.sh`](../src/scripts/away.sh) | `imback on` and `off`. The second is all that runs as administrator |
| [`update.rs`](../src/update.rs) | New versions |
| [`setup.rs`](../src/setup.rs) | Installation |
