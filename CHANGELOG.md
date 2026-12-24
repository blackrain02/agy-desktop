# Changelog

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
