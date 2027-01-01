# Personal Workbench · 素序工作台

> **The local-first desktop hub of [SuSuite (1 + 4)](https://github.com/wangLinWuYing/SuSuite).**  
> Resume any project's folders, apps, browser links, next-step tickets, and weekly handovers in one click — **100% offline, MIT open-source, permanently free**, for macOS and Windows 11.

[中文文档](README.md) · [SuSuite Portal](https://wanglinwuying.github.io/SuSuite/) · [Protocol Spec](https://github.com/wangLinWuYing/SuSuite/blob/main/PROTOCOL.md) · [Privacy](https://github.com/wangLinWuYing/SuSuite/blob/main/PRIVACY.md)

---

## Why Personal Workbench?

When you juggle multiple client decks, writing drafts, or engineering projects, starting work every morning shouldn't mean reopening 8 scattered folders, hunting for yesterday's note, and rebuilding your context from scratch.

- **Today’s plan (v0.17.0)** — Pick tasks from any project, start a 25-minute timer or open the original ticket. Unfinished work carries over. Preview and edit a local recap before copying it. [Light](docs/day-plan.png) · [Dark](docs/day-plan-ink.png)
- **One-Click Resume（「继续工作」）**: Bind a project folder, launch plan, files, and links. Pick up right where you left off with window-placement memory.
- **Next-Station Ticket（「下一站车票」）**: Leave yourself a 1-line continuation cue before switching tasks so returning tomorrow takes 3 seconds.
- **Seven-Day Folio & Plain-Chat Weekly Report**: Turn a week of real project activity, local milestones, and optional desensitized SuSuite focus/writing stats into a clean Markdown dossier or zero-Markdown chat message for WeChat / Slack / Feishu.
- **Cross-App Context Sync (macOS)**: Switching projects automatically broadcasts a local `project.activated` event containing the project name, ID and source app so ActivityLogger, ClipStack, and CalendarTodo stay aligned with what you're working on.
- **Local SQLite & Zero Cloud**: Every record stays in your local SQLite database with local backup previews and zero telemetry. Backups are unencrypted and expire after seven days.

---

## Install

### macOS (Apple Silicon)
- Download `Personal-Workbench-*-arm64.dmg` from [GitHub Releases](https://github.com/wangLinWuYing/personal-workbench/releases), or install via Homebrew:
  ```bash
  brew tap wangLinWuYing/tap
  brew install --cask personal-workbench
  ```
- First launch (unsigned open-source build): right-click the app → **Open** (or `xattr -cr "/Applications/Personal Workbench.app"`).

### Windows 11 (x64)
- Download `Personal.Workbench_*_x64-setup.exe` from [GitHub Releases](https://github.com/wangLinWuYing/personal-workbench/releases).

---

## Development

Built with **Tauri 2 + React + TypeScript + Rust + SQLite**.

```bash
npm ci
npm run test:macos        # Frontend + full Rust unit suite
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings
npm run tauri build
```

---

## License

MIT © [wangLinWuYing](https://github.com/wangLinWuYing)
