# Changelog · 素序工作台（Personal Workbench）

All notable changes to Personal Workbench are documented in this file.

## [0.17.0] - 2027-01-01

- Added a collapsible day planner with per-project filtering, task search, cross-day carryover, exact ticket navigation and focus timers.
- Added editable local end-of-day recaps across all matching pages. Copying is explicit.
- Included scheduled counts in backup comparisons. Existing v7 libraries gain optional planning metadata without guessing historical completion dates.
- Improved dark contrast and compact layouts. Removed root paths from project notifications and prevented ambiguous deep links from selecting the wrong project.

## [0.16.1] - 2027-01-01
### Added
- **Inbound `suworkbench://` Deep-Link Scheme**: Registered in `Info.plist` with strict allow-list validation and cold-launch buffering (`suworkbench://home`, `project?id=&name=`, `ticket?id=`, `folio`) — zero new Rust crates.
- **3-State Unified Theme Switcher (`跟随系统 / 素瓷浅色 / 墨砚深色`)**: Manual light/dark override in Settings that bidirectionally syncs `com.wanglinwuying.suite.appearance.changed` across all 5 SuSuite apps.
- **Full-suite Project Context Broadcast (`com.wanglinwuying.suite.project.activated`)**: Selecting or resuming a project now notifies ActivityLogger, ClipStack, CalendarTodo, and MarkWrite via local `NSDistributedNotificationCenter` (strictly desensitized: project name & ID only, zero notes or private drafts).
- **Read-only `widget-snapshot.json` (`0o600`)**: Persists sanitized active project name and project count locally for sibling suite status detection.
- **Read-only Suite Digest in Seven-Day Folio (`read_suite_digest`)**: Optionally appends 7-day ActivityLogger focus duration and MarkWrite word delta to both Markdown and plain-chat weekly reports.
- **Inkstone Dark Mode (`墨砚深色`)**: Automatic `@media (prefers-color-scheme: dark)` porcelain-to-inkstone palette synchronized with SuSuite DESIGN.md.
- **MIT `LICENSE` & `README_EN.md`**: Complete open-source trust and bilingual documentation.

### Changed
- **AI Polish Preview**: Replaced raw JSON diff preview in Seven-Day Folio with a clean human-readable list of title/summary changes.

## [0.16.0] - 2026-12-31
### Added
- **First Official Windows 11 Installer (`Personal.Workbench_0.16.0_x64-setup.exe`)**: Full cross-platform CI & Release parity alongside macOS Apple Silicon `.dmg`.
- **Plain-Chat Weekly Report（「复制群聊纯文本」）**: One-click WeChat / WeCom / Feishu / DingTalk friendly weekly summary with zero Markdown clutter.
- **Window Placement Memory & Layout**: Automatic window arrangement persistence and restoration per project.

### Fixed
- **Windows SQLite Backup Restore (`os error 5`)**: Properly close SQLite connections before `fs::rename` during backup restore on Windows.

## [0.15.0] - 2026-12-30
### Added
- **SuSuite (`1 + 4`) Local Protocol Integration**: One-click actions to MarkWrite, CalendarTodo, ClipStack, and ActivityLogger via strict allow-listed local URL schemes.
- **Seven-Day Folio & Handover Packages**: Local timeline snapshots, next-station tickets, and portable ZIP/Markdown handovers.
