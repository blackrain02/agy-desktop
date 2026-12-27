# Architecture

`agy desktop` is a single Windows executable that combines a native WebView2 window with a local Rust backend. There is no Electron or Node runtime and no external server.

## Processes and data flow

```
WebView2 (Vue 3 UI)
   │  fetch /api/*  (Authorization: Bearer <token>)
   │  WebSocket /ws?token=<token>
   ▼
Rust backend (Axum on 127.0.0.1:<ephemeral>)
   │  spawns one `wsl.exe -d <distro> -e bash -lc ... agy acp --process-per-session`
   │  per project workspace, speaks ACP JSON-RPC over stdin/stdout
   ▼
agy acp (inside WSL)
   │  ACP notifications session/update, permission requests
   ▼
SessionSnapshot (session.rs reducer) ── events ──► WebSocket broadcast ──► UI store
```

- **Startup**: `main.rs` starts the Axum server on an ephemeral loopback port, generates a random API token (or reads `AGY_DESKTOP_TOKEN`), and opens WebView2 at `http://127.0.0.1:<port>/?token=<token>`. The frontend stores the token in `sessionStorage` and removes it from the URL with `history.replaceState`.
- **Auth**: `server.rs` middleware requires the token on every `/api/*` and `/ws` request (Bearer header or `token` query) and rejects mismatched `Origin` headers. Static assets are served without a token.
- **Workspaces**: `state.rs` lazily starts one ACP workspace per WSL project folder with `--process-per-session`, so concurrent sessions in different chats do not interfere. An ACP reader task watches the child process; when the stream ends, the workspace is removed from the map and a `agy/status: offline` event is emitted. The UI shows a reconnect banner and retries automatically.
- **Snapshots**: every `session/update` is reduced in `session.rs` into messages and parts (text, thought, tool, plan, error). Loaded sessions are cached in memory; switching back to a loaded session returns the cached snapshot instead of calling `session/load`.
- **Prompt queue**: `prompt()` marks the session busy. If a prompt arrives while one is running it is pushed onto `SessionHandle::queued` and a `session/queued` event updates the composer chip; after the current `session/prompt` finishes the next queued prompt is sent automatically.
- **Requests**: `acp.rs` supports request timeouts and retry, so a wedged process surfaces an error to the UI instead of hanging a turn.
- **Accounts**: `accounts.rs` reads/writes `~/.gemini/accounts/manifest.json` and secure token files inside WSL. Quota refresh runs `agy -p /usage --output-format json` in an isolated temporary HOME per account; any refreshed OAuth token is copied back to the saved account file, and the active token files are synced. Switching account first saves the live token back to the previous saved account, then activates the new one and restarts workspaces.
- **Voice**: `voice.rs` loads the embedded tinyasr `en-fa` model, Silero VAD and tinylid language-ID model. Recording uses cpal/WASAPI on a dedicated thread with a shared sample buffer. A live worker resamples to 16 kHz, feeds a `tinyasr::Session` for partial text, and emits `voice/live` events with RMS level and partial transcript; `voice_stop` finalizes transcription with `Transcription`. Language preference can be fixed (`fa`/`en`) or `auto` (tinylid), and max duration auto-stop is enforced by the UI timer while the backend bounds the buffer.
- **Events**: the backend broadcasts JSON events (`session/update`, `session/user_message`, `session/running`, `session/prompt_done`, `session/queued`, `agy/status`, `voice/live`, `permission/request`, `accounts/changed`, ...). `store.ts` applies them to refs used by components; when a background session finishes, the UI marks it unread, appends `(n)` to the document title, and asks the backend to show a Windows notification if the window is hidden.
- **Rendering performance**: `ChatView.vue` mounts only the newest 40 messages and offers a pager; `markdown.ts` caches settled renders in a bounded LRU map; tool cards and tool groups are collapsed by default and render heavy diffs/output lazily.
- **MCP**: `mcp.rs` merges global `~/.gemini/config/mcp_config.json` with project `.mcp.json`/`.agents/mcp.json`, converts them to ACP `mcpServers` (stdio/http/sse, env/headers arrays) and passes them on `session/new`, `session/load` and `session/fork`. `GET /api/mcp?cwd=` powers the header MCP drawer and Settings scope badges.
- **Phase 1 tools**: `git.rs` adds worktree creation (`POST /api/worktrees`) plus stage/unstage/discard/commit endpoints; `terminal.rs` runs project commands in WSL via `POST /api/terminal/run`; `POST /api/fs/write` saves files edited in the files drawer. The UI exposes these in `WorktreeModal`, `ChangesDrawer`, `TerminalPanel` and `FilesDrawer`.
- **Git changes**: `git.rs` runs `git status --porcelain=v1 -z --branch` in the active WSL project and parses staged/unstaged/untracked entries (including renames and conflicts). `/api/git/diff` returns a unified diff for staged, unstaged or untracked files, truncated for large outputs. The frontend `ChangesDrawer.vue` opens from the right header button, shows skeletons while loading, and refreshes after prompt completion.
- **Updates**: `update.rs` queries the GitHub Releases API through `curl`, compares semver parts, and on Windows downloads the new exe and spawns a hidden PowerShell script that waits for the current process to exit, replaces the exe and restarts it.

## Tests

- Frontend: Vitest (`bun run test`) covers the Persian normalizer, bidi direction heuristic and session reducer. `bun run typecheck` runs `vue-tsc`.
- Backend: `cargo test --manifest-path src-tauri/Cargo.toml` covers the session reducer, config-option derivation, skill frontmatter parsing, account key resolution, semantic version comparison and audio resampling. An ignored integration test transcribes a real WAV when `VOICE_TEST_WAV` is set.
