# agy desktop

A Windows desktop client for the **Antigravity CLI (`agy`)** running inside **WSL**. It keeps `agy` and all its capabilities (models, tools, MCP servers, plugins, slash commands, authentication) in WSL and adds a fast native window with a clean English/Persian UI, rich markdown, session management, and account switching.

Built with **Rust** (native window via `wry` + `tao`, local Axum HTTP/WebSocket backend, ACP client over stdio) and **Vue 3 + Tailwind CSS 4 + Vite** for the UI. No Electron, no Node runtime inside the app; speech-to-text runs fully offline via the embedded **tinyasr** engine and the `en-fa` model (no external dictation program required). The release is a single executable (~32 MB, model included).

## Screenshots

![Home](docs/docs-home.png)

![Chat](docs/docs-chat.png)

| Changes review & line comments | Project files & Markdown preview |
| --- | --- |
| ![Changes review](docs/docs-changes.png) | ![Project files](docs/docs-files.png) |
| Integrated terminal tabs | Per-project MCP servers |
| ![Terminal](docs/docs-terminal.png) | ![MCP servers](docs/docs-mcp.png) |

## For colleagues — how to use it

### Requirements

1. **Windows 10/11** with **WSL 2** and a Linux distro (Ubuntu by default).
2. Inside WSL:
   - Install the Antigravity CLI (`agy`) and sign in once (`agy login` or just run `agy` and follow the browser login).
   - That is all — account switching and quota bars are built into the app (no `agy-switch` installation needed).
3. **WebView2 runtime** on Windows — already included in Windows 11; on Windows 10 install the Microsoft Edge WebView2 Evergreen Runtime if needed.

### Install / run

1. Download **`agy-desktop.exe`** from the [Releases](../../releases) page (or `agy-desktop-windows-x64.zip` which also contains the README and license).
2. Put it anywhere you like (for example `C:\Tools\agy-desktop\agy-desktop.exe`) and double-click it.
3. Windows SmartScreen may warn because the executable is not code-signed — click **More info → Run anyway**.
4. On first launch the app picks your default WSL distro and starts in your WSL home folder. Use the project switcher at the top-left of the sidebar to add your project folder inside WSL (for example `/home/you/projects/app`).
5. Start chatting. Everything runs through your existing `agy` login inside WSL; no `agy` data is copied to Windows.

If you use a non-default WSL distro, set its name in **Settings → General → WSL distro** and restart the app. If `agy` or `agy-switch` is not on the default `PATH`, set the optional paths in **Settings → General**.

## Features

- **English UI by default**, switchable to **Persian (RTL)** from **Settings → General → Interface language**.
- **Persian text rendering**: per-block script-ratio direction detection for messages, lists, tables, quotes and tool output; isolated inline code; per-line bidi for text code blocks and tool output so parentheses, punctuation and mixed English identifiers display correctly. Code blocks stay LTR with syntax highlighting.
- **Rich markdown**: headings, lists, task lists (`- [ ]`), tables, blockquotes, links, highlighted code blocks with copy button, local WSL images proxied through the backend.
- **Composer controls**: model + thinking-level picker in one floating box (models are deduplicated; thinking level is selected below), mode picker with descriptions, and a **context usage meter** (ring + `ctx 42%`, with exact used/window tokens in the tooltip and warning colors near the limit).
- **Sessions**: list, open with skeleton loader, fork, close, delete, pin to top, inline rename, compact (idle sessions), search; background running spinner next to the session name, unread badge after a background turn finishes, window-title counter, and a completion ding (can be disabled in settings). Long chats render the latest 40 messages with a "Show earlier messages" pager, and rendered markdown is cached. You can **queue messages** while a turn is running — they are sent automatically when the current turn ends. A **Windows notification** is shown when a response finishes while the app is minimized/unfocused. Conversations can be **exported as Markdown** from the header.
- **Conversation**: streaming text and collapsible thoughts, tool call cards (collapsed by default, lazy and size-limited diffs/output, images in tool output), plan cards, error display, token usage.
- **Permissions**: modal with allow once / allow always / reject / cancel, matching ACP permission options; **Settings → agy** can edit `allow` / `ask` / `deny` rules directly in agy `settings.json`.
- **Agent View & Command Palette**: header bell opens an attention view of sessions waiting for approval, running, unread, queued or failed; `Ctrl+K` opens a command palette to run actions, switch projects and open sessions.
- **Per-project overrides** in **Settings → General** let each project override sandbox, extra dirs, default customizations and IDE MCP settings while inheriting global defaults.
- **Voice input (offline, built-in)**: microphone button next to Send records from your Windows microphone (WASAPI/cpal; device selectable in settings) and transcribes fully offline using the embedded tinyasr `en-fa` model + Silero VAD. While recording you get a live level meter/waveform, live partial transcript, and a timer; language can be auto-detected with the embedded `tinylid` model (`fa`/`en`/`auto`), push-to-talk mode is supported, and recording auto-stops at the configurable maximum duration. The transcript is inserted at the cursor. Audio is processed in memory only and never written to disk or sent anywhere.
- **Input**: attachments (images and text files), drag & drop, paste images, `/` menu with both `agy` commands and **skills** (from `.agents/skills`, `.claude/skills`, `.ai/skills`, `~/.gemini/antigravity-cli/skills`), and an `@` menu listing those skills plus project files. Selecting a skill inserts `/skill-name` so agy runs it; selecting a file inserts its path. The composer detects Persian/Arabic script and keeps mixed sentences RTL.
- **Persian writing quality**: modern Persian orthography rules appended to each new session via ACP `_meta` system prompt; conservative output normalizer for Arabic letters and ezafe hamza (skips code and URLs).
- **agy management UI** in **Settings → agy**: login status, login/logout, usage/quota, **Update agy** (`agy update` in WSL), dedicated tabs for **MCP servers** (list/add with env & headers, enable/disable, remove, edit project `.mcp.json`), **Plugins** (list/install/import/validate/enable/disable/uninstall) and **Agents**, plus CLI server / remote-control controls, conversations clean/compact maintenance, and a raw console. App updates are checked from GitHub Releases with in-app download/install (the app restarts into the new version).
- **Built-in account manager** (button in the sidebar footer, no extra tool needed): saved accounts with Gemini/Claude quota bars, switch account (rewrites agy token files securely and restarts workspaces), save current account, delete, refresh quota (runs `agy usage --json` in an isolated temporary HOME per account), logout, and sign in with a new account. Refreshed OAuth tokens are written back to the saved account file on quota refresh and whenever you switch away from the active account. All stored under `~/.gemini/accounts` in WSL, compatible with existing `agy-switch` data.
- **Connection resilience**: if `agy acp` exits or crashes, the dead workspace is evicted, the UI shows a disconnect banner with a Reconnect button, and the backend retries automatically with request timeouts.
- **Git review & worktrees**: header changes drawer shows branch info, staged/unstaged/untracked files with expandable colored unified diffs; you can stage, unstage, discard, commit with a message, or click any diff line to leave review comments and send them to the agent. A sidebar button creates an isolated Git worktree project for a fresh parallel session.
- **Integrated real PTY terminal & files**: collapsible bottom xterm.js terminal backed by a real WSL PTY over WebSocket (tabs, persistent `cd`/env, ANSI colors, Ctrl+C, resize, “Send output to agent”); right-side project files drawer with folder navigation, text editor (Ctrl+S, Tab indent), Markdown/HTML/image/PDF previews.
- **MCP visibility**: header Plug button opens the MCP drawer listing active project (`.mcp.json`) and global MCP servers; project MCP servers are now actually passed to `agy acp` sessions. Settings → agy MCP manager shows Project/Global scope badges.
- Slash `/` menu lists both agy commands and skills (`@`-style) and inserts `/skill-name`.
- **Custom frameless window** with an in-app title bar (drag region, double-click maximize, minimize/maximize/close controls, native shadow and resize borders) plus an **animated Windows taskbar progress bar** while any agent session is working. **Antigravity logo**, Windows window icon and **system tray icon** (Show/Quit menu, left-click restores the window).
- All network listeners bind to `127.0.0.1` only; tokens stay managed by `agy` inside WSL.

## Usage tips

- **Projects**: the folder you choose is the workspace passed to `agy acp` (`cd` inside WSL). You can keep multiple WSL folders and switch between them.
- **Persian replies**: the app injects a concise modern-Persian orthography instruction into each new session. You can edit or disable it in **Settings → Persian writing**.
- **Models**: `Gemini Helium` / `Gemini Hydrogen` base models plus a separate thinking level (`Low`, `Medium`, `High`, `Extra`). The same options exist as defaults in **Settings → Defaults**.
- **Accounts**: managed natively by the app (compatible with the `~/.gemini/accounts` manifest/token format used by `agy-switch`, but `agy-switch` does not need to be installed). Switching accounts rewrites the active `agy` token files and the app restarts its `agy acp` workers so the next request uses the selected account. To add a new account: **Accounts → Sign in with a new account**, complete the login in the opened terminal window, then click **Save current account**.
- **Rename** is stored in the app config (agy CLI has no rename command); the conversation itself is untouched. **Delete** removes the conversation from agy storage via `agy conversations clean -y <id>`.

## Configuration

Stored at `%APPDATA%\agy-desktop\config.json` on Windows:

| Key | Description |
| --- | --- |
| `language` | `en` or `fa` |
| `theme` | `dark` or `light` |
| `fontSize` | UI font size (11–24) |
| `projects`, `activeProject` | WSL project folders |
| `wslDistro` | `auto` or a distro name |
| `agyBin`, `agySwitchBin` | optional absolute paths inside WSL |
| `defaultModel`, `defaultMode`, `defaultThoughtLevel`, `agent` | session defaults |
| `persianRulesEnabled`, `persianRules`, `normalizePersian` | Persian writing behavior |
| `pinnedSessions`, `sessionTitles` | local session metadata |
| `soundEnabled` | completion ding |
| `voiceLanguage` | `fa`, `en`, or `auto` (tinylid detection) |
| `voiceMaxSeconds` | maximum recording length (10–600 s, auto-stop) |
| `voiceInputDevice` | optional microphone device name (default device when empty) |
| `voicePushToTalk` | hold mic button to record, release to stop |
| `queuedMessages` | `queue` (wait for current turn) or `send-immediately` (interrupt current turn) |
| `closeToTray` | hide the window to the tray on close instead of exiting |
| `sandboxEnabled`, `extraDirs`, `includeDefaultCustomizations`, `ideMcpEnabled` | `agy acp` flags (`--sandbox`, `--add-dir`, `--include-default-customizations=false`, `--ide-mcp-port`) |
| `dangerouslySkipPermissions` | auto-approve agy permissions (dangerous) |

## Build from source

### Option A — cross-compile for Windows from WSL (no Visual Studio needed)

Requirements in WSL (Ubuntu):

```bash
# Rust + Windows target + cargo-xwin + lld
rustup target add x86_64-pc-windows-msvc
cargo install cargo-xwin   # or download the release binary
sudo apt-get install -y lld clang llvm
# Bun (for the frontend)
curl -fsSL https://bun.sh/install | bash
```

Then:

```bash
git clone https://github.com/blackrain02/agy-desktop.git
cd agy-desktop
./build-win.sh
```

The script builds the frontend with Bun/Vite and cross-compiles `bin/agy-desktop.exe` with `cargo xwin`.

### Option B — build natively on Windows / CI

With Rust (MSVC toolchain), Bun and the WebView2 SDK (bundled via crates):

```powershell
bun install --frozen-lockfile
bun run build
cargo build --release --locked --manifest-path src-tauri/Cargo.toml
# output: src-tauri/target/release/agy-desktop.exe
```

The included GitHub Actions workflow (`.github/workflows/build-windows.yml`) runs typecheck, Vitest, Rust tests and clippy, builds the exe and NSIS installer on `windows-latest` for every `v*` tag, and attaches `agy-desktop.exe`, `agy-desktop-windows-x64.zip`, `agy-desktop-setup-<version>.exe` and `SHA256SUMS` to the GitHub Release. You can also run it manually from the Actions tab.

### Installer & code signing

- The NSIS script lives in `installer/agy-desktop.nsi` and creates Start Menu / Desktop shortcuts plus an uninstaller (`agy-desktop-setup-<version>.exe`). On WSL build it with `makensis installer/agy-desktop.nsi`.
- SmartScreen can only stop warning for a *trusted* Authenticode certificate. A self-signed certificate does not help. To sign a build, set `AGY_SIGN_PFX` and `AGY_SIGN_PASSWORD` and run `scripts/sign-windows.ps1` on a machine with `signtool.exe`; otherwise the script skips signing cleanly.
- App self-update uses the GitHub Releases API (`/api/app/update/check` and `/api/app/update/install`), downloads the new `agy-desktop.exe`, swaps it in place after exit and restarts.

### Development (headless backend in WSL)

```bash
cd src-tauri
cargo run -- --server --port 8787
# in another terminal:
bun run dev     # Vite on http://localhost:5173, proxies /api and /ws to :8787
```

## Architecture

```
src/                 Vue 3 + TypeScript + Tailwind UI (Vite)
  components/        Sidebar, ChatView, Composer, ModelPicker, ToolCallCard,
                     ToolGroup, MarkdownView, SettingsModal, AccountsModal, ...
  lib/               store (state + WebSocket events), api, markdown renderer
                     (with LRU cache), bidi heuristics, Persian normalizer,
                     sound, i18n + unit tests (*.test.ts)
src-tauri/           Rust backend
  src/acp.rs         JSON-RPC client for `agy acp` (stdio) with request timeout
  src/state.rs       workspaces, sessions, prompt queue, permissions, CLI bridge, voice endpoints
  src/accounts.rs    native account manager, quota refresh, token sync
  src/session.rs     ACP update reducer / session snapshots
  src/server.rs      Axum HTTP + WebSocket API, embedded frontend assets, token/Origin auth
  src/gui.rs         native Windows window (wry + tao) with Antigravity icon
  src/voice.rs       embedded tinyasr + tinylid models, WASAPI capture (cpal), live partials
  src/update.rs      GitHub Releases update check + self-update on Windows
  src/mcp.rs         project/global MCP config merge + ACP mcpServers builder
  src/terminal.rs    WSL command-runner backend for the terminal panel
  src/wsl.rs         wsl.exe process bridge, notifications, `\\wsl.localhost` mapping
  src/config.rs      persisted config + default Persian rules
  src/git.rs         Git status/diff endpoints for the project changes drawer
  vendor/tinyasr/    vendored tinyasr engine (GPL-3.0-or-later, pinned commit)
  assets/models/     embedded en-fa.tzf.gz, silero_vad.onnx.gz, tinylid.bin.gz
```

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for a deeper walkthrough of the request flow, event stream, security model, prompt queue and voice pipeline. Run tests with `bun run test` (frontend) and `cargo test --manifest-path src-tauri/Cargo.toml` (backend); `cargo test` also includes an ignored real-WAV transcription test enabled with `VOICE_TEST_WAV=... -- --ignored`.

Data flow: the UI calls the local Rust HTTP API and subscribes to `/ws`; the Rust backend spawns `wsl.exe -d <distro> -e bash ... agy acp` per project workspace, speaks ACP over stdin/stdout, reduces `session/update` notifications into snapshots, and streams events back to the UI. No external server or network port is exposed.

## Troubleshooting

- **"agy executable not found inside WSL"** — make sure `agy` works in WSL (`which agy`), or set its absolute path in Settings → General.
- **"Authentication required"** — run `agy login` inside WSL (or use the app's login banner) and click **Check status**.
- **Wrong WSL distro** — set it in Settings → General and restart the app.
- **SmartScreen warning** — expected for an unsigned community build; use *More info → Run anyway*.
- **No sound ding** — WebView2 requires a user gesture first; sending the message counts. You can also toggle it in Settings → General.
- **agy updated but app still old** — `agy update` updates the CLI inside WSL; download a newer app release for app changes.

## Security & privacy

- The app talks only to `agy` inside your WSL distro through `wsl.exe`; no telemetry or external endpoints are added by this app.
- OAuth tokens and `agy` credentials remain in WSL under `~/.gemini` / `~/.config`, managed by `agy` and (optionally) `agy-switch`.
- Settings are stored locally at `%APPDATA%\agy-desktop\config.json`.
- The local backend only listens on `127.0.0.1` with an ephemeral port in window mode. Every `/api/*` and `/ws` request requires the per-launch random bearer token (injected into the WebView URL and stripped from the address bar) and a same-origin `Origin` when present; set `AGY_DESKTOP_TOKEN` for development/test servers.
- Voice recordings are held in memory only for transcription and are never written to disk. Windows must allow desktop apps to access the microphone (Windows Settings → Privacy → Microphone).

## License

[GPL-3.0-or-later](LICENSE) — because this app embeds the GPL-3.0 `tinyasr` engine and its `en-fa` model. See [NOTICE](NOTICE) for third-party attributions (tinyasr, Silero VAD, YODAS CC BY 3.0, frontend libraries, fonts and the Antigravity logo notice).
