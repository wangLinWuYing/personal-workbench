#!/bin/bash
# The temporary app has one ordinary window. No existing apps are selected.
set -eu
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
app="$dir/WorkbenchGeometryFixture.app"
mkdir -p "$app/Contents/MacOS"
touch "$dir/sample.txt"
cat > "$app/Contents/Info.plist" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>test.personalworkbench.geometry</string>
<key>CFBundleExecutable</key><string>Probe</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSUIElement</key><true/>
</dict></plist>
EOF
cat > "$dir/probe.m" <<'EOF'
#import <AppKit/AppKit.h>
int main(int argc,char **argv) {
    @autoreleasepool {
        alarm(15);
        [NSApplication sharedApplication];
        NSWindow *w = [[NSWindow alloc] initWithContentRect:NSMakeRect(100,100,360,250)
            styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskResizable|NSWindowStyleMaskMiniaturizable
            backing:NSBackingStoreBuffered defer:NO];
        w.title = @"工作台 · 窗口位置测试";
        w.representedURL = [NSURL fileURLWithPath:[NSString stringWithUTF8String:argv[1]]];
        [w orderFront:nil];
        [NSApp run];
        [w orderOut:nil];
    }
}
EOF
xcrun clang -fobjc-arc -framework AppKit "$dir/probe.m" -o "$app/Contents/MacOS/Probe"
xcrun clang -Wall -Wextra -Werror -fobjc-arc -fblocks -framework AppKit -framework ApplicationServices -framework UniformTypeIdentifiers -framework ImageIO scripts/placement_macos.m -o "$dir/placement"
"$dir/placement" "$app"
