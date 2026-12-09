# Changelog

## [2.3.0] - 2026-12-09

### Changed

- Each database has a type, Database or Redis/Valkey, set in the Add/Edit form. Redis entries run `tsh login` then `tsh proxy db --tunnel --port=<port> <name>`, with no `tsh db login`, db user or db name. The form hides Database Name for Redis, and the connect screen hides Access Type and Provider. Existing entries keep working as Database; edit a Redis entry once and set its type to Redis/Valkey.
- Package manager is Bun (`bun.lock` replaces `package-lock.json`; Makefile, Tauri build hooks, CI and README updated).
- Access Type and Provider use a styled dropdown instead of the OS select popup: keyboard support (arrows, Home/End, Enter, Escape), a check on the chosen option, and a coral dot on Write access.
- UI redesign in the Flip7 retro-playful system (teal sidebar, gold call to action, coral for stop actions, cream inputs, dashed dividers, dark log), keyboard-focusable database list, and the local endpoint (`localhost:<port>`) shown in the header while a tunnel is running. See `DESIGN.md`.

### Fixed

- Timer, status badge and Connect/Disconnect buttons no longer get overwritten by other running sessions when several connections are open. Elapsed time now switches to `H:MM:SS` after one hour.
- Password/OTP prompts are sent to the session that asked for them, not to the database currently selected.
- Disconnect now kills the `tsh` child process. Before, the reader thread stayed blocked while `tsh proxy db` was silent, so the proxy kept running, the port stayed bound and the UI stayed on Running until `tsh` printed something.
- A finishing session no longer removes the writer of a newer session for the same database.
- Concurrent password/OTP prompts from several sessions are queued instead of replacing each other.
- Hidden modals, the input overlay and the inactive screen are no longer reachable with Tab.
- Terminal log appends no longer re-parse the whole log on every chunk.
- Reconnecting right after Disconnect no longer lets the old run's trailing output or `closed` event reach the new run (it used to mark a live proxy as closed). A run superseded while still spawning is killed instead of left orphaned.
- Escape on the password/OTP overlay clears the Dock badge and logs that `tsh` is still waiting.
- The log is focusable, so it scrolls with the keyboard.

## [2.2.0] — 2026-08-13

### Added

- **macOS Dock Bouncing & Red Badge Count** — Automatically trigger continuous macOS Dock icon bouncing (`UserAttentionType::Critical`) and red badge count when Teleport proxy requests password or OTP re-input. Badge count dynamically updates across active database sessions and automatically clears upon input submission or window focus.

## [2.1.1] — 2026-07-06

### Fixed

- **Timer race condition on reconnect** — Session timer no longer shows incorrect elapsed time (e.g. 156:xx) when reconnecting to the same database. The bug was caused by a race between the old PTY session's `closed` event and the new session's timer initialization, resulting in leaked intervals or stale `timerStart` values. Added session generation counter to filter out stale backend events and proper interval cleanup on reconnect.
