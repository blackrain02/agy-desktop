# Changelog

## v0.7.8 — 2026-12-31

- **Fixed long inline code / URLs overflowing the chat page**: inline code no longer uses `white-space: nowrap`; it now wraps safely inside the message column (`pre-wrap` + `overflow-wrap: anywhere` + cloned box decoration), with matching wrapping/constraints for links, paragraphs and the markdown container. Long percent-encoded URLs in RTL/Persian replies now stay inside the chat instead of spilling past the sidebar/window edge.

## v0.7.7 — 2026-12-27

- **Instant optimistic message on send**: pressing Send (or a suggestion) now immediately clears the composer, shows the user bubble in the chat and starts the working/thinking indicator — even while a new agy session/workspace is still being created. When the backend `session/user_message` event arrives (or steering/queued/error resolves), the optimistic bubble is replaced by the real message. If sending fails, the message and attachments are restored to the composer.

## v0.7.6 — 2026-12-27

- **Dev/browser mode fallback**: the custom title bar action strip (Settings, sidebar toggle, Accounts, status and command search pill) now renders outside WebView2 too; only the minimize/maximize/close controls are hidden without `window.ipc`.
- **IPC origin boundary**: WebView IPC now requires the exact page origin or a slash-delimited path prefix instead of a loose string prefix.
- **Context menu fixes**: Copy works in readonly inputs/textareas, and right-clicking inside the xterm terminal now offers Copy (from terminal selection), Paste (writes to the active PTY input) and Select all.

## v0.7.5 — 2026-12-27

- **Session title fallback in header**: when `session/load` returns a snapshot without a title (common for sessions whose title only exists in `session/list`), the header now falls back to the sidebar session title and then the first user message instead of showing "New session".

## v0.7.4 — 2026-12-27

- **App-style right-click behavior**: disabled the WebView2 default browser context menu and browser accelerator keys (no more Back/Reload/Print/Inspect menus), and added a custom app context menu with Cut / Copy / Paste / Select all for inputs, textareas, contenteditable fields and text selections. Right-clicking empty app chrome now does nothing.

## v0.7.3 — 2026-12-27

- **Title bar cleanup & quick actions**: removed the app name and WSL badge; after the logo there are now icon-only Settings, sidebar collapse/expand, Accounts (user) and signed-in status buttons. Clicking the status icon refreshes agy status and its tooltip shows the signed-in state and version.
- **Sidebar footer moved up**: removed the bottom signed-in row, Accounts button and Settings button; the sidebar can now be collapsed/expanded with persisted state, and the session list gets the full height.
- Removed the duplicate Command Palette search icon from the main header since the title bar already has the command search pill.
- Command Palette shortcut now also works inside inputs/composer, uses physical key codes (works on Persian keyboard layouts), and added a single-key alternative `F1` (shown in the title bar pill) alongside `Ctrl+K`.
- Project paths in the header, drawers, command palette, agent view and settings now shorten the WSL home prefix to `~` (for example `~/www/demo`).

## v0.7.2 — 2026-12-27

- **Distinct custom title bar**: redesigned the top bar so it no longer resembles the native Windows caption: gradient chrome, logo glow + WSL badge, centered command-palette search pill (`Ctrl+K`), and compact rounded window-control buttons instead of square caption buttons.

## v0.7.1 — 2026-12-27

- **Custom frameless window**: replaced the default Windows title bar with a 36px in-app title bar (logo + app name + custom minimize / maximize-restore / close buttons, drag-anywhere title bar, double-click to maximize, native drop shadow and resize borders, close-to-tray preserved).
- **Taskbar progress while working**: indeterminate Windows taskbar progress bar appears under the app icon whenever any session is running (or a session is being created) and clears when idle; state is reapplied after restoring from the tray.
- Removed the duplicated sidebar brand row and moved branding into the custom title bar.

## v0.7.0 — 2026-12-27

### Features
- **Per-project overrides** in Settings → General: override sandbox, extra workspace directories (`--add-dir`), default customizations and IDE MCP per active project while inheriting global defaults for untouched fields.
- **Agent View** (header bell button, with attention badge): modal listing sessions waiting for approval, running now, unread, queued, or failed; click a row to jump to that session even across projects.
- **Command Palette** (`Ctrl+K` or header search button): search and run app actions, switch projects, and open current or global sessions.
- **agy permission rules editor** in Settings → agy: read and save `allow` / `ask` / `deny` lists in `~/.gemini/antigravity-cli/settings.json` while preserving all other settings; rules are validated (max 500 rules / 1024 bytes, control characters rejected) and written atomically with mode `0600`.
- **Subagents & tasks panel** in the Workspace drawer showing recent subagent/workflow/task tool calls with live status.
- **Compact session** action on sidebar sessions (disabled for running sessions, with per-session concurrency guard).
- Plugin list shows **needs review** badges and hook counts.

### Security & reliability
- `write_secure_text` now streams sensitive payloads over stdin (no argv exposure), rejects symlinks and non-regular files, writes atomically on both Windows and Linux dev paths, sets mode `0600`, and handles child-process/write errors cleanly.
- Added `read_secure_text` and routed `settings.json` reads/writes through WSL so a stopped/unreachable WSL can no longer be mistaken for a missing file and wipe existing settings; invalid JSON and symlinks surface explicit errors.
- Hardened project override parsing (key length, control characters, 200-project cap) and normalized the root `/` project key consistently across backend, host MCP context and frontend.
- Command Palette no longer shows stale global-search results after closing/reopening, ignores `Ctrl+K` inside editable fields and the terminal, closes with `Escape`, and keeps keyboard selection in range.
- No auth/XSS/shell-injection issues found in the new endpoints; new routes require the bearer token and do not accept query-string tokens.

## v0.6.3 — 2026-12-27

- **Race-free context bridge writes**: each context file write uses a unique temp filename (`<pid>.<seq>.tmp` backed by an `AtomicU64` counter) before atomic rename, so concurrent calls in the same process can no longer collide on the same temp file.

## v0.6.2 — 2026-12-27

- **Host context safety**: terminal output redaction now happens inside the same `host_context` mutex guard as the merge, so concurrent updates cannot skip redaction.
- **Atomic context bridge writes**: the WSL MCP server's context JSON is written to a temp file and atomically renamed, so Python never reads a partial payload.
- **MCP list caching**: `agy mcp list` status lookups are cached for 12 seconds and invalidated after any `agy mcp` CLI action or `.mcp.json` save, removing repeated WSL spawns when opening drawers.
- **Embedded MCP server version**: the bridge server now receives `CARGO_PKG_VERSION` at startup instead of a hardcoded version string.

## v0.6.1 — 2026-12-27

- **IDE MCP hardening & WSL2 NAT fix**: disabled `ideMcpEnabled` by default; replaced the Windows-loopback TCP server with a WSL-local MCP server reading a redacted context bridge file (works under WSL2 NAT, no Windows TCP listener/auth token needed); sensitive file content (`.env*`, keys, credentials) is not pushed, and terminal/workspace tool output redacts sensitive lines. Requires `python3` + `nc` in WSL; startup failures fall back cleanly without breaking sessions.
- **Conversation maintenance safety**: `Clean now` requires at least one filter and a confirmation dialog; `Undo compact` asks for confirmation; added toast/i18n messages.
- **Remote control unpair**: added device-number input and passes it to `remote-control unpair <number>`.
- **PTY terminal**: resize messages clamp cols/rows to the same bounds as the initial handshake; missing project folders now show a clear error message over the WebSocket instead of only `[disconnected]`.
- **MCP status accuracy**: `mcp_list`/workspace context now merges real enabled/disabled status from `agy mcp list`; Workspace drawer shows active/inactive accurately and IDE MCP on/off with its port.
- **tokens/sec clarification**: tooltip documents that the value is turn-average uncached throughput (input+output over wall time including tool calls).
- Cancelling the unsaved-changes prompt when opening a file from another panel no longer leaves the Files drawer open; active-file sharing redacts sensitive filenames.

## v0.6.0 — 2026-12-27

### agy ACP & CLI integrations
- Added Settings → General toggles for `--sandbox`, repeatable `--add-dir` extra workspace directories, `--include-default-customizations=false`, and host `--ide-mcp-port`. Workspaces respawn when these flags change.
- Built a local **IDE MCP** TCP server (tools: `get_active_file`, `get_diff_comments`, `get_terminal_output`, `get_workspace_context`) and wired the UI to stream active file, diff comments, terminal output and workspace context to it.
- Quota refresh now uses `agy usage --json` instead of `agy -p /usage`.
- Added Settings → agy sections for CLI server (`start/status/stop/restart`), remote control (`start/status/stop/pair/unpair`) and conversations maintenance (`compact`/`clean` with dry-run preview, keep-recent/older-than/min-size and undo).
- Full plugin lifecycle UI: install from target, import from Gemini/Claude, validate (`--strict --json`), with output panel.
- Richer MCP management: add form supports repeatable `--env` and `--header` lines; project-scoped `.mcp.json` can be opened and edited directly in the Files editor.

### Architecture & UX
- Replaced the command-runner terminal with a **real PTY** (`portable-pty`) streamed over `/ws/terminal` and rendered with **xterm.js** (persistent `cd`/env, ANSI colors, interactive commands, tabs, resize, Ctrl+C, Send output to agent).
- Added **Workspace** drawer (header button) showing project context files (AGENTS/CLAUDE/GEMINI/.agents/.mcp.json), Persian rules status, sandbox/customization/IDE MCP flags, skills, MCP servers, Git branch/changed files with quick open actions.
- Assistant turn footer now also shows **average tokens/second** alongside duration and non-cached total tokens.

## v0.5.5 — 2026-12-27

- Fixed terminal cancel kill order: signal the WSL-side process group (pidfile) before killing the host `wsl.exe`/taskkill tree.
- Eliminated the duplicate unsaved-changes confirmation when switching projects: the Files drawer watcher now skips its own prompt when the store already confirmed the switch.
- Handled the `session/steering` event in the UI: immediate-send mode now shows a transient “Sending message immediately to the agent…” activity state until the new message starts (and clears on `session/user_message`).
- Fixed `resolve_project_write_path` when the project root is `/` (uses the `/` prefix instead of `//*`), with a regression test assertion.

## v0.5.4 — 2026-12-27

- **Global session search**: searching in the sidebar now also queries sessions from all projects via a new `/api/sessions/search` endpoint (ACP `session/list` without a cwd filter) and shows them under “Other projects” with their folder path. Sessions from a different project (e.g. “CS 1.6” in a Counter-Strike folder) are no longer hidden just because they are outside the active project; clicking one adds/switches to its project and loads the session.

## v0.5.3 — 2026-12-27

- **Symlink-safe file writes**: `/api/fs/write` now resolves the project root, target parent and existing target inside WSL via `realpath` and rejects symlink escapes outside the active project (with Rust tests).
- **Unsaved file buffer protection**: switching projects now asks before switching when the file editor has unsaved changes (Cancel keeps the project and buffer), and Cancel in the project-switch prompt no longer wipes the buffer.
- **Tab indentation**: Tab inserts two spaces and Shift+Tab dedents selected lines in the file editor.
- **Accounts fail-closed**: active-token write-back on account switch is skipped unless both tokens expose a matching identity claim.
- **Events/shutdown/terminal cancel**: `send-immediately` now emits `session/steering`; `shutdown()` awaits all ACP child kills via `join_all` with a timeout; terminal cancellation uses a per-run `AtomicBool` flag (no false positives) and kills the WSL-side process group via a pidfile in addition to host tree kill.
- **git_diff path validation**: `git_diff` now validates paths with `validate_git_paths` like stage/unstage/discard.
- **WebView2 hardening**: navigation/new-window handlers restrict the webview to its local origin and route external links through `open_url`.
- **Close to tray setting**: optional `closeToTray` (`Settings → General`) hides the window to the tray on close instead of exiting; use the tray Quit menu to exit.
- **CI guardrails**: added ESLint + `eslint-plugin-vue` (`vue/no-undef-components`) and a `bun run lint:vue` CI step; added Rust tests for auth middleware rules, token comparison, symlink write protection, process-group terminal cancel, and run-id sanitization.

## v0.5.2 — 2026-12-27

- Fixed the per-response token total: agy’s `totalTokens` includes `cachedReadTokens` (cache hits often make up 90%+ of a long turn). The displayed total now uses uncached `inputTokens + outputTokens` (or subtracts cached read/write tokens when only `totalTokens` is available), matching the input/output/cached breakdown in the tooltip. Added Vitest coverage for cached-token exclusion.

## v0.5.1 — 2026-12-27

- Fixed markdown table rendering (especially RTL/Persian tables with inline code/URLs): tables are wrapped in a horizontal scroll container with proper table layout, cells keep a sensible minimum width (no more one-character-wide vertical columns), inline code/URLs wrap inside cells, and cell text wraps by words instead of breaking mid-word.

## v0.5.0 — 2026-12-27

### New & UX fixes
- **New sessions appear immediately in the sidebar** while running, without waiting for the refresh button: backend `session/list` merges loaded in-memory sessions and the frontend optimistically inserts/keeps the session item and preview title through refreshes.
- **Per-response time & total tokens**: each completed assistant response now shows its elapsed duration and total tokens consumed (with input/output/cached breakdown in the tooltip); duration and usage are stored with the message for resumed sessions too.

### Review fixes (security, reliability, UX)
- HTML previews in the Files drawer now use `sandbox="allow-scripts"` without `allow-same-origin` so untrusted HTML cannot read the local API token; local WSL markdown image URLs now include the auth token so they no longer fail with 401.
- Self-update hardening: release asset URLs restricted to the repository release prefix, `curl -f`, and downloaded executable verified against the release `SHA256SUMS` before replacement.
- Replaced `cmd.exe /C start` with `ShellExecuteW` for opening URLs and the login terminal (proper argument quoting).
- `/api/fs/write` is restricted to the active project directory; query-string auth is only accepted for `/ws` and `/api/fs/raw`; token comparison is constant-time; Axum body limit raised to 16 MB for attachments/file saves.
- Stale sessions bound to a dead ACP process are evicted so reopening reloads them; workspace shutdown kills child processes on window close; orphan ACP updates are capped; ChatView no longer deep-watches the full message list.
- Account manager: token identity check before writing back the active token on switch, refreshed token copy-back independent of wrapper exit code, atomic manifest/cache writes with a lock, and invalid label rejection.
- Fixed send-immediately race (cancel is sent before releasing the prompt lock), joined the live voice thread before final transcription, added terminal command cancellation (process-group kill / taskkill tree + `timeout --foreground`), unsaved-changes confirmation and normal Tab behavior in the file editor, old/new line indication in diff comments, and git path traversal validation.
- Added Rust tests for update checksums/URLs, quota JSON parsing, path normalization, and git path validation.

## v0.4.4 — 2026-12-27

- Fixed **Refresh quota** showing “No quota data”: under Windows WSL the `agy -p /usage` wrapper could report a non-zero exit code even when the command returned complete valid JSON, causing the parser to discard the quota groups. Usage output is now parsed whenever valid JSON is present regardless of the wrapper exit code, the timeout was raised to 20s, and parsing errors/status responses are reported clearly. Added Rust tests for quota JSON parsing.

## v0.4.3 — 2026-12-27

- Added a **Messages while the agent is busy** setting in Settings → General (matching agy CLI’s Queued Messages behavior): choose **After the current turn finishes (queue)** to keep the existing queue behavior, or **Send immediately (interrupt current turn)** so sending a message while the agent is running cancels the current turn and immediately sends the new prompt (no queue bubble). Config key: `queuedMessages` (`queue` | `send-immediately`).

## v0.4.2 — 2026-12-27

- Queued prompts now appear in the chat as dashed “Queued” message bubbles instead of only a count chip; each queued message can be removed from the queue before it runs. Queue state (ids + text) is streamed to the UI and updated when the next prompt starts.

## v0.4.1 — 2026-12-27

- Pressing **Escape** while a prompt is running now stops/cancels the agent turn (unless a modal or side drawer is open).
- Composer input history: pressing **ArrowUp** recalls previously sent messages (persisted per project in local storage, up to 80 entries) for editing and resending; **ArrowDown** moves forward and restores the draft.

## v0.4.0 — 2026-12-27

### Phase 1 workflow features
- **Worktree sessions**: new button in the sidebar creates an isolated Git worktree (branch + folder under `~/.agy-desktop/worktrees`), adds it as a project and starts a fresh session there so parallel work never touches the main checkout.
- **Git review workflow**: the changes drawer can now Stage, Unstage, Discard and Commit (with message box) directly; clicking a diff line lets you attach review comments and send them all to the agent in one prompt.
- **Integrated terminal**: collapsible bottom terminal panel with multiple tabs, command history, clear, timeout handling and a “Send output to agent” button that inserts the last command/output into the composer.
- **Project files drawer**: file browser with folders/files, text editor with Ctrl+S save, Markdown preview, HTML preview, image/PDF previews and loading skeletons.

### Fixes
- Context usage meter is now shown only once, in the chat header (removed from the composer footer).
- Slash `/` menu now includes project/global skills alongside ACP commands, loads them immediately even before a session has commands, and inserts `/skill-name` like the `@` menu.
- **MCP per project**: project `.mcp.json` (and `.agents/mcp.json`) servers are merged with global `~/.gemini/config/mcp_config.json` and passed to `agy acp` for `session/new`, `session/load` and `session/fork`. A new header Plug button opens the MCP drawer showing the active project/global servers; Settings → agy MCP manager also shows Project/Global scope badges.
- Composer input direction uses a Persian-aware heuristic so sentences containing English words stay RTL instead of sticking to the left edge.

## v0.3.5 — 2026-12-24

- **Project changes drawer**: a new button in the chat header opens a right-side drawer showing the current Git branch, ahead/behind counts, staged files, unstaged changes and untracked files. Clicking a file expands its colored unified diff (with loading skeleton, truncation notice and error state); the header button shows a badge with the changed-file count and refreshes after each agent turn or on demand.
- **Loading skeletons everywhere**: replaced text/spinner loading states with skeleton placeholders in Settings → agy (MCP/plugins/agents lists, usage, status fields, console output, update check), microphone device list, agent list, accounts modal, project folder browser, and the context usage meter while a session/usage is loading.
- Added `src-tauri/src/git.rs` (`/api/git/status` and `/api/git/diff`) with unit tests for porcelain status parsing, and documented the new endpoints in the architecture docs.

## v0.3.4 — 2026-12-24

- Added transitions specifically for live agent work: agent text, thought, plan, error and tool call/group blocks animate in as they arrive; the working activity row slides/fades in and out; the active tool label cross-fades when switching tools; running tool cards and tool groups get an animated progress shimmer, smooth status/icon color transitions and a subtle active outline.

## v0.3.3 — 2026-12-24

- Fixed the composer showing the Stop button beside Send while a turn is running: Stop now replaces Send in the same slot as an icon-only button (same size), and pressing Enter still queues a message while running.
- Added smooth transitions across the app: modal/popover enter/leave animations, sliding toasts, settings tab fade-in, message/thought/tool reveal animations, animated context ring, global hover/active transitions and theme color transitions. All motion respects `prefers-reduced-motion`.
- Session hover actions moved to the bottom corner so they never cover the running spinner on the right side of the title.

## v0.3.2 — 2026-12-24

- Context usage is now shown prominently in the chat header too and includes token counts (`context 8% · 77k/1M`) next to the ring; resumed sessions poll the backend briefly so the meter always appears even if `usage_update` raced with session loading.
- Session list running spinner moved to the right side of each chat title so active sessions are easier to spot; unread dot follows it.

## v0.3.1 — 2026-12-24

- **Context usage meter**: shows how much of the model context window is used (ring indicator + percentage, e.g. `ctx 42%`) next to the model picker in the composer, with exact used/window token counts in the tooltip and amber/red warning colors near the limit. Data comes from ACP `usage_update` (`used` / `size`).

## v0.3.0 — 2026-12-24

Major hardening and feature release covering all planned improvements:

- **ACP connection stability**: detects when `agy acp` exits/crashes, removes the dead workspace, emits connection status, automatically retries, and shows a reconnect banner in the UI; workspace init failures clean up their process.
- **Local API security**: per-launch random API token (injected into the WebView URL) required for all `/api/*` and `/ws` requests (Bearer header or token query), plus same-origin validation; configurable via `AGY_DESKTOP_TOKEN` for development.
- **Heavy session performance**: chat renders only the latest 40 messages with a "Show earlier messages" pager, markdown rendering cache, and lazy tool groups.
- **Voice input upgrades**: tinylid auto language detection (`fa`/`en`/`auto`), live partial transcript + audio level meter while recording, microphone device picker, push-to-talk mode, configurable max recording duration (auto-stop), and refreshed-token persistence.
- **Tests & CI**: Rust unit tests (session reducer, config derivation, skill frontmatter, account resolution, update versions, voice resampling + engine integration test), Vitest unit tests (Persian normalizer, bidi heuristic, session reducer), and CI now runs typecheck + tests before building Windows artifacts.
- **Opencode-style UX**: queue messages while a session is running (auto-sent after current turn), unread indicators in the sidebar and window title, Windows balloon notifications when the app is hidden, export conversation to Markdown, system tray icon with Show/Quit menu, native app update check/download/install from GitHub Releases.
- **agy management UI**: dedicated MCP servers / Plugins / Agents managers in Settings → agy (list, enable/disable, add/remove MCP, plugin actions) instead of only the text console; refreshed OAuth tokens are synced back to saved accounts.
- **Distribution**: NSIS installer with start menu/desktop shortcuts and uninstaller, optional code-signing script for a real certificate, updated README/architecture docs/screenshots.
- **Code quality**: accounts logic moved to `src-tauri/src/accounts.rs`, voice engine/live session in `voice.rs`, app updater in `update.rs`, architecture documentation added.

## v0.2.5 — 2026-12-24

- **Fixed concurrent sessions stopping when switching**: switching back to a session that is already loaded/running now returns its live in-memory snapshot instead of calling ACP `session/load` again (which interrupted the active turn and reset state).
- `agy acp` is now launched with `--process-per-session` so each session runs in an isolated worker process and two sessions can work simultaneously without blocking or cancelling each other.
- **Tool calls and tool groups are collapsed by default** (including running ones); the activity row at the bottom and header/sidebar spinners still show what is currently running. Click any tool/group to expand details.

## v0.2.4 — 2026-12-24

- **Grouped tool calls**: consecutive tool calls in a message are now shown inside a single collapsible **Tool group** card with status chips (`N running / completed / failed / pending`) and a summary of tool names, instead of separate cards for each call.
- Groups auto-open while a tool is running; nested tool rows stay compact (spinner + elapsed + summary) and expand individually on click.
- Completed groups stay collapsed when loading old sessions; expanded live groups remain open to show results.

## v0.2.3 — 2026-12-24

- **Live activity visibility for long-running / background work**:
  - Running tool calls (like `run_command` / background tasks) now auto-expand while `in_progress`, show an elapsed timer, the working status line and their input parameters (e.g. command line, `manage_task` action/task id).
  - The chat shows a persistent activity row while agy is working: spinner, current tool name (`Running: <command/title>`), and a turn timer (`mm:ss`).
  - Completed running tools keep their output visible so background command results are shown immediately.
  - `manage_task` cards show action and task id in the summary.

## v0.2.2 — 2026-12-24

- Project switcher button now opens the project/folder picker modal directly (choose an existing project, remove it, browse WSL folders or add a new project). Removed the intermediate dropdown that made "Change project" appear broken.

## v0.2.1 — 2026-12-24

- **Native account hub**: the core of `agy-switch` is now implemented directly in the Rust backend (no Python script or `agy-switch` installation needed). Accounts list, switching (rewrites agy token files securely and restarts workspaces), saving the current account, deleting accounts, logout and quota refresh (runs `agy -p /usage` in an isolated temporary HOME per account) all work out of the box with only `agy` installed in WSL.
- Removed the optional `agy-switch` path setting from Settings → General.
- Project version bumped to 0.2.1.

## v0.2.0 — 2026-12-24

- **Built-in offline Persian/English voice input**: the tinyasr engine (GPL-3.0-or-later) and the `en-fa` model (Zipformer2 int4 + Silero VAD) are compiled and embedded directly into the app — no external dictation program needed.
- Microphone button next to Send: click to start/stop recording (or cancel), audio is captured with WASAPI (cpal) in the Rust backend, resampled to 16 kHz and transcribed fully offline on CPU; the transcript is inserted into the message box at the cursor.
- Voice language selector (`fa` / `en`) in Settings → General.
- Project license changed from MIT to **GPL-3.0-or-later** to comply with tinyasr and the embedded models; see `LICENSE` and `NOTICE`.

## v0.1.1 — 2026-12-24

- `@` mention menu now includes project/global skills (`.agents/skills`, `.claude/skills`, `.ai/skills`, `~/.gemini/antigravity-cli/skills`) alongside files; selecting a skill inserts its `/skill-name` command.
- File suggestions now include git-ignored project files (such as skill files) via `--no-ignore`.
- Slash-command suggestions are cached across sessions so they work in a new draft after opening any session.
- Windows executable now embeds the Antigravity icon as a PE resource so Explorer, shortcuts and the taskbar show the proper icon.
- Fixed inline-code bidi around parentheses/commas (`unicode-bidi: isolate`).
- Sidebar: compact New Session + project switcher row; removed duplicated app name text.
- Session running spinner in the sidebar and completion ding (toggle in Settings).

## v0.1.0 — 2026-12-24

First public release.

- Windows desktop client for the Antigravity CLI (`agy`) running inside WSL, built with Rust (`wry`/`tao`), Vue 3, Tailwind CSS 4, and Vite.
- Connects to `agy acp` over the Agent Client Protocol (stdio JSON-RPC) through `wsl.exe`.
- English UI by default with switchable Persian interface (RTL) from Settings → General.
- Correct bidi handling for Persian/mixed content: per-block direction heuristic, isolated inline code, per-line tool output and text code blocks.
- Rich markdown rendering: headings, lists, task lists, tables, blockquotes, highlighted code blocks with copy, local WSL images.
- Model + thinking-level picker and mode picker in the composer (models deduplicated; level selected separately).
- Session management: list, load with skeleton, fork, close, delete, pin, inline rename, background running spinner, completion ding.
- Streaming text/thoughts, tool call cards (lazy, size-limited diffs and output), plans, permission modal, attachments, drag & drop, `@` file suggestions, `/` slash commands.
- Persian writing rules appended via ACP `_meta` system prompt plus conservative output normalizer.
- Settings panel for agy status, login/logout, usage, update button, and command console.
- Account switcher integration for `agy-switch` (quota bars, switch, save, delete, refresh, sign in with a new account).
- Antigravity logo and window icon.
- GitHub Actions workflow to build the Windows executable and attach it to tagged releases.
