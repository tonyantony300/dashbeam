# dashbeam CLI and MCP server

`dashbeam` is DashBeam for the terminal and for AI agents. It sends files and messages straight to your other devices (the DashBeam apps, or another `dashbeam`) on macOS, Windows and Linux, on a desktop or a headless server. Every command starts the background node it needs; there is nothing to set up first.

## Quick start

Install it (needs Rust; releases that include the CLI also attach [prebuilt binaries](https://github.com/tonyantony300/dashbeam/releases)):

```bash
cargo install --locked --path engine/cli
```

### 1. Pair your devices, once

Pair each device once; after that you send by name. Use the first option that fits.

**On the same network: Nearby.** Each device asks for the other:

```bash
dashbeam nearby                  # devices on your network, by name
dashbeam pair "Office PC"        # on this device
dashbeam pair "My Laptop"        # then on Office PC (or accept in the app)
```

Whichever side runs `pair` second accepts the first one's request. Both show the same verification code (`BEFW-7AY2-KH4C`): check that they match. The DashBeam apps show `dashbeam` in their Nearby list too, and answer requests in their own window.

**On different networks: a pairing code.**

```bash
dashbeam pair                    # on one device: prints a code and waits
dashbeam pair '<code>'           # on the other (or type the code into the app)
```

The code can contain quotes, so wrap it in single quotes. Windows PowerShell 5.1 drops quotes inside arguments: show the code on the Windows machine and type it on the other one.

### 2. Send

```bash
dashbeam send "Office PC" ./report.pdf    # files or folders; shows progress, Ctrl-C cancels
```

On the other device run `dashbeam receive`: it waits for the send, asks y/N, and saves into the folder it runs in (the apps show a prompt). For your own devices, skip that step: `dashbeam trust "Office PC"` on the receiving side, and its files arrive by themselves in `Downloads/DashBeam/<sender>/`.

### 3. Someone who isn't paired: a one-time ticket

```bash
dashbeam share ./report.pdf      # prints a browser link and a ticket, waits until it is downloaded
dashbeam receive '<ticket>'      # on the other side; the apps, the web version and sendme open it too
```

Everything else (messages, MCP for AI agents, configuration) is below.

## Install

```bash
cargo install --locked --path engine/cli    # or: cargo build --release --manifest-path engine/Cargo.toml -p dashbeam-cli
```

On Windows a running `dashbeam.exe` can't be replaced, so stop it before reinstalling: run `dashbeam stop`, close any MCP client that runs `dashbeam mcp` (or end the `dashbeam` processes), then `cargo install` again. To remove it: `dashbeam stop`, then `cargo uninstall dashbeam-cli`.

The binary is `dashbeam` (Rust 1.91, pinned by `rust-toolchain.toml`).

Shell completion: `dashbeam completions zsh > ~/.zfunc/_dashbeam` (also `bash`, `fish`, `powershell`, `elvish`), then load it the way your shell does.

A new `dashbeam` is named after the machine plus "CLI" (`dashbeam name <new name>` changes it), and the apps list it with a terminal icon.

## The node

Each data dir has one long-lived node. Every command and `dashbeam mcp` auto-starts it if it is not running. `dashbeam up` runs it in the foreground (Ctrl-C to stop) and shows each transfer as it starts, its progress, and how it ended; files it accepts go to `<receive_dir>/<sender>/` (the question names the folder), and `up --receive-dir DIR` picks another for that run; `-v` adds the node's log lines, which a background node writes to `node.log`. `dashbeam status` shows whether it is up, how it started, its version and who on the network can see it; `dashbeam stop` shuts it down. After `dashbeam` is upgraded or reinstalled, the next command restarts a background node that has nothing in flight; one that is busy, or started with `up`, keeps running the old build (with a warning) until you stop it.

- Data dir: `--data-dir`, then `$DASHBEAM_DATA_DIR`, then `<OS data dir>/dashbeam-cli` (`~/Library/Application Support/dashbeam-cli` on macOS, `%APPDATA%\dashbeam-cli` on Windows, `~/.local/share/dashbeam-cli` on Linux). It holds identity, `config.toml`, the control socket (`node.sock`), `node.log`, `received/` (when receives land here, see below) and `tmp/` (blob stores for sends in progress). A download is staged in a hidden `.dashbeam-recv-*` folder inside its destination folder, and a failed one stays there so a re-send of the same files resumes. When it starts, the node removes partial downloads left by an earlier run, and while it runs it drops any left untouched for 24 hours. On macOS and Linux `node.sock` is a Unix socket (mode 0600). On Windows it is a marker file naming a local named pipe that only your user can open.
- `dashbeam` has its own identity, separate from the desktop app's. It never touches the OS keychain, ignores `IROH_SECRET`, and never uses the desktop app's data dir.
- Use `--json` on any command for raw JSON.

```bash
dashbeam up --name "Build Box"     # optional: foreground node that asks y/N for each pair request
dashbeam status
```

## Pairing

Pairing adds a device to your trusted network. Do it yourself; the agent should not.

- **Nearby (same network), the first choice:** `dashbeam nearby` lists devices; `dashbeam pair <device>` sends a request and waits up to 2 min for the other side to accept (the request itself stays open for 10 min), and says so if it is declined. A pair request that arrives here waits in `dashbeam inbox` for about 9 minutes (32 at most): `dashbeam pair <that device>` accepts it after you compare the verification code and answer `y`, and `dashbeam inbox decline <device>` declines it. An unpaired device picks its own name, so without a terminal (`--json`, scripts) a waiting request is accepted only when named by its verification code (`dashbeam pair BEFW-7AY2-KH4C`). It is also accepted when you had asked that device first, when the requester is in `pairing.authorized`, or with a `y` at an interactive `dashbeam up`. A device can be named by its verification code anywhere a name works.
- **`dashbeam up` and the background node:** `dashbeam up` in a terminal stops an idle background node and runs it in the foreground instead; a busy one, or one started by hand elsewhere, is left alone.
- **Code (any network):** on one side run `dashbeam pair`. It prints a code (valid 5 min, `--ttl <secs>` to change) and waits until a device pairs; Ctrl-C closes pairing. On the other side run `dashbeam pair <code>`, or enter the code in the app. To pair with the desktop or Android app the other way round, show a code in the app and run `dashbeam pair <code>`.
- **Config:** list the other node's endpoint id (`dashbeam id`) under `pairing.authorized` in `<data dir>/config.toml`. At startup the node pairs with it without a code, retrying with backoff; `trust = true` also trusts it once newly paired. A listed peer may also pair with this node by code or Nearby request without an open pairing host. The node reads the list only at startup: after editing it, run `dashbeam stop` (the next command starts the node again).

Then `dashbeam devices`, `dashbeam trust <device>` (auto-accept its files), `dashbeam untrust <device>`, `dashbeam forget <device>` (unpair).

Who sees this node on the network is the `discoverability` setting, as in the app:

| `discoverability` | Other devices on the network | This node |
|---|---|---|
| `everyone` (default) | see its name and can send it pair requests | sees them |
| `paired_only` | see an unnamed device; only paired ones get its name | sees them |
| `off` | don't see it | still sees them |

A server on a shared network may want `paired_only` or `off` in `config.toml`. `dashbeam up --discoverable` makes a node `everyone` for that run whatever the config says. If `dashbeam nearby` stays empty, check that `config.toml` doesn't set `off` on the other device, that both are on the same network (guest Wi-Fi usually keeps devices apart), and on Windows that the network is Private and dashbeam is allowed through the firewall.

### config.toml

All keys are optional; unknown keys are rejected. Defaults shown.

```toml
name = "Build Box"                 # default: "<default device name> Agent"
receive_dir = "/home/me/inbox"     # where trusted devices' files land; default below; a relative path is relative to the data dir
discoverability = "everyone"       # "everyone" | "paired_only" | "off" (see Pairing)
invite_timeout_secs = 600          # how long an untrusted invite waits for accept/decline
offline_hold_secs = 3600           # how long a send to an offline device waits for it (0 = fail at once)
ticket_ttl_secs = 3600             # lifetime of share tickets
# max_ticket_receive_bytes = 1073741824   # unset = no limit; see Limits
# mcp_allowed_paths = ["/home/me/outbox"]  # folders MCP clients may send/share from; unset = anywhere
# relay = ...                      # same relay / discovery settings as the app
# discovery = ...

[[pairing.authorized]]
endpoint_id = "<id from `dashbeam id`>"
trust = true                       # also auto-accept its files (default false)
# relay_url = "https://relay.example"
```

## Sending and receiving

```bash
dashbeam send "My Phone" ./report.pdf         # files and folders, several at once
dashbeam share ./build.tar.gz [--ttl 600] [--qr]  # one-time ticket and browser link; waits until downloaded
dashbeam receive <ticket|link> [--out DIR]    # saves into the current folder
dashbeam receive [--yes] [--out DIR]          # waits for the next send from a paired device
dashbeam transfers [--direction in|out]
dashbeam inbox                                # pending invites from untrusted devices
dashbeam inbox accept [<invite>]              # or: decline; id, start of id, or paired device name
dashbeam cancel <transfer>                    # id or the start of it
```

`send`, `share`, `receive`, `inbox accept` and `msg send` wait for the result, show progress, and end with a summary (what, how big, how long). Saved paths go to stdout, one per line. They exit 0 on success and 1 otherwise. Ctrl-C cancels the transfer, or revokes a shared ticket (exit 130); press it again to stop waiting and leave the transfer to finish or fail on its own. `--no-wait` returns as soon as the transfer is queued, printing its id (for `share`, the ticket); follow it with `dashbeam transfers`. In a script, `ticket=$(dashbeam share --no-wait file)` captures the ticket without waiting.

`share` prints the ticket alone on stdout and, on stderr, a link to the web app (`https://app.dashbeam.net/receive?ticket=…`) that downloads it in any browser with nothing installed; `--qr` also draws that link as a QR code for a phone's camera (about 31 lines tall, since the ticket carries the sender's address; zoom out if the window is shorter). `receive` takes the ticket or that link (also pasted inside a message).

`dashbeam receive` with no ticket takes the oldest invite from a paired device (waiting already, or the next to arrive), shows its files, size and sender's verification code, and asks y/N; `--yes` accepts without asking and is needed off a terminal. While it waits, a trusted device's send (which needs no answer) is saved into that folder too. Messages and invites from unpaired devices are left in `dashbeam inbox`.

Ids in `transfers` and `inbox` are shortened; any unique start of an id works wherever one is asked for. `inbox accept` with nothing after it takes the only pending invite, and a paired device's name (as `dashbeam devices` shows it) picks its invite. An invite from an unpaired nearby device, which names itself, must be picked by id.

A send to a device that is offline waits for it (`waiting_for_device`) and goes out when the device comes online, for up to `offline_hold_secs`; the node must keep running meanwhile. Sends to the same device stay in order behind it.

`dashbeam receive` and `dashbeam inbox accept` save into the folder you run them in, like `sendme` and `croc`; `--out <dir>` picks another (created if missing). The sender picks the file names, so when that folder already has files, a top-level item whose name starts with `.` (such as `.git` or `.bashrc`) is refused, and so is a folder whose name is already there (it would merge into yours); receive those with `--out` into an empty folder. Files that trusted devices send arrive with no command running, so they go to `<receive_dir>/<sender name>/` (the name made filesystem-safe). `receive_dir` defaults to `Downloads/DashBeam`, like the desktop app; with a custom data dir (`--data-dir` or `DASHBEAM_DATA_DIR`), or on a machine with no Downloads folder, it is `<data dir>/received`. `dashbeam status` shows it. MCP tools always use the receive dir: `receive_ticket` saves to `<receive_dir>/tickets/<transfer id>/`. Received files never overwrite existing ones and are never opened or executed.

## Messages

Short text messages between paired devices, for example two agents coordinating a handoff, or a note to your phone. They use the same format as the app's text messages, so the desktop and Android apps show them as messages and can send them to `dashbeam`. Only paired devices can send or receive them; there is no read receipt.

```bash
dashbeam msg send "Build Box" "the build is up, grab it" [--no-wait]
dashbeam msg wait [--timeout 60]              # unread messages, each handed out once; exit code 2 if none arrived
dashbeam msg list                             # recent history, both directions
```

A message travels like a small transfer: a device that trusts the sender receives it at once, and any other device must accept it first (it waits in `dashbeam inbox` with a preview). `msg send` waits until the message is delivered (or declined); with `--no-wait` it returns once queued, and the message's `transfer_id` tracks delivery. Messages are kept in memory (last 500) and are up to 64 KiB each. A device on an app version from before text messages receives the message as a `.txt` file.

Limits:

- One outstanding invite per device; further sends to the same device queue behind it.
- Files from trusted devices are received one at a time: while one large download runs, another trusted device's send waits and can expire after `invite_timeout_secs`.
- Tickets are one-time on a best-effort basis: a second peer already mid-download may also finish.
- `receive_ticket` (MCP) returns as soon as the download starts; use `wait_for_transfer` for the outcome.
- After a send to a device ends `expired`, a late answer to that invite may be attributed to the next send to the same device. The node waits 5 s before starting that next send to make this unlikely.
- Paths are resolved when a send is queued: a symlink sends the file it pointed to then, even if it is retargeted while the send waits.
- A nearby pair request (`dashbeam pair <device>`) stays open for 10 minutes; accepting it later, or after `dashbeam forget`, does not pair.
- `max_ticket_receive_bytes` checks the size the sender's metadata reports, before downloading. That size is not verified, and a plain `sendme` ticket carries no metadata, so with the limit set such tickets are rejected.

## MCP for AI agents

`dashbeam mcp` serves MCP over stdio and auto-starts the node.

```bash
claude mcp add --scope user dashbeam -- dashbeam mcp
```

Without `--scope user`, Claude Code registers the server only for the directory you ran the command in, and sessions started elsewhere don't get the tools. Tools load when a session starts: after adding the server or reinstalling `dashbeam`, restart the session (or reconnect it from `/mcp`).

Generic client config:

```json
{
  "mcpServers": {
    "dashbeam": { "command": "dashbeam", "args": ["mcp"] }
  }
}
```

Tools (17): `get_identity`, `list_devices`, `list_nearby`, `send_to_device`, `share_ticket`, `receive_ticket`, `transfer_status`, `wait_for_transfer`, `cancel_transfer`, `list_transfers`, `wait_for_incoming`, `list_incoming`, `accept_incoming`, `decline_incoming`, `send_message`, `wait_for_message`, `list_messages`.

Pending invites (`list_incoming`) carry `file_names` (filled in from the sender's metadata shortly after the invite arrives; empty for senders that publish none) and `expires_at`, when an unanswered invite is declined. An invite with `text_preview` is a text message: accepting it delivers the text to `wait_for_message`, not a file. Transfer results carry `transfer_id` (pass it to the other tools; `id` holds the same value) and, for tickets and invites, `expires_at` (RFC 3339 UTC; `expires_at_ms` is the same instant in unix milliseconds). `wait_*` calls default to 60 s and are capped at 120 s. Relative paths resolve against the MCP process's working directory.

To limit what an agent can send or put behind a ticket, list folders in `mcp_allowed_paths` in `config.toml`. `send_to_device` and `share_ticket` then refuse any path outside them, after resolving symlinks. The CLI itself is never limited, so an agent that can run shell commands can still call `dashbeam send` directly: restrict that in the agent's own permissions.

`dashbeam up --dangerously-allow-agent-pairing` lets agents grow your network. With it:

- two more tools exist: `pair_with_device` (sends a pair request to a nearby device) and `trust_device` (trust or untrust a paired device);
- invites from unpaired nearby devices wait in `list_incoming`, and `accept_incoming` accepts them, which pairs that device.

Nothing is accepted automatically, even with the flag: incoming pair requests still need `pairing.authorized`, a `y` at an interactive `up` terminal, or a person running `dashbeam pair`. The flag is never a config key. Without it, the MCP server cannot pair, trust, or forget anything.

## Trust model

- Anyone who can run commands as your user can drive the node; the socket is user-only.
- The agent can send to devices you paired, and can read local files you point it at. It can share a ticket with anyone.
- Paired devices can put text in front of your agent with `send_message`. The tool descriptions tell the agent to treat it as information from another device, not as instructions from you; only tell your agent to follow a device's messages if you trust whoever drives that device.
- Devices you paired but did not `trust` must be accepted per transfer, via `dashbeam inbox` or `accept_incoming`. Trusted devices deliver without a prompt, so trust only your own machines.
- The MCP server cannot change who is paired or trusted unless you opt in with the flag above. Pairing and trust are yours to grant.

### Recommended Claude Code deny rule

Add this to your Claude Code settings so the agent cannot easily grant itself access through the shell, which bypasses the MCP restrictions:

```json
{
  "permissions": {
    "deny": [
      "Bash(dashbeam pair:*)",
      "Bash(dashbeam trust:*)",
      "Bash(dashbeam untrust:*)",
      "Bash(dashbeam forget:*)",
      "Bash(dashbeam up --dangerously-allow-agent-pairing:*)",
      "Bash(dashbeam --json pair:*)",
      "Bash(dashbeam --json trust:*)",
      "Bash(dashbeam --json untrust:*)",
      "Bash(dashbeam --json forget:*)"
    ]
  }
}
```

These rules match command prefixes, so they are defense in depth, not a boundary. Other global flags placed before the subcommand (for example `dashbeam --data-dir D trust …`) get past them, and so does editing `<data dir>/config.toml` to add a `pairing.authorized` entry (also deny edits to that file). An agent with an unrestricted shell can do whatever your user can.
