# 项目续接、专注和恢复验证

本轮沿用项目库 v7。在草稿表增加附件键，旧草稿默认没有附件。新增单行专注表，项目删除时一并清除。恢复旧备份时也会在副本中执行兼容升级。

## 本机复查

在 Mac 仓库根目录运行。界面场景只用合成数据和模拟 IPC，可以在不启动桌面应用的情况下检查页面。先结束场景检查再打包，避免重建 dist 时替换脚本输入。

```bash
set -e
npm run build
npm test
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked -- -D warnings
npm run test:macos
run=$(mktemp -d)
xcrun swiftc -warnings-as-errors scripts/journey_macos.swift -o "$run/check"
"$run/check" --list > "$run/scenes"
while read -r scene; do
  "$run/check" "$scene" "$run/$scene.png"
done < "$run/scenes"
export CARGO_TARGET_DIR="$run/target"
npm run bundle
python3 scripts/smoke_macos.py
```

`smoke_macos.py` 复制候选包，通过全新绝对路径 `WORKBENCH_TEST_DIR` 启动，移除 `WORKBENCH_M0_EPHEMERAL`。验证迁移前备份、两个项目、当前选择、SQLite 完整性和重启。下面的专项桌面操作另用相同隔离方式验证，不包含在默认脚本内。

## 专项验收

| 入口 | 验证方法与结果 |
| --- | --- |
| 首页与快捷面板 | 首页启动 Alpha，切到 Bravo，经工作台菜单打开快捷面板并回车启动。⌘0 往返两次，重启后仍选中 Bravo，两个目标的独立启动回执和项目库记录一致。可用 `python3 scripts/smoke_macos.py --interactive` 人工复查。 |
| 下一站 | 只勾选主目录，退出重开。勾选仍在，补上正文提交后草稿已清。另在同一项目保存两张车票，重启后翻到更早一张，重新检查仍在原票，再翻回最新一张。 |
| 素材改名 | 关联临时原件并保存车票。改名、重扫、核对完整新路径，确认后重启。车票仍引用原件。另以 Rust 覆盖同名替换、硬链接和候选失效。 |
| 项目专注 | 在 Alpha 填写任务，开始、暂停，切换到 Bravo 后退出。重启后从计时面板回到 Alpha，继续计时。退出后仅在测试库回拨起计时间模拟到点。再次启动后写入一条 Alpha 笔记，Bravo 没有该笔记。 |
| 本机备份 | 同时保留草稿和暂停计时，备份手动笔记，修改笔记后预览并取消。原状态未变。确认恢复、重启读回旧正文，再恢复自动备份读回新正文。两份备份均未收录草稿或计时。数量对比无法判断同数量的文字是否改动。 |
| 七日作品集 | 候选程序打开系统保存面板。候选窗口的自动取消未能稳定执行，另用独立 AppKit 程序验证真实面板取消返回值，用替代面板验证临时文件 UTF-8 写入、取消和写入失败。WebKit 检查剔除项、长文尾部及取消提示。 |
| 素序联动 | 模拟日历打不开，仍调用剪贴板暂停，重试只调用日历。未向任何真实外部应用发送内容。 |

## 覆盖范围

本轮最终业务代码通过 115 项 Rust 测试、4 项前端测试和 22 个 WebKit 场景。另通过 macOS 原生测试、Clippy、候选包本地签名校验。最终候选一次从创建进程到项目库初始化为 1068 毫秒，未测首屏可交互时间。

Windows x64 通过 LLVM-MinGW 交叉链接测试程序，包含随包 SQLite。未在 Windows 运行，未构建或验证 NSIS 安装程序。未验证系统全局快捷键、外部 AI 和第三方应用对请求的处理。
