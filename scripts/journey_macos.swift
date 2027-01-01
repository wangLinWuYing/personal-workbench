// Run from repo root after npm run build. Only this process sees the fixture.
// No Tauri backend, shared web storage, application windows or input events.
import AppKit
import WebKit

let args = CommandLine.arguments
let scenes = [
    "arrange": "mist",
    "ink": "stars",
    "compact": "lake",
    "plan": "mist",
    "handover": "mist",
    "art": "lake",
    "denied": "glow",
    "draft": "stars",
    "empty": "glow",
    "focus": "lake",
    "folio": "mist",
    "hidden": "lake",
    "home": "mist",
    "longfolio": "mist",
    "memory": "mist",
    "packed": "lake",
    "place": "mist",
    "proof": "lake",
    "recap": "lake",
    "reconnect": "lake",
    "restore": "mist",
    "small": "stars",
    "suite": "mist",
    "switch": "lake",
    "ticket": "glow",
    "timer": "mist",
    "trips": "lake",
    "views": "mist",
]
if args.count == 2 && args[1] == "--list" {
    for scene in scenes.keys.sorted() { print(scene) }
    exit(0)
}
guard args.count >= 2, let scene = scenes[args[1]] else {
    print("Choose one of", scenes.keys.sorted(), "and optionally a PNG path")
    exit(2)
}
let test = args[1]
let small = ["compact", "draft", "memory", "small", "suite", "focus", "timer", "restore"].contains(test)
let frame = NSRect(x: 0, y: 0, width: small ? 880 : 1170, height: small ? 640 : 845)
let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let config = WKWebViewConfiguration()
config.websiteDataStore = .nonPersistent()
let web = WKWebView(frame: frame, configuration: config)
let win = NSWindow(contentRect: frame, styleMask: .borderless, backing: .buffered, defer: false)
win.contentView = web

let assets = try FileManager.default.contentsOfDirectory(atPath: "dist/assets")
func read(_ path: String) throws -> String {
    try String(contentsOfFile: path, encoding: .utf8)
}
func bundle(_ suffix: String) throws -> String {
    let names = assets.filter { $0.hasPrefix("index-") && $0.hasSuffix(suffix) }
    guard names.count == 1 else { print("Run npm run build first"); exit(2) }
    return try read("dist/assets/" + names[0])
}
let html = """
<!DOCTYPE html><html lang="zh-CN"><head><meta charset="utf-8">
<style>\(try bundle(".css")) *{transition:none!important;animation:none!important}</style>
</head><body><div id="root"></div>
<script>const SCENE='\(scene)', TEST='\(test)';\(try read("scripts/journey_fixture.js"))</script>
<script type="module">\(try bundle(".js"))</script></body></html>
"""
web.loadHTMLString(html, baseURL: nil)

func finish() {
    print("PASS", test)
    guard args.count == 3 else { exit(0) }
    let options = WKSnapshotConfiguration()
    options.snapshotWidth = NSNumber(value: frame.width * 2 / win.backingScaleFactor)
    web.takeSnapshot(with: options) { image, error in
        guard let data = image?.tiffRepresentation,
              let png = NSBitmapImageRep(data: data)?.representation(using: .png, properties: [:])
        else { print(error as Any); exit(2) }
        do { try png.write(to: URL(fileURLWithPath: args[2])) }
        catch { print(error); exit(2) }
        exit(0)
    }
}

func poll() {
    web.evaluateJavaScript("window.errors?.join(' | ') || window.testStatus || ''") { value, error in
        if let error { print(error); exit(1) }
        if let result = value as? String, !result.isEmpty {
            guard result == "ok" else { print(result); exit(1) }
            finish()
        } else {
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) { poll() }
        }
    }
}
poll()
DispatchQueue.main.asyncAfter(deadline: .now() + 40) { print("Timeout", test); exit(1) }
app.run()
