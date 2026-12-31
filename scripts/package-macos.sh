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
素序工作台（Personal Workbench）$version · $arch

1. 如果正在运行旧版，先在菜单栏退出。
2. 将 Personal Workbench 拖入右侧 Applications（应用程序）文件夹。
3. 首次打开如遇「无法验证开发者」提示：在「应用程序」中右键点击 Personal Workbench → 选择「打开」确认一次，之后即可直接双击启动。
4. 在「窗口与权限」中随时备份或恢复本机项目库；所有数据只保存在你自己的电脑上，开源永久免费。
EOF
name="Personal-Workbench-$version-$arch.dmg"
hdiutil create -quiet -fs HFS+ -format UDZO -volname "Personal Workbench $version" \
  -srcfolder "$stage/volume" "$stage/$name"
hdiutil verify -quiet "$stage/$name"
mv "$stage/$name" "$output/$name"
(cd "$output" && shasum -a 256 "$name" > "$name.sha256" && shasum -a 256 -c "$name.sha256")
echo "$output/$name"
