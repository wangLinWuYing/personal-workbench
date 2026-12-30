#!/bin/bash
# Package just the signed app, installation instructions and Applications link.
set -euo pipefail
cd "$(dirname "$0")/.."
target="${CARGO_TARGET_DIR:-src-tauri/target}"
output="$target/release/bundle/dmg"
app="$target/release/bundle/macos/Personal Workbench.app"
info="$app/Contents/Info.plist"
version=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$info")
arch=$(lipo -archs "$app/Contents/MacOS/personal-workbench" | tr ' ' '-')
[[ "$version" == "$(node -p 'require("./package.json").version')" ]]
codesign --verify --deep --strict "$app"
mkdir -p "$output"
stage=$(mktemp -d "$output/build.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/volume"
ditto "$app" "$stage/volume/Personal Workbench.app"
ln -s /Applications "$stage/volume/Applications"
cat > "$stage/volume/安装说明.txt" <<EOF
个人工作台 $version · $arch · Mac 本机试用

1. 在菜单栏退出旧版个人工作台。关闭主窗口后应用仍会运行。
2. 将 Personal Workbench 拖到 Applications。若已有同名应用，先确认旧版已备份。
3. 推出磁盘映像，从应用程序文件夹打开。此试用版使用临时签名，未经公证。若 macOS 拒绝打开，请从可信源码在本机构建。
4. 在「窗口与权限」查看备份和权限。首次升级会备份旧项目库，备份保留 7 天。
5. 恢复会在下次打开时执行，需重新确认 AI 和服务接管授权。项目源文件与钥匙串密钥均不在备份中。

应用包不含个人项目、账号或工作记录。移除应用本身不会删除本机项目库。
EOF
name="Personal-Workbench-$version-$arch.dmg"
hdiutil create -quiet -fs HFS+ -format UDZO -volname "Personal Workbench $version" \
  -srcfolder "$stage/volume" "$stage/$name"
hdiutil verify -quiet "$stage/$name"
mv "$stage/$name" "$output/$name"
(cd "$output" && shasum -a 256 "$name" > "$name.sha256" && shasum -a 256 -c "$name.sha256")
echo "$output/$name"
