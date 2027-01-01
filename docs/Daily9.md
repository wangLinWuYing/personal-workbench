# v0.17.0 · 今日安排

![首页示例，全部使用合成数据](day-plan.png)

## 从选事到收工

1. 从首页「待安排」点右箭头，把任务加入「今天做」。也可点「添加待办」，选项目后按 ⌘ / Ctrl + Enter。「工作记忆」和「下一站」里的项目待办在这里也能看到。点标题可编辑原记录。
2. 点向上箭头将一件事排到最前，左箭头把它移回待安排。顺序跨项目共用。昨天留下的事标「接续」。窄窗口切成三个标签，每栏每页 12 条。点「今日安排」可折叠并记住偏好。
3. 点「专注」直接给该任务所属项目计时 25 分钟。当前项目不变，计时结束也不会代为完成。点回形针会切换到所属项目并打开对应车票。资料仍由你决定是否补开。
4. 完成和恢复使用原待办的版本检查与报告影响提示。恢复后回到原先的安排位置。完成时间按本机日历统计，升级前没有准确完成时间的旧记录不会计入今天。
5. 「收工小结」取当前项目范围及搜索条件下所有页的今日完成和剩余安排，不含待安排。超过 2,000 条或项目名与正文合计超过 1 MiB 时请缩小范围。可以先改写再复制，关闭预览即放弃改写，原记录不变。不调用外部模型。

[查看墨砚深色示例](day-plan-ink.png)

## 数据与恢复

v7 库增建 day_plan 表，待办 ID 为外键，排序不修改笔记正文和修订号。删除笔记、移除项目或把待办改成普通笔记会移除安排。恢复比较里的「已安排」是未完成待办的子集，排除已完成的历史条目。恢复旧备份会按当时的数据还原，原本没有安排的库保留待办、安排为空。恢复前产生回退备份。未保存的计时与本机草稿仍然不进备份。

## 复查

在 macOS 仓库根目录执行。候选包检查只在临时目录创建合成项目。WebKit 场景使用生产前端与模拟命令返回值，不读取桌面窗口或真实项目。

```sh
set -e
npm run build
npm test
npm run test:macos
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings
workdir="$(mktemp -d)"
xcrun swiftc -warnings-as-errors scripts/journey_macos.swift -o "$workdir/scenes"
for scene in $("$workdir/scenes" --list); do "$workdir/scenes" "$scene"; done
export CARGO_TARGET_DIR="$workdir/target"
npm run bundle
python3 scripts/smoke_macos.py
python3 scripts/plan_restore_macos.py
```

- 本轮本机通过 124 项 Rust 测试、4 项前端测试、macOS 原生检查、Clippy 和 28 个 WebKit 场景。handover 验证在项目甲的首页为乙计时，点回形针后进入乙的指定车票，没有启动项目或打开附件。
- 签名候选包用两个合成项目完成升级、快照校验、重启。一次进程创建到库初始化耗时 683 毫秒，未测首屏可交互时间。另一组在候选退出时写入两条同名任务和恢复请求，候选负责实际升级、恢复和回退。四次启动共 9.00 秒，含每次 2 秒的等待，项目归属、排序和完成时间一致。
- 可选的 `python3 scripts/plan_macos.py` 需同一候选构建路径、已解锁桌面和现有辅助功能权限。本次锁屏，未验收真实窗口点击、系统全局快捷键、剪贴板写入或第三方联动。脚本不申请权限，条件不满足时返回 77。
- 本机交叉编译并链接了 Windows x64 测试程序，未在本机运行 Windows 或验证 NSIS 安装。
