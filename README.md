# Synapse

**A personal, local-first macOS desktop workspace where multiple AI coding agents collaborate in one shared conversation timeline while preserving independent native sessions.**

Synapse lets you route prompts, let Synapse automatically select or recommend the best provider and model, stream responses, inspect shared context snapshots, approve cross-agent delegations, switch models per provider, and jump directly from referenced file paths to your code editor—all locally on macOS without cloud accounts or manual Markdown handoffs.

![Synapse Workspace — Shared Conversation & Agent Selector](docs/images/synapse-workspace-agents.png)

---

## Key Features

- **Shared Conversation, Independent Sessions:** Talk to multiple AI coding agents in one timeline while each CLI retains its own native session (`--resume` / `--conversation` / `thread/resume`), authentication, and execution process.
- **6 Supported Local Agent CLIs:**
  - **Google Gemini CLI / Antigravity CLI (`agy`)** — `stream-json` (automatically isolates `GEMINI_API_KEY` mode when legacy consumer OAuth is unavailable, and falls back seamlessly from `agy` location limits when an API key is present)
  - **OpenAI Codex CLI** — JSON-RPC `codex app-server --listen stdio://` with `codex exec --json` fallback
  - **Anthropic Claude Code** — `-p --output-format stream-json`
  - **OpenCode** — `opencode run --format json`
  - **Grok Build** — `--output-format stream-json`
  - **Cursor Agent (`cursor-agent`)** — `--output-format stream-json`
- **Hybrid Smart Auto Routing (`/auto` & `Auto` mode):** Let Synapse analyze your prompt intent, attached files, execution scope, and active CLIs/models to automatically pick the best provider and model—balancing capability and cost (`Low` / `Balanced` / `High`). Uses an instant zero-token local classifier by default with an optional **Hybrid AI Router Fallback** (`8s` timeout) when prompts are ambiguous, while displaying a live **Synapse Smart Router** (`Deciding...` → `Selected · <Agent>`) card in the timeline and Mini overlay.
- **Route Advisor & Suggest Mode (`Live Hints` & `/suggest`):** While typing with a specific agent selected, Advisor can suggest a better-matched active provider/model with cost comparison and one-click switching. You can also run `/suggest <prompt>` or click **Suggest Best Model** inside the composer options menu (`tune`) to compare options before sending.
- **Streamlined Composer & Collapsible Settings:** Compact composer toolbar consolidating `Attach Files`, `Suggest Best Model`, `Smart Auto Route`, `Live Advisor Hints`, and `Hybrid AI Judge` inside a single options popover, plus collapsible inactive agent cards in **Settings** that expand automatically when enabled.
- **Live Model Discovery & Capability Summaries:** Queries live available models from supported CLIs (`codex`, `cursor-agent`, `grok`, `agy`, `opencode`) alongside curated catalogs and short capability descriptions for each model.
- **Human-Controlled Agent Delegation:** Agents can propose cross-agent delegations (`<synapse_delegate>`), which pause in an explicit **Pending Approval** state until you approve or reject them.
- **Slash-Command Routing:** Type `/` in the composer (or click the target selector) to switch between `Auto`, `/suggest`, any enabled & connected agent, or `/all` to broadcast.
- **Direct Code Editor Integration:** Click file links, inline file paths, or `path:line` references inside AI responses to open them directly at the exact line in your configured editor (`Cursor`, `VS Code`, `Antigravity IDE`, `Antigravity`, `Windsurf`, `Zed`, `Xcode`, or macOS default).
- **Synapse Mini Floating Overlay:** Compact always-on-top floating pill showing when Synapse Auto Router is deciding, which agent is active, or whether a delegation awaits approval—visible across Spaces and fullscreen apps.
- **Native macOS Notifications:** Built on `UserNotifications.framework` (`UNUserNotificationCenter`) for approval requests and background turn completion/failure alerts, with a built-in test button in Settings.
- **Collapsible Inspector & Usage Meters:** Toggleable Inspector panel displaying per-agent token usage, approval center, inspectable context snapshots, and native session IDs.
- **English Interface with Multilingual Chat & Bundled Fonts:** Full English LTR interface while preserving `dir="auto"` message rendering and bundled SIL-licensed UI/monospace fonts (`Inter`, `JetBrains Mono`, `Vazirmatn`, `Estedad`, `Sahel`, `Shabnam`, `Samim`, `Parastoo`, `Gandom`, `Noto Naskh Arabic`).
- **Local SQLite Persistence:** Conversations, canonical events, context snapshots, delegations, agent settings, and usage stats persist locally via SQLx/SQLite in WAL mode.

---

## Architecture

Synapse separates UI presentation from OS process management using Tauri 2:

```text
src/                              # React 18 + TypeScript + Tailwind CSS + Zustand + Zod
├── components/
│   ├── layout/                   # WindowHeader, WorkspaceSidebar, InspectorPanel
│   ├── timeline/                 # ConversationTimeline, MessageContent (clickable file chips)
│   ├── composer/                 # MessageComposer (/auto, /suggest, slash routing, tools popover)
│   ├── mini/                     # MiniOverlay (floating Space-wide status window)
│   └── modals/                   # AgentSettingsModal, FilePickerModal, ContextSnapshotModal
├── stores/useAppStore.ts         # Normalized client state & Tauri event listeners
└── lib/                          # IPC bindings (tauri.ts) & persisted UI preferences

src-tauri/                        # Rust + Tokio + SQLx (SQLite) backend
├── src/
│   ├── domain/                   # Canonical models, AgentProvider, RouteRecommendation, events
│   ├── adapters/                 # Isolated provider adapters + model_catalog.rs
│   ├── application/              # orchestrator, router_engine, context_builder, agent_service, editor_service
│   ├── infrastructure/           # SQLite migrations/repos, ProcessManager, macOS notifications
│   └── commands/                 # Tauri IPC handlers
├── objc/macos_notifications.m    # Native macOS UNUserNotificationCenter bridge
└── migrations/                   # SQLite schema initialization
```

All agent subprocesses run through `src-tauri` using explicit executable paths and argument arrays (never arbitrary shell interpolation) inside dedicated Unix process groups for clean cancellation.

---

## Prerequisites

### Build & Development Dependencies (macOS)

- **macOS** (Apple Silicon `arm64` or Intel `x86_64`)
- **Xcode Command Line Tools** (`xcode-select --install`)
- **Node.js** `20+` and `npm`
- **Rust** stable toolchain (`curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`)

### Optional Local AI Agent CLIs

Install and authenticate whichever coding CLIs you want to connect in Synapse:

| Agent | CLI Binary | Default Auth / Setup |
|---|---|---|
| Gemini | `gemini` or `agy` | `GEMINI_API_KEY` env var or `agy` login |
| Codex | `codex` | `codex login` |
| Claude Code | `claude` | `claude auth login` |
| OpenCode | `opencode` | `opencode auth login` |
| Grok Build | `grok` | `grok login` |
| Cursor | `cursor-agent` | `cursor-agent login` |

> **macOS GUI Launch Tip:** Synapse inherits `PATH` and API environment variables (such as `GEMINI_API_KEY`, `OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, proxy variables) from your login shell (`zsh -lic`), and you can also override any CLI executable path in **Settings**.

---

## Local Setup & Development

1. **Clone the repository:**

```bash
git clone https://github.com/Arefyazdkhasti/Synapse.git
cd Synapse
```

2. **Install frontend dependencies:**

```bash
npm install
```

3. **Run in development mode (hot-reloading React + Rust backend):**

```bash
npm run tauri dev
```

4. **Run checks and tests:**

```bash
# TypeScript typecheck + Vite production bundle
npm run build

# Rust unit and integration tests
cargo test --manifest-path src-tauri/Cargo.toml
```

5. **Build a local macOS `.app` and `.dmg` bundle:**

```bash
npx tauri build --bundles app,dmg
```

Build outputs are generated under `src-tauri/target/release/bundle/`.

---

## Automated macOS Releases (GitHub Actions)

Synapse includes two workflows under `.github/workflows/`:

- **CI (`.github/workflows/ci.yml`)**: Runs `npm run build` and `cargo test` on `macos-latest` for every push and pull request targeting `master` or `main`.
- **Release macOS (`.github/workflows/release.yml`)**: Triggered automatically whenever a version tag matching `v*` is pushed (or manually via **Actions -> Release macOS -> Run workflow**).

### Creating a New Release

1. Commit your changes to `master`:
   ```bash
   git add -A
   git commit -m "chore: prepare release v0.1.0"
   git push origin master
   ```
2. Create and push a version tag:
   ```bash
   git tag v0.1.0
   git push origin v0.1.0
   ```
3. GitHub Actions will automatically:
   - Sync the tag version (`0.1.0`) into `package.json`, `src-tauri/tauri.conf.json`, and `src-tauri/Cargo.toml`.
   - Run `npm run build` and `cargo test`.
   - Build a Universal macOS binary (`--target universal-apple-darwin`, supporting both Apple Silicon & Intel Macs).
   - Publish a GitHub Release with auto-generated release notes and attach both:
     - `Synapse_<version>_universal.dmg`
     - `Synapse_<version>_universal.app.zip`

---

## Contributing

Contributions are welcome! Please open an issue or submit a pull request against `master`, ensuring `npm run build` and `cargo test --manifest-path src-tauri/Cargo.toml` pass before submitting.

## License

Synapse is open-source software licensed under the [MIT License](LICENSE).
