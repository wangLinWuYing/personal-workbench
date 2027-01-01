// UI test driver. Refuse any process other than the disposable candidate.
// Never activate another app, post global keystrokes or use the clipboard.
import AppKit
import ApplicationServices

let args = CommandLine.arguments
guard AXIsProcessTrusted(),
      let session = CGSessionCopyCurrentDictionary() as? [String: Any],
      session["CGSSessionScreenIsLocked"] as? Bool != true else {
    fputs("SKIP: UI test requires an unlocked session with Accessibility access.\n", stderr)
    exit(77)
}
if args.count == 2 && args[1] == "check" { exit(0) }
guard args.count >= 4, let pid = Int32(args[1]),
      let app = NSRunningApplication(processIdentifier: pid),
      let path = app.bundleURL, path.path == args[2],
      path.lastPathComponent == "Launch Check.app",
      path.deletingLastPathComponent().lastPathComponent.hasPrefix("pwb-plan-")
else { exit(4) }

func read(_ node: AXUIElement, _ key: String) -> AnyObject? {
    var value: CFTypeRef?
    AXUIElementCopyAttributeValue(node, key as CFString, &value)
    return value
}
func find(_ node: AXUIElement, _ depth: Int = 0) -> AXUIElement? {
    guard depth < 32 else { return nil }
    if read(node, "AXRole") as? String == args[3] {
        let labels = ["AXTitle", "AXDescription", "AXHelp"].compactMap { read(node, $0) as? String }
        if labels.contains(where: { $0.contains(args[4]) }) { return node }
    }
    for child in read(node, "AXChildren") as? [AXUIElement] ?? [] {
        if let hit = find(child, depth + 1) { return hit }
    }
    return nil
}
if args[3] == "quit" { exit(app.terminate() ? 0 : 7) }
guard args.count >= 5 else { exit(4) }
let owner = AXUIElementCreateApplication(pid)
for _ in 0..<55 {
    let windows = read(owner, "AXWindows") as? [AXUIElement] ?? []
    if let el = windows.compactMap({ find($0) }).first {
        if args[3] == "AXTextArea" {
            guard args.count >= 6 else { exit(4) }
            if args[4] == "小结正文" {
                let text = read(el, "AXValue") as? String ?? ""
                if args.dropFirst(5).allSatisfy({ text.contains($0) }) { exit(0) }
            } else {
                guard AXUIElementSetAttributeValue(el, kAXFocusedAttribute as CFString, kCFBooleanTrue) == .success else { exit(6) }
                usleep(140000)
                let chars = Array(args[5].utf16)
                for down in [true, false] {
                    guard let event = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: down) else { exit(6) }
                    event.keyboardSetUnicodeString(stringLength: chars.count, unicodeString: chars)
                    event.postToPid(pid)
                    usleep(70000)
                }
                exit(0)
            }
        } else if AXUIElementPerformAction(el, kAXPressAction as CFString) == .success {
            exit(0)
        }
    }
    usleep(100000)
}
print("Missing control or expected text:", args[4])
exit(8)
