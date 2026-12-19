# Contributing to DashBeam

Thank you for your interest in contributing. This guide covers how to set up the project, how it is laid out, how to test a change, and how to get it merged.

New here? The friendliest start is our [Discord](https://discord.gg/xwb7z22Eve): say hi and what you'd like to work on. Before opening an issue, search the [existing ones](https://github.com/tonyantony300/dashbeam/issues).

## Development setup

**Prerequisites:**

- [rustup](https://rustup.rs). `rust-toolchain.toml` pins Rust 1.91, and rustup installs it on the first build.
- Node.js 20.19+ or 22.12+ (24 recommended, see `.nvmrc`) and pnpm 10+.
- The [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS, for the desktop and mobile apps. The web app and the CLI don't need them.

```bash
git clone https://github.com/tonyantony300/dashbeam.git
cd dashbeam
pnpm install
```

### Desktop

```bash
pnpm tauri dev
```

Production build, without the installer packaging:

```bash
pnpm tauri build --no-bundle
```

### Web

The browser version runs the engine as WebAssembly, so build that first:

```bash
pnpm build:wasm
pnpm dev:web          # http://localhost:3000
```

Production web build:

```bash
pnpm build:web
pnpm preview:web
```

### Android

Needs the Android SDK and NDK (see the Tauri prerequisites above).

```bash
pnpm android:dev
```

### iOS

Building the iOS app needs a Mac. You don't need an iOS device to build and test the project, though some features don't work in the simulator.

1. Install Xcode 27. The Mac App Store works, but downloading it from [developer.apple.com](https://developer.apple.com/) is often easier, and [xcodes](https://github.com/XcodesOrg/xcodes) helps manage versions.
2. Select it, so other tools use that version: `sudo xcode-select -s /Applications/Xcode.app/` (or wherever you installed it).
3. Install the rest of the dependencies with Nix; see `nix develop .#ios` in the next section.

### Nix / NixOS

A flake dev shell provides the pinned Rust toolchain (with the `wasm32-unknown-unknown` target), Node, pnpm, and the full WebKitGTK stack that `tauri dev` needs, with no system packages required.

```bash
nix develop      # or `direnv allow`, which uses the checked-in .envrc
pnpm install
pnpm tauri dev
```

The shell reads `rust-toolchain.toml`, so bumping the pin there is enough; the flake follows it.

Notes:

- **`programs.nix-ld.enable = true;`** is required on NixOS. pnpm downloads prebuilt binaries (Biome, Rollup, esbuild) that expect a standard dynamic loader; without nix-ld they fail with "no such file or directory" on an executable that plainly exists.
- **`wasm-bindgen-cli` must match `wasm-bindgen` in `wasm-bridge/Cargo.lock` exactly.** The shell installs the matching versioned nixpkgs package (for example `wasm-bindgen-cli_0_2_126`); if nixpkgs doesn't have that version, it warns on entry and prints the `cargo install` line that fixes it.
- **Android is not covered** by the shell: you still need the SDK and NDK.
- **iOS (macOS only) uses a separate shell**, `nix develop .#ios`. It adds the iOS Rust targets, XcodeGen and CocoaPods, and builds with Xcode's toolchain rather than nix's, so Xcode must be installed. Run `pnpm tauri ios init` once to generate `src-tauri/gen/apple` from `src-tauri/ios/project.yml`, then `pnpm tauri ios dev --open` and Run from Xcode; Xcode's Rust build phase enters the same shell itself. Physical devices also need `APPLE_DEVELOPMENT_TEAM` set to your team ID.
- **Bundling** (`pnpm tauri build` with installers) is not supported on NixOS; use `--no-bundle`.
- The shell sets `WEBKIT_DISABLE_DMABUF_RENDERER=1`, which avoids a blank webview on NVIDIA and older Mesa. Drop it from `flake.nix` if your setup doesn't need it.

### CLI and MCP server

The `dashbeam` CLI is plain Rust, with no Node or Tauri needed:

```bash
cargo build --manifest-path engine/Cargo.toml -p dashbeam-cli
export PATH="$PWD/engine/target/debug:$PATH"     # use this build in this shell
dashbeam status
```

To try pairing and transfers on one machine, run two nodes with separate data dirs. Set `DASHBEAM_TEST_MDNS_SERVICE` in every terminal you use: it gives these nodes their own Nearby network, so they don't show up on your real devices (and won't see them either).

```bash
export DASHBEAM_TEST_MDNS_SERVICE=dbdev
dashbeam --data-dir /tmp/db-a name dev-a
dashbeam --data-dir /tmp/db-b name dev-b

dashbeam --data-dir /tmp/db-b pair dev-a            # sends a pair request and waits
dashbeam --data-dir /tmp/db-a pair dev-b            # in a second terminal: compare codes, answer y

dashbeam --data-dir /tmp/db-a receive --out /tmp/db-in    # waits for a send
dashbeam --data-dir /tmp/db-b send dev-a ./README.md      # in the other terminal

dashbeam --data-dir /tmp/db-a stop; dashbeam --data-dir /tmp/db-b stop
```

The first command for a data dir starts its node in the background, and that node keeps the environment it started with. If you forgot the variable, stop the node and start again.

How to use the CLI: [`engine/cli/README.md`](engine/cli/README.md). How it works inside: [`engine/agent/README.md`](engine/agent/README.md).

## Project layout

| Path | What it is |
|---|---|
| `frontend/` | React UI, shared by the desktop, mobile and web apps |
| `src-tauri/` | Tauri shell for desktop and mobile. `src/commands.rs` is the whole IPC surface between the UI and Rust |
| `engine/` | Rust workspace for everything peer-to-peer. `engine/src/lib.rs` is the API `src-tauri` and the tests use |
| `engine/protocol` | Send and receive sessions, tickets, pairing, relay and discovery settings. Builds for native and WebAssembly |
| `engine/native` | Disk I/O, device identity, and `NodeService`, the long-running node behind pairing, presence and Nearby |
| `engine/agent`, `engine/cli` | The headless node, and the `dashbeam` CLI and MCP server around it |
| `engine/wasm-io`, `wasm-bridge/` | The browser build: in-memory I/O, and its `wasm-bindgen` bindings (a separate workspace) |
| `infra/` | Self-hosting a relay and DNS discovery server |
| `changelog/` | Release notes, one file per version |
| `scripts/` | Build, release and version tooling |
| `docs/` | Troubleshooting and translated READMEs |

Things that are easy to miss:

- **The web app branches in one place.** `frontend/src/lib/platform-api.ts` routes each call to Tauri or to WebAssembly. A new Tauri command needs a matching case there, or the web app throws `WebPreviewError` when it is called.
- **Events are matched by name.** The engine emits plain string events (`transfer-started`, `paired-invite-received`, ...) that the Tauri shell, the web bridge and `engine/agent` all listen for. Renaming one means searching the Rust code, the TypeScript code and `engine/agent`.
- **`engine/protocol` builds for two targets.** Its `Cargo.toml` has separate dependency blocks for native and `wasm32`; when adding a dependency, decide which target it belongs to.
- **Changing a `#[wasm_bindgen]` export** also means updating `frontend/src/wasm/wasm-bridge-stub.ts`; `pnpm check:wasm` fails until it matches.

## Testing

| What | Command |
|---|---|
| Frontend library tests | `pnpm test:lib` |
| Protocol and native unit tests | `cargo test --manifest-path engine/Cargo.toml -p sendme-protocol -p sendme-native` |
| Engine end-to-end transfers | `cargo test --manifest-path engine/Cargo.toml -- --test-threads=1` |
| One engine test file | `cargo test --manifest-path engine/Cargo.toml --test test_pairing -- --test-threads=1` |
| Agent, CLI and MCP | `cargo test --manifest-path engine/Cargo.toml -p dashbeam-agent -p dashbeam-cli -- --test-threads=1` |
| WebAssembly bindings match the stub | `pnpm build:wasm && pnpm check:wasm` |

- **Run end-to-end tests single-threaded, one suite at a time.** They bind real network endpoints and start real nodes, so parallel runs (or the engine and `src-tauri` suites at once) interfere with each other.
- **`cargo test --manifest-path engine/Cargo.toml` alone only tests the root `engine` package.** Pass `-p` for the member crates, as above.
- **Save disk space** with `CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_PROFILE_TEST_DEBUG=line-tables-only` in front of a test command; `engine/target` gets large otherwise.
- **Some engine tests use the internet** (n0's public relays and DNS) and can fail when it is slow. Rerun once before digging in.
- **Try a real transfer** between two CLI nodes ([above](#cli-and-mcp-server)), between the app and the [sendme CLI](https://www.iroh.computer/sendme), or between two of your devices. Changes to Nearby need two machines on the same network.

## Before you open a pull request

1. Run the checks CI runs:

   ```bash
   pnpm lint      # Biome lint + TypeScript
   pnpm format    # Biome + cargo fmt; CI runs pnpm format:check
   ```

2. Run the tests for the parts you changed (see [Testing](#testing)).
3. Use a [Conventional Commits](#commit-messages) title, such as `fix(android): invalid sharesheet info`. CI fails otherwise.
4. Fill out the [pull request template](.github/PULL_REQUEST_TEMPLATE.md), and say how you tested the change.

CI also rejects **lockfile-only changes**: if `pnpm-lock.yaml`, `engine/Cargo.lock` or `src-tauri/Cargo.lock` changed without its manifest, restore them:

```bash
git checkout origin/main -- pnpm-lock.yaml src-tauri/Cargo.lock engine/Cargo.lock
```

For bugs, use the [bug report template](.github/ISSUE_TEMPLATE/report-bug.md). [Troubleshooting](docs/troubleshooting.md) explains how to collect logs.

## Commit messages

Use [Conventional Commits](https://www.conventionalcommits.org/):

```text
type(scope): short description
```

```text
fix(android): invalid sharesheet info
feat(discovery): optional DNS origin support
chore(nix): add flake and .envrc
docs: update contributing guide
```

Common types are `feat`, `fix`, `docs`, `refactor`, `perf`, `test`, `build`, `ci` and `chore`. The scope is optional (`android`, `tls`, `ui`, `cli`, ...).

After `pnpm install`, Husky installs a `commit-msg` hook that runs [commitlint](https://commitlint.js.org/) and rejects invalid messages. Fix the message rather than skipping the hook with `--no-verify`.

Pull requests are merged with a merge commit, so each of your commits lands on `main` as it is, and the release notes are drafted from commit subjects. Make every subject say what changed. CI checks the PR title against the same format.

## Conventions

- **Formatting.** Biome formats TypeScript with tabs, single quotes and no semicolons; `cargo fmt` formats Rust. `pnpm format` runs both. TypeScript fails `pnpm lint` on unused imports, locals and parameters.
- **Comments.** Comments are welcome; keep them short.
- **UI text.** Add new strings to `frontend/src/locales/en/common.json`; other languages fall back to English until someone translates them. Adding a language means adding a folder under `frontend/src/locales/` with a `common.json`. In UI text and changelog entries, use " - " rather than an em dash.
- **Pins.** Every exact version pin, workaround version floor, `[patch]` entry or vendored crate has a comment saying why (`Pinned:`), when it can go (`Unpin when:`) and, where possible, how to tell (`Check:`). A floor kept for a security advisory says `Floor, not a pin`. When you upgrade dependencies, run `git grep -n "Unpin when"` and drop any pin whose condition now holds.
- **Versions and release notes.** You don't need to bump versions or write changelog entries; maintainers do that when releasing (see [`changelog/README.md`](changelog/README.md)). The version lives only in the root `package.json`, and `pnpm sync-version` copies it everywhere else.
- **Markdown files are gitignored** except for an allowlist (READMEs, this file, `changelog/`, a few others). A new tracked `.md` file needs a `!` exception in `.gitignore`.

## Getting help

- [Discord](https://discord.gg/xwb7z22Eve)
- [GitHub Issues](https://github.com/tonyantony300/dashbeam/issues)

## Code of conduct

Participation is governed by our [Code of Conduct](CODE_OF_CONDUCT.md). By contributing, you agree to uphold it.

Report security vulnerabilities privately; see [SECURITY.md](SECURITY.md).
