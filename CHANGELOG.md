# Changelog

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
