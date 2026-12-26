# 个人工作台 · Personal Workbench

面向 macOS 和 Windows 的本地个人工作台。先在 Mac 上验证项目启动、窗口复用、服务管理和 AI 数据授权。当前为 **M0 技术验证版**，使用内置样例。界面沿用「晨雾」设计。

## 试用

1. 打开主窗口，点击「继续工作」，在 ClipStack 样例窗口写入临时便笺。
2. 按 Control + Option + K 打开快捷面板，回车继续同一项目。确认便笺保留，活动记录中出现「已复用」。若快捷键被占用，使用菜单栏的快捷面板入口。
3. 打开「当前项目」和「后台服务」浮窗。在后台服务页启动样例，授权接管后撤销。服务应保持运行，重新授权后可以停止。
4. 在「AI 资料预览」里只选择文件变更清单，核对输入。此版本没有模型调用、真实项目读取或数据上传。
5. 红色关闭按钮隐藏主窗口。通过菜单栏图标重新显示，或选择「退出个人工作台」释放快捷键和测试服务。

## 开发

使用 Apple Silicon Mac、Xcode、Node.js 22.12+、npm 和稳定版 Rust 工具链。若通过 rustup 安装且当前终端找不到 Cargo，先执行 `source "$HOME/.cargo/env"`。

```sh
npm ci
npm run desktop
```

界面依赖 Tauri 提供的本机命令。单独启动 Vite 无法操作桌面窗口。

```sh
npm test
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings
npm run bundle
```

本机构建产物位于 `src-tauri/target/release/bundle/macos/Personal Workbench.app`。该包用于本机验证，未做公开分发公证。

## 数据与边界

- React + TypeScript 渲染主窗口、快捷面板和浮窗。Rust 按调用窗口限制命令，统一管理窗口、样例服务、活动记录和资料筛选。
- SQLite 位于应用数据目录的 `m0.sqlite3`，仅保存最近 40 条验证操作，写入时清理超过 90 天的记录。可在「活动记录」清空。设置 `WORKBENCH_M0_EPHEMERAL=1` 可用内存数据库验证。
- 样例服务只在本机回环地址分配随机端口，不接收控制指令。停止操作需要当前实例授权。临时便笺和 AI 输入正文不写入数据库。
- macOS 只检查预览权限，不请求录屏、不采集屏幕。验证范围、限制与后续工作见 [M0 验证清单](docs/M0.md)。

## 路线图

| 阶段 | 目标 |
| --- | --- |
| M0 | 验证桌面交互、权限和数据边界 |
| M1 | 真实目录、多个启动方案、三个入口共用启动状态 |
| M2 | 项目布局、模板更新提醒、素材索引与分布 |
| M3 | 应用与六类服务管理、资源监控及异常提醒 |
| M4 | 自动工作记录、补查、手动笔记与保留期限 |
| M5 | 按项目授权的汇总、局部补充、报告同步和交接 |
| M6 | Mac 安装包与跨两天的实际试用 |
