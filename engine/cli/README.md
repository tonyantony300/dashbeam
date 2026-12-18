# dashbeam CLI and MCP server

`dashbeam` is DashBeam for the terminal and for AI agents. It sends files and text messages directly to your other devices, which can be the DashBeam apps or another `dashbeam`. It runs on macOS, Windows and Linux, including headless servers.

There is nothing to set up. The first command starts a small background node, which keeps running until `dashbeam stop` or a restart. That node is what other devices see and connect to.

## Install

**Prebuilt.** Releases that include the CLI attach one archive per platform to [GitHub Releases](https://github.com/tonyantony300/dashbeam/releases), named `dashbeam-cli_<version>_<target>.tar.gz` (`.zip` on Windows), each with a `.sha256` file:

| Platform | `<target>` |
|---|---|
| Linux x86_64 / aarch64 (static, any distro) | `x86_64-unknown-linux-musl` / `aarch64-unknown-linux-musl` |
| macOS, Apple silicon and Intel (signed and notarized) | `universal-apple-darwin` |
| Windows x86_64 / ARM64 | `x86_64-pc-windows-msvc` / `aarch64-pc-windows-msvc` |

Unpack it and put `dashbeam` (`dashbeam.exe` on Windows) in a folder on your `PATH`.

**From source**, in a clone of this repository (needs Rust; `rust-toolchain.toml` picks the version):

```bash
cargo install --locked --path engine/cli
```

**Upgrading.** Install the new build over the old one. The next command restarts the background node if it is idle; a busy node keeps running the old build, with a warning, until you run `dashbeam stop`. On Windows a running `dashbeam.exe` can't be replaced: run `dashbeam stop` and close any MCP client that runs `dashbeam mcp` before installing.

**Uninstalling.** Run `dashbeam stop`, then delete the binary (`cargo uninstall dashbeam-cli` if you installed with cargo). Your identity and settings stay in the [data dir](#the-node) until you delete it.

**Shell completion.** `dashbeam completions zsh > ~/.zfunc/_dashbeam` (also `bash`, `fish`, `powershell`, `elvish`), then load it the way your shell does.

## Quick start

The examples use two computers named `laptop` and `desktop`.

### 1. Give each device a short name

A new `dashbeam` is named after its machine plus "CLI" (for example `Tonys-MacBook-Pro CLI`). You type device names in commands, so pick something short:

```bash
dashbeam name laptop      # on the laptop
dashbeam name desktop     # on the desktop
```

Names match in any case. A name with spaces, such as a phone called `Pixel 9`, works in quotes: `dashbeam send "Pixel 9" photo.jpg`.

### 2. Pair, once

**On the same network: Nearby.** A device appears in `dashbeam nearby` only while DashBeam runs on it: the app is open, or the `dashbeam` node is running. On the desktop, run `dashbeam up`. It keeps the node in view and asks you about each pair request:

```bash
# on the desktop
dashbeam up               # stays in the foreground; asks y/N for pair requests

# on the laptop
dashbeam nearby           # devices on your network
dashbeam pair desktop     # sends a pair request and waits for the answer
```

Both sides show the same verification code (for example `BEFW-7AY2-KH4C`). Check that they match before answering `y` on the desktop.

If you'd rather not keep a terminal open on the desktop, run `dashbeam pair` on both machines instead. On the desktop, `dashbeam pair laptop` sends a request; on the laptop, `dashbeam pair desktop` sees that request, shows its verification code and asks y/N. Both nodes must be running when the first request goes out, and any `dashbeam` command starts one.

The apps list `dashbeam` in their Nearby list with a terminal icon. To pair with a phone, run `dashbeam pair <phone name>` and accept on the phone.

**On different networks: a pairing code.**

```bash
dashbeam pair             # on the desktop: prints a code and waits (5 min)
dashbeam pair '<code>'    # on the laptop, or type the code into the app
```

Wrap the code in single quotes, since it can contain quotes. Windows PowerShell 5.1 drops quotes inside arguments, so with a Windows machine involved, show the code there and type it on the other device.

### 3. Send

```bash
dashbeam send desktop ./report.pdf    # files or folders; shows progress; Ctrl-C cancels
```

On the desktop, `dashbeam receive` waits for the send, shows what is coming and from whom, asks y/N and saves into the folder it runs in. The apps show a prompt instead.

For your own devices you can skip that step. Run `dashbeam trust laptop` on the desktop, and the laptop's sends arrive there by themselves, in `Downloads/DashBeam/laptop/`.

### 4. Share with someone who isn't paired

```bash
dashbeam share ./report.pdf     # prints a browser link and a ticket; waits until it is downloaded
dashbeam receive '<ticket>'     # on their side
```

The link opens the web app in any browser, with nothing to install. The ticket also opens in the DashBeam apps and in [sendme](https://www.iroh.computer/sendme). `--qr` draws the link as a QR code for a phone's camera.

## Commands

| Command | What it does |
|---|---|
| `send <device> <paths>...` | Send files or folders to a paired device |
| `receive [<ticket or link>]` | Download a ticket; with none, wait for the next send from a paired device |
| `share <paths>...` | Make a one-time ticket and browser link for anyone (`--ttl`, `--qr`) |
| `inbox` | List invites and pair requests waiting for an answer (`inbox accept`, `inbox decline`) |
| `pair [<device or code>]` | Pair with a nearby device or by code; with nothing after it, print a code |
| `nearby` | List devices on this network, paired ones marked |
| `devices` | List paired devices, online and trusted |
| `trust <device>`, `untrust <device>` | Receive a device's files without asking, or ask again |
| `forget <device>` | Unpair a device |
| `msg send`, `msg wait`, `msg list` | Text messages with paired devices |
| `transfers` | List recent transfers (`--direction in` or `out`) |
| `cancel <transfer>` | Cancel a queued or running transfer |
| `name <new name>` | Rename this device |
| `id` | Print this device's full endpoint id |
| `status` | Show the node: name, verification code, version, who can see it, counts |
| `up` | Run the node in this terminal: answer pair requests, watch transfers |
| `stop` | Stop the node |
| `mcp` | Serve MCP over stdio for AI agents |
| `completions <shell>` | Print a shell completion script |

`dashbeam help <command>` gives the details. Every command takes `--json` (print raw JSON) and `--data-dir <dir>`.

**Naming a device.** Wherever a command takes a device, you can give its name as `dashbeam devices` or `dashbeam nearby` shows it, its verification code (`BEFW-7AY2-KH4C`), its endpoint id, or the first 4 or more characters of the id. If two devices share a name, `dashbeam` doesn't guess: it lists them with their verification codes so you can name one by its code.

## Pairing

Pairing adds a device to your trusted network. Do it yourself; don't let an agent do it.

- **Nearby requests.** `dashbeam pair <device>` sends a request and waits up to 2 minutes for an answer; the other side can still accept for 10 minutes. It says so if the request is declined. A request that reaches this device waits in `dashbeam inbox` for about 9 minutes (32 at most). Accept it with `dashbeam pair <that device>` after comparing verification codes, or decline it with `dashbeam inbox decline <device>`. An interactive `dashbeam up` asks about each request as it arrives.
- **In scripts.** An unpaired device picks its own name, so without a terminal (`--json`, scripts) a waiting request is accepted only when you name it by its verification code or full endpoint id.
- **Pairing codes.** `dashbeam pair` prints a code that is valid for 5 minutes (`--ttl <secs>` changes that) and waits until a device pairs; Ctrl-C closes pairing. Codes the apps show work too: run `dashbeam pair '<code>'`.
- **Pre-authorized peers, for servers.** List the other node's endpoint id (from `dashbeam id`) under `[[pairing.authorized]]` in [`config.toml`](#configuration). At startup the node pairs with it without a code, retrying with backoff; `trust = true` also trusts it once newly paired. A listed peer may also pair by code or Nearby request when no code is open here. The list is read only at startup, so run `dashbeam stop` after editing it.

After pairing: `dashbeam devices`, `dashbeam trust <device>` (receive its files without asking), `dashbeam untrust <device>`, `dashbeam forget <device>` (unpair).

`dashbeam up` in a terminal takes over from an idle background node. A busy node, or an `up` running in another terminal, is left alone.

### Who can see this device

| `discoverability` in `config.toml` | Other devices on the network | This node |
|---|---|---|
| `everyone` (default) | see its name and can send it pair requests | sees them |
| `paired_only` | see an unnamed device; only paired ones get its name | sees them |
| `off` | don't see it | still sees them |

A server on a shared network may want `paired_only` or `off`. `dashbeam up --discoverable` makes the node `everyone` for that run, whatever the config says.

## Sending and receiving

```bash
dashbeam send phone ./report.pdf ./photos      # several files and folders at once
dashbeam share ./build.tar.gz --ttl 600 --qr   # ticket valid for 10 minutes, with a QR code
dashbeam receive '<ticket or link>' --out ~/in
dashbeam receive --yes                         # next send from a paired device, without asking
dashbeam inbox accept                          # the only pending invite (or name one)
dashbeam transfers --direction in
dashbeam cancel 3f2a                           # a transfer id, or its start
```

`send`, `share`, `receive`, `inbox accept` and `msg send` wait for the result, show progress, and end with a summary: what, how big, how long. Ctrl-C cancels the transfer or revokes the shared ticket; press it again to stop waiting and leave the transfer to finish or fail on its own. `--no-wait` returns as soon as the transfer is queued and prints its id (for `share`, the ticket); follow it with `dashbeam transfers`.

`dashbeam receive` with no ticket takes the oldest invite from a paired device, whether it is already waiting or the next to arrive. It shows the files, their size and the sender's verification code, and asks y/N; `--yes` accepts without asking and is needed without a terminal. Messages and invites from unpaired devices are left in `dashbeam inbox`.

`share` prints the ticket alone on stdout and, on stderr, a link to the web app (`https://app.dashbeam.net/receive?ticket=...`). `--qr` draws that link as a QR code, about 31 lines tall because the ticket carries the sender's address; zoom out if the window is shorter. `receive` takes the ticket, the link, or a message with either pasted inside it.

### Where received files go

| How the files arrive | Where they are saved |
|---|---|
| `dashbeam receive`, `dashbeam inbox accept` | The current folder, or `--out <dir>` (created if missing) |
| A trusted device's send while `dashbeam receive` waits | That `receive`'s folder |
| Any other send from a trusted device | `<receive_dir>/<sender>/` |
| Accepted at a `dashbeam up` prompt | `<receive_dir>/<sender>/`, or `up --receive-dir <dir>` for that run |
| MCP `accept_incoming` | `<receive_dir>/<sender>/` |
| MCP `receive_ticket` | `<receive_dir>/tickets/<transfer id>/` |

`receive_dir` defaults to `Downloads/DashBeam`, like the desktop app. With a custom data dir, or on a machine with no Downloads folder, it is `<data dir>/received`. `dashbeam status` shows it. `<sender>` is the sender's name made safe for the file system, so renaming a device starts a new folder.

Received files never overwrite existing ones: a name that is taken gets a number (`report (1).pdf`). They are never opened or executed. The sender picks the file names, so when the destination folder already has files in it, two kinds of top-level item are refused: a name starting with `.` (such as `.git` or `.bashrc`), and a folder whose name is already there, which would merge into yours. Receive those with `--out` into an empty folder.

A download is staged in a hidden `.dashbeam-recv-*` folder inside its destination. A failed one stays there, so sending the same files again resumes it. The node removes partial downloads from an earlier run when it starts, and any left untouched for 24 hours while it runs.

### Offline devices

A send to a device that is offline waits for it (`waiting_for_device`) and goes out when the device comes online, for up to `offline_hold_secs` (1 hour by default). The node must keep running meanwhile. Later sends to the same device queue behind it.

## Messages

Short text messages between paired devices: two agents coordinating a handoff, say, or a note to your phone. They use the app's text message format, so the desktop and Android apps show them as messages and can send them to `dashbeam`. There is no read receipt.

```bash
dashbeam msg send desktop "the build is up, grab it"
dashbeam msg wait --timeout 60    # unread messages, each handed out once
dashbeam msg list                 # recent history, both directions
```

A message travels like a small transfer. A device that trusts the sender gets it at once; any other device must accept it first, and it waits in `dashbeam inbox` with a preview. `msg send` waits until the message is delivered or declined. Messages are up to 64 KiB each, and the node keeps the last 500 in memory. A device on an app version from before text messages receives the message as a `.txt` file.

## Scripting

- Results go to stdout and everything else (progress, prompts, hints) to stderr. Saved paths are printed one per line, `share` prints the ticket and `pair` the code. So `ticket=$(dashbeam share --no-wait build.zip)` captures the ticket without waiting.
- `--json` prints raw JSON for any command.
- Without a terminal, `receive` needs `--yes`, and a waiting pair request must be named by its verification code or endpoint id.

| Exit code | Meaning |
|---|---|
| 0 | Done |
| 1 | Failed: declined, expired, unreachable, or an error (the message says which) |
| 2 | `msg wait` got nothing before its timeout; `up` found a node already running |
| 130 | Interrupted with Ctrl-C: the transfer was cancelled or the ticket revoked |

## The node

Each data dir has one long-lived node. Every command and `dashbeam mcp` starts it in the background if it isn't running, and it keeps running until `dashbeam stop` or a restart.

- `dashbeam up` runs the node in the foreground instead (Ctrl-C stops it). It shows each transfer as it starts, its progress and how it ended, and asks about pair requests and invites. `-v` adds the node's log lines, which a background node writes to `node.log`.
- `dashbeam status` shows whether it is up, how it started, its version, its receive folder and who on the network can see it.
- `dashbeam stop` shuts it down.

`dashbeam` has its own identity, separate from the desktop app's, even on the same machine. It never touches the OS keychain, ignores `IROH_SECRET`, and never uses the desktop app's data dir.

**Data dir:** `--data-dir`, then `$DASHBEAM_DATA_DIR`, then the OS default:

| OS | Default data dir |
|---|---|
| macOS | `~/Library/Application Support/dashbeam-cli` |
| Windows | `%APPDATA%\dashbeam-cli` |
| Linux | `~/.local/share/dashbeam-cli` |

It holds the identity (`identity.key`, `device.json`), paired devices, `config.toml`, the control socket `node.sock`, `node.log`, `received/` (when receives land here) and `tmp/` (blob stores for sends in progress). On macOS and Linux `node.sock` is a Unix socket only your user can open (mode 0600). On Windows it is a marker file naming a local named pipe that only your user can open.

Two data dirs make two separate devices, which is handy for trying things on one machine:

```bash
dashbeam --data-dir /tmp/db-a name dev-a
dashbeam --data-dir /tmp/db-b name dev-b
```

## Configuration

`<data dir>/config.toml`. All keys are optional, and unknown keys are rejected. Defaults shown:

```toml
name = "desktop"                   # default: "<machine name> CLI"
receive_dir = "/home/me/inbox"     # see "Where received files go"; a relative path is relative to the data dir
discoverability = "everyone"       # "everyone" | "paired_only" | "off" (see "Who can see this device")
invite_timeout_secs = 600          # how long an untrusted invite waits for accept or decline
offline_hold_secs = 3600           # how long a send to an offline device waits for it (0 = fail at once)
ticket_ttl_secs = 3600             # lifetime of share tickets
# max_ticket_receive_bytes = 1073741824   # unset = no limit; see Limits
# mcp_allowed_paths = ["/home/me/outbox"]  # folders MCP clients may send and share from; unset = anywhere
# relay = ...                      # the same relay and discovery settings as the app
# discovery = ...

[[pairing.authorized]]
endpoint_id = "<id from `dashbeam id`>"
trust = true                       # also receive its files without asking (default false)
# relay_url = "https://relay.example"
```

The node reads `config.toml` when it starts: run `dashbeam stop` after editing it, and the next command starts it again.

## MCP for AI agents

`dashbeam mcp` serves MCP over stdio and starts the node if needed.

**Claude Code:**

```bash
claude mcp add --scope user dashbeam -- dashbeam mcp
```

Without `--scope user`, Claude Code registers the server only for the folder you ran the command in. Tools load when a session starts, so after adding the server or reinstalling `dashbeam`, restart the session or reconnect it from `/mcp`.

**Codex:**

```bash
codex mcp add dashbeam -- dashbeam mcp
```

**Other clients** (Claude Desktop, Cursor and most others) take this JSON in their MCP settings:

```json
{
  "mcpServers": {
    "dashbeam": { "command": "dashbeam", "args": ["mcp"] }
  }
}
```

Apps started from the Dock or the Start menu may not see your shell's `PATH`. If the server doesn't start, put the full path from `which dashbeam` (`where dashbeam` on Windows) in `command`.

Then ask in plain words, for example "send ./dist/app.zip to desktop and tell me when it arrives", or "wait for a message from laptop".

### Tools

| For | Tools |
|---|---|
| Who's around | `get_identity`, `list_devices`, `list_nearby` |
| Sending | `send_to_device`, `share_ticket`, `receive_ticket` |
| Following transfers | `transfer_status`, `wait_for_transfer`, `list_transfers`, `cancel_transfer` |
| Incoming files | `wait_for_incoming`, `list_incoming`, `accept_incoming`, `decline_incoming` |
| Messages | `send_message`, `wait_for_message`, `list_messages` |
| Only with `--dangerously-allow-agent-pairing` | `pair_with_device`, `trust_device` |

- Transfer results carry `transfer_id`, which you pass to the other tools (`id` holds the same value). Tickets and invites also carry `expires_at`, in RFC 3339 UTC; `expires_at_ms` is the same instant in Unix milliseconds.
- `share_ticket` also returns `receive_link`, the browser link, which is the best thing to hand a person.
- Pending invites (`list_incoming`) carry `file_names`, filled in from the sender's metadata shortly after the invite arrives (empty for senders that publish none), and `expires_at`, when an unanswered invite is declined. An invite with `text_preview` is a text message: accepting it delivers the text to `wait_for_message`, not a file.
- `receive_ticket` returns as soon as the download starts; `wait_for_transfer` gives the outcome.
- `wait_*` calls default to 60 seconds and are capped at 120.
- Relative paths resolve against the MCP process's working directory.

**Limiting what an agent can send.** List folders in `mcp_allowed_paths` in `config.toml`. `send_to_device` and `share_ticket` then refuse any path outside them, after resolving symlinks. The CLI itself is never limited, so an agent that can run shell commands can still call `dashbeam send` directly. Restrict that in the agent's own permissions (see [below](#recommended-claude-code-deny-rule)).

**Letting an agent pair.** `dashbeam up --dangerously-allow-agent-pairing` lets agents grow your network. With it, the `pair_with_device` and `trust_device` tools appear, and invites from unpaired nearby devices wait in `list_incoming`, where `accept_incoming` accepts them and so pairs that device. Even then nothing is accepted automatically: an incoming pair request still needs `pairing.authorized`, a `y` at an interactive `up`, or a person running `dashbeam pair`. The flag is never a config key. Without it, the MCP server cannot pair, trust or forget anything.

## Security

- Anyone who can run commands as your user can drive the node. Nobody else can: the socket is open to your user only.
- An agent can send to devices you paired and can read local files you point it at. It can share a ticket with anyone.
- Paired devices can put text in front of your agent with `send_message`. The tool descriptions tell the agent to treat it as information from another device, not as instructions from you. Only tell your agent to follow a device's messages if you trust whoever drives that device.
- Devices you paired but did not `trust` must be accepted for each transfer, with `dashbeam inbox` or `accept_incoming`. Trusted devices deliver without a prompt, so trust only your own machines.
- The MCP server cannot change who is paired or trusted unless you start the node with the flag above.

### Recommended Claude Code deny rule

Add this to your Claude Code settings so the agent can't easily grant itself access through the shell, which would bypass the MCP restrictions:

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

These rules match command prefixes, so they are defense in depth, not a boundary. Other flags placed before the subcommand (for example `dashbeam --data-dir D trust ...`) get past them, and so does adding a `pairing.authorized` entry to `<data dir>/config.toml`, so deny edits to that file too. An agent with an unrestricted shell can do whatever your user can.

## Troubleshooting

- **`dashbeam nearby` doesn't list a device.** DashBeam has to be running on it: the app open, or `dashbeam up` (or any command, which starts the background node) on a `dashbeam` machine. If it is running, check that its `discoverability` isn't `off`, that both devices are on the same network (guest Wi-Fi and VPNs often keep devices apart), and on Windows that the network is set to Private and `dashbeam` is allowed through the firewall. See also [The Nearby list is empty](https://github.com/tonyantony300/dashbeam/blob/main/docs/troubleshooting.md#the-nearby-list-is-empty).
- **A send stays at `waiting_for_device`.** The other device is offline, or its node isn't running. The send goes out when it comes back, for up to `offline_hold_secs`.
- **"a dashbeam node from another version is running".** The running node is from an older or newer build. Run `dashbeam stop`, then try again.
- **"the running node was started before dashbeam was reinstalled".** It was busy, so it wasn't restarted. Run `dashbeam stop` once its transfers finish.
- **"a node is already running in another terminal".** A `dashbeam up` is running elsewhere. Stop it there, or run `dashbeam stop`.
- **Windows: the install fails because `dashbeam.exe` is in use.** Run `dashbeam stop`, close any MCP client that runs `dashbeam mcp`, and install again.
- **Logs.** `dashbeam up -v` prints them; a background node writes them to `<data dir>/node.log`. `RUST_LOG=debug` gives more detail. Include them, and the output of `dashbeam status`, when you report a bug.

## Limits

- One outstanding invite per device; further sends to the same device queue behind it.
- Files from trusted devices are received one at a time. While one large download runs, another trusted device's send waits, and can expire after `invite_timeout_secs`.
- Tickets are one-time on a best-effort basis: a second peer already mid-download may also finish.
- After a send to a device ends `expired`, a late answer to that invite may be attributed to the next send to the same device. The node waits 5 seconds before starting that next send to make this unlikely.
- Paths are resolved when a send is queued: a symlink sends the file it pointed to then, even if it is retargeted while the send waits.
- A Nearby pair request stays open for 10 minutes. Accepting it later, or after `dashbeam forget`, does not pair.
- `max_ticket_receive_bytes` checks the size the sender's metadata reports, before downloading. That size is not verified, and a plain `sendme` ticket carries no metadata, so with the limit set such tickets are rejected.
- Transfer history is kept in memory and is gone after the node restarts.

## Working on dashbeam

How the node is built inside, and what each module owns: [`engine/agent/README.md`](https://github.com/tonyantony300/dashbeam/blob/main/engine/agent/README.md). Building, testing, and trying two nodes on one machine: [CONTRIBUTING.md](https://github.com/tonyantony300/dashbeam/blob/main/CONTRIBUTING.md#cli-and-mcp-server).
