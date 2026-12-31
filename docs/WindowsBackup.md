# Windows 备份写入回归

基线为 `f037616`。[Windows 作业 164100164600](https://github.com/wangLinWuYing/personal-workbench/actions/runs/52998995650/job/164100164600) 完成编译，92 项通过，5 项失败。手动快照、过期清理、损坏备份处理、旧库升级恢复和项目选择迁移均在创建备份时遇到系统错误 5。macOS 同一提交通过。

## 文件同步

旧流程在 SQLite 完成快照后，通过 [File::open](https://doc.rust-lang.org/std/fs/struct.File.html#method.open) 以只读方式重新打开临时文件并调用 `sync_all`。Windows 的 [FlushFileBuffers](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-flushfilebuffers) 需要带写权限的句柄。

现在保留独占新建临时文件时取得的可写句柄。SQLite 复制、清理、压缩和校验结束，关闭连接后，用这个句柄同步，再关闭句柄、计算摘要并重命名。同步失败会返回错误，清理临时文件。只有新建成功才接管文件清理，避免路径冲突时删除已有文件。原有备份格式、目录权限及 v7 结构不变。

## 复查

从仓库根目录运行。原 Windows 作业使用最后一条命令。下列 Rust 用例均使用合成项目。

```sh
npm run build
cargo test --manifest-path src-tauri/Cargo.toml --locked -- workspace::backups:: migration_preserves_selected_project
cargo test --manifest-path src-tauri/Cargo.toml --locked
```

- 写权限用例在临时文件上将长度设为当前值，再同步并验证备份。macOS 允许只读句柄同步，加入这个检查后，原逻辑在本机失败，修复后通过。
- 错误用例模拟磁盘同步失败，检查无残留临时文件、上次备份仍可校验、原库草稿与授权仍在。另有同名临时文件冲突测试。
- 本地 macOS 通过 106 项 Rust 测试、4 项前端测试、原生检查及 14 个 WebKit 模拟场景。按 [候选包验证方法](Daily7.md) 运行 `scripts/smoke_macos.py`，另检查迁移前备份唯一、摘要正确、保留原项目和选中状态，重启后文件名不变。
- 在独立候选程序上，用全新绝对路径的 `WORKBENCH_TEST_DIR` 和两个合成项目，未设置 `WORKBENCH_M0_EPHEMERAL`。从「窗口与权限」创建并校验手动备份，修改合成笔记后恢复，再恢复自动生成的恢复前备份。两次重启分别读回修改前、修改后的正文，草稿未进入备份。另经首页及菜单快捷面板各启动一个项目，往返切换后核对启动回执和重启状态。未测试系统全局快捷键。

## 验证边界

Mac 上以 `x86_64-pc-windows-msvc` 做了 Rust 测试目标的 `cargo check` 和全目标 Clippy 检查。此步使用 `LIBSQLITE3_SYS_USE_PKG_CONFIG=1`，未编译随包 SQLite C 源码或链接 MSVC 可执行文件。另以 LLVM-MinGW 和 `x86_64-pc-windows-gnullvm` 执行 `cargo test --locked --no-run`，包含随包 SQLite，成功链接出 Windows x64 测试程序。

未在 Windows 上执行测试程序，未验证 NSIS 安装包。原 CI 结果仍对应旧提交。Windows 运行验收以修复提交在真实 Windows 环境中执行全部测试为准。
