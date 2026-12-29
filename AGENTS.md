# AGENTS.md — repo-wide engineering rules

Read [docs/feature-update-plan.md](docs/feature-update-plan.md) first: it is the work list and its status.
Then read what belongs to the app you are changing:

- [apps/desqu/README.md](apps/desqu/README.md) — Desqu (the shell; architecture in [docs/architecture.md](docs/architecture.md))
- [apps/vials/README.md](apps/vials/README.md) — Vials
- [apps/workspaces/README.md](apps/workspaces/README.md) — Workspaces
- [apps/screenbound/AGENTS.md](apps/screenbound/AGENTS.md) — Screenbound (engine in `apps/screenbound/module`, app in `apps/screenbound`)

## Dependency rules

- `apps/<x>` may depend on `crates/*` and, for Screenbound, `apps/screenbound/module`.
- `apps/desqu` may depend on every app's pure crates (it reads their settings); the apps never depend on Desqu.
- Shared desktop code lives in `crates/desqu-desktop`; what every app shares with Windows (one running copy,
  tray, autostart, update check) in `crates/desqu-native-shell`.
- Each `apps/<x>` is its own cargo workspace, so the UI framework's dependency tree stays out of the shared crates'
  workspace at the root.

## Layering

View → engine (owns the state) → core (pure logic, unit-tested) and platform (native code).

- Platform-specific code lives only in the platform crates or `platform/<os>/`. No `cfg(windows)` in core.
- Core never calls native APIs; anything decidable from data belongs in core, with unit tests.
- Never wait on Explorer (COM calls into the shell) from a UI thread that a drag may be waiting on.

## Conventions

- Rust: `cargo clippy` clean, serde `camelCase` for anything written to a settings file.
- The browser extension's TypeScript types mirror the bridge's Rust serde types; update both together.
- Keep comments short; explain *why*, not *what*.
- Windows only for now (decision D3): keep platform traits and `unsupported` stubs, and never claim
  macOS or Linux support in docs or UI.
- Conventional commit messages (`feat:`, `fix:`, `docs:`, `refactor:`, `build:`, `chore:`). Agents may
  commit but never push; the owner pushes.
- A commit message handed to the owner goes alone in a fenced code block (one line between the
  backtick lines), never as inline code or a quote, so it can be copied with one click.
