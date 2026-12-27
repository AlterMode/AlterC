// ui-act — tiny scripted-input and local scan runner for local-eyes (macOS).
// local-eyes — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani)
// https://github.com/mortezabahmani/local-eyes
// License: Local-Eyes Restricted Commercial License 1.0 (LERCL-1.0, see LICENSE).
// Attribution and link are required for any use; commercial use is reserved to the Licensor.
//
// Runs a JSON list of steps against one window. Brings the target app to the
// front, moves the pointer, and can call the sibling ui-scan binary for
// clickText / waitText steps. No daemon, no state kept between runs.
//
// Steps:
//   {"click":[x,y],"count":1}          click at window-relative pixel
//   {"type":"text","paste":false}      Unicode typing (or clipboard paste)
//   {"key":"cmd+a"}                    key chord
//   {"wait":0.5}                       sleep seconds
//   {"clickText":"Save","screen":false,"timeout":1.5,"regex":false,"exact":false}
//                                       poll ui-scan until text matches, click center
//   {"waitText":"Saved","screen":false,"timeout":1.5,"regex":false,"exact":false}
//                                       poll ui-scan until text matches
import Foundation
import AppKit
import ApplicationServices
import CoreGraphics

func fail(_ msg: String) -> Never {
    FileHandle.standardError.write(("ui-act: " + msg + "\n").data(using: .utf8)!)
    exit(1)
}
func findWindow(id: Int) -> (pid: pid_t, bounds: CGRect, owner: String, title: String, onScreen: Bool) {
    let all = (CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]]) ?? []
    let onscreenIds = Set(((CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]]) ?? []).compactMap { $0[kCGWindowNumber as String] as? Int })
    for w in all {
        guard let wid = w[kCGWindowNumber as String] as? Int, wid == id else { continue }
        let pid = (w[kCGWindowOwnerPID as String] as? Int) ?? 0
        let owner = (w[kCGWindowOwnerName as String] as? String) ?? ""
        let title = (w[kCGWindowName as String] as? String) ?? ""
        let b = w[kCGWindowBounds as String] as? [String: Any]
        let rect = CGRect(x: b?["X"] as? Double ?? 0, y: b?["Y"] as? Double ?? 0,
                          width: b?["Width"] as? Double ?? 0, height: b?["Height"] as? Double ?? 0)
        return (pid_t(pid), rect, owner, title, onscreenIds.contains(wid))
    }
    fail("window \(id) not found")
}

var windowID: Int?
var stepsText: String?
var i = 1
let args = CommandLine.arguments
while i < args.count {
    switch args[i] {
    case "--window-id":
        i += 1; if i < args.count { windowID = Int(args[i].replacingOccurrences(of: "w-", with: "")) }
    case "--steps":
        i += 1; if i < args.count { stepsText = args[i] }
    case "--file":
        i += 1; if i < args.count, let s = try? String(contentsOfFile: args[i], encoding: .utf8) { stepsText = s }
    case "--help", "-h":
        print("""
        usage: ui-act --window-id ID --steps '<json array>' | --file path
        steps: click, type, key, wait, clickText, waitText
        clickText/waitText scan with ui-scan, polling until timeout seconds (default 1.5).
        """)
        exit(0)
    default: break
    }
    i += 1
}
guard let wid = windowID, let raw = stepsText else { fail("need --window-id and --steps/--file") }
let (pid, bounds, _, initialTitle, windowOnScreen) = findWindow(id: wid)
let winX = bounds.origin.x, winY = bounds.origin.y
if !windowOnScreen {
    FileHandle.standardError.write("ui-act: warning: window \(wid) is off-screen; global pointer clicks may not reach it (use ui-ax for native controls)\n".data(using: .utf8)!)
}
let source = CGEventSource(stateID: .hidSystemState)
// Bring the target app to the front. NSRunningApplication.activate alone did not
// make System Settings frontmost on macOS 27; AX frontmost + activate does.
let axApp = AXUIElementCreateApplication(pid)
AXUIElementSetAttributeValue(axApp, kAXFrontmostAttribute as CFString, kCFBooleanTrue)
NSRunningApplication(processIdentifier: pid)?.activate(options: [.activateAllWindows])
usleep(300000)

func uiScanPath() -> String {
    let exe = URL(fileURLWithPath: CommandLine.arguments[0]).standardizedFileURL
    let sibling = exe.deletingLastPathComponent().appendingPathComponent("ui-scan").path
    let fm = FileManager.default
    if fm.isExecutableFile(atPath: sibling) { return sibling }
    let homeBin = NSString(string: "~/.local/bin/ui-scan").expandingTildeInPath
    if fm.isExecutableFile(atPath: homeBin) { return homeBin }
    return "ui-scan"
}

struct ScanElem {
    let kind: String
    let text: String
    let cx: Double
    let cy: Double
    let conf: Double
}
struct ScanResult {
    let matches: [ScanElem]
    let scanMs: Int
    let total: Int
}

// Run one ui-scan filtered by --grep; stderr stays out of the model's context.
func singleScan(windowID: Int, screen: Bool, pattern: String, regex: Bool, exact: Bool) -> ScanResult? {
    let escaped = NSRegularExpression.escapedPattern(for: pattern)
    let grepPattern: String
    if regex { grepPattern = pattern }
    else if exact { grepPattern = "^" + escaped + "$" }
    else { grepPattern = escaped }
    var args = [uiScanPath(), "--json", "--grep", grepPattern]
    if !screen { args += ["--window-id", String(windowID)] }
    let p = Process()
    p.executableURL = URL(fileURLWithPath: args[0])
    p.arguments = Array(args.dropFirst())
    let outPipe = Pipe(), errPipe = Pipe()
    p.standardOutput = outPipe
    p.standardError = errPipe
    do { try p.run() } catch { return nil }
    p.waitUntilExit()
    let data = outPipe.fileHandleForReading.readDataToEndOfFile()
    _ = errPipe.fileHandleForReading.readDataToEndOfFile()
    guard p.terminationStatus == 0,
          let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return nil }
    let ms = obj["ms"] as? [String: Any] ?? [:]
    let scanMs = (ms["capture"] as? Int ?? 0) + (ms["load"] as? Int ?? 0) + (ms["ocr"] as? Int ?? 0) + (ms["detect"] as? Int ?? 0)
    let total = obj["total"] as? Int ?? 0
    var matches: [ScanElem] = []
    for raw in obj["elements"] as? [[String: Any]] ?? [] {
        let kind = raw["kind"] as? String ?? ""
        let text = raw["text"] as? String ?? ""
        let c = raw["center"] as? [NSNumber] ?? []
        guard c.count == 2 else { continue }
        if exact && !regex && text != pattern { continue }
        let conf = (raw["conf"] as? NSNumber)?.doubleValue ?? 0
        matches.append(ScanElem(kind: kind, text: text, cx: c[0].doubleValue, cy: c[1].doubleValue, conf: conf))
    }
    return ScanResult(matches: matches, scanMs: scanMs, total: total)
}

// Poll ui-scan until pattern appears or timeout. Returns match + metrics.
func pollScan(windowID: Int, screen: Bool, pattern: String, regex: Bool, exact: Bool, timeout: Double) -> (ScanElem?, Int, Int, Int) {
    let deadline = Date().addingTimeInterval(max(0.05, timeout))
    var scans = 0
    var scanMs = 0
    var lastTotal = 0
    while true {
        scans += 1
        if let r = singleScan(windowID: windowID, screen: screen, pattern: pattern, regex: regex, exact: exact) {
            scanMs += r.scanMs
            lastTotal = r.total
            if let hit = r.matches.first { return (hit, scans, scanMs, lastTotal) }
        }
        let remaining = deadline.timeIntervalSinceNow
        if remaining <= 0 { return (nil, scans, scanMs, lastTotal) }
        usleep(useconds_t(min(0.14, remaining) * 1_000_000))
    }
}

func postKey(_ keyCode: CGKeyCode, flags: CGEventFlags = []) {
    let down = CGEvent(keyboardEventSource: source, virtualKey: keyCode, keyDown: true)
    down?.flags = flags
    let up = CGEvent(keyboardEventSource: source, virtualKey: keyCode, keyDown: false)
    up?.flags = flags
    down?.post(tap: .cghidEventTap)
    usleep(18000)
    up?.post(tap: .cghidEventTap)
}

func keyCode(_ name: String) -> CGKeyCode? {
    let map: [String: CGKeyCode] = [
        "a": 0, "s": 1, "d": 2, "f": 3, "h": 4, "g": 5, "z": 6, "x": 7, "c": 8, "v": 9,
        "b": 11, "q": 12, "w": 13, "e": 14, "r": 15, "y": 16, "t": 17,
        "1": 18, "2": 19, "3": 20, "4": 21, "6": 22, "5": 23, "=": 24, "9": 25,
        "7": 26, "-": 27, "8": 28, "0": 29, "]": 30, "o": 31, "u": 32, "[": 33,
        "i": 34, "p": 35, "return": 36, "enter": 36, "l": 37, "j": 38, "'": 39,
        "k": 40, ";": 41, "\\": 42, ",": 43, "/": 44, "n": 45, "m": 46, ".": 47,
        "tab": 48, "space": 49, "delete": 51, "backspace": 51, "escape": 53,
        "left": 123, "right": 124, "down": 125, "up": 126
    ]
    return map[name.lowercased()]
}
func sendKeyChord(_ chord: String) {
    let parts = chord.lowercased().split(separator: "+").map(String.init)
    guard let keyName = parts.last, let code = keyCode(keyName) else { fail("unknown key in chord '\(chord)'") }
    var flags: CGEventFlags = []
    for m in parts.dropLast() {
        switch m {
        case "cmd", "command", "meta": flags.insert(.maskCommand)
        case "shift": flags.insert(.maskShift)
        case "alt", "option": flags.insert(.maskAlternate)
        case "ctrl", "control": flags.insert(.maskControl)
        default: fail("unknown modifier '\(m)'")
        }
    }
    postKey(code, flags: flags)
}
func clickGlobal(_ gx: Double, _ gy: Double, count: Int = 1) {
    let pt = CGPoint(x: gx, y: gy)
    let move = CGEvent(mouseEventSource: source, mouseType: .mouseMoved, mouseCursorPosition: pt, mouseButton: .left)
    move?.post(tap: .cghidEventTap)
    usleep(25000)
    for n in 1...max(1, count) {
        let down = CGEvent(mouseEventSource: source, mouseType: .leftMouseDown, mouseCursorPosition: pt, mouseButton: .left)
        let up = CGEvent(mouseEventSource: source, mouseType: .leftMouseUp, mouseCursorPosition: pt, mouseButton: .left)
        down?.setIntegerValueField(.mouseEventClickState, value: Int64(n))
        up?.setIntegerValueField(.mouseEventClickState, value: Int64(n))
        down?.post(tap: .cghidEventTap)
        usleep(22000)
        up?.post(tap: .cghidEventTap)
        usleep(35000)
    }
}
func clickAt(_ x: Double, _ y: Double, count: Int = 1) {
    clickGlobal(winX + x, winY + y, count: count)
}
func typeText(_ text: String) {
    // Typed as real key events with Unicode payload; no clipboard changes.
    for ch in text {
        let units = Array(String(ch).utf16)
        let down = CGEvent(keyboardEventSource: source, virtualKey: 0, keyDown: true)
        down?.keyboardSetUnicodeString(stringLength: units.count, unicodeString: units)
        let up = CGEvent(keyboardEventSource: source, virtualKey: 0, keyDown: false)
        up?.keyboardSetUnicodeString(stringLength: units.count, unicodeString: units)
        down?.post(tap: .cghidEventTap)
        usleep(9000)
        up?.post(tap: .cghidEventTap)
        usleep(16000)
    }
}
func pasteText(_ text: String) {
    let pb = NSPasteboard.general
    let saved = pb.string(forType: .string)
    pb.clearContents()
    pb.setString(text, forType: .string)
    usleep(35000)
    postKey(9, flags: .maskCommand)
    usleep(160000)
    pb.clearContents()
    if let old = saved { pb.setString(old, forType: .string) }
}
func boolArg(_ item: [String: Any], _ key: String, default def: Bool = false) -> Bool {
    if let b = item[key] as? Bool { return b }
    if let n = item[key] as? Int { return n != 0 }
    return def
}
func doubleArg(_ item: [String: Any], _ key: String, default def: Double) -> Double {
    if let d = item[key] as? Double { return d }
    if let n = item[key] as? Int { return Double(n) }
    return def
}
func q(_ s: String) -> String {
    let d = try! JSONSerialization.data(withJSONObject: [s], options: [])
    let str = String(data: d, encoding: .utf8)!
    return String(str.dropFirst().dropLast())
}

guard let data = raw.data(using: .utf8),
      let arr = try? JSONSerialization.jsonObject(with: data) as? [[String: Any]] else {
    fail("--steps must be a JSON array of objects")
}
let flowStart = Date()
var count = 0
for item in arr {
    if let c = item["click"] as? [Double], c.count == 2 {
        clickAt(c[0], c[1], count: item["count"] as? Int ?? 1); count += 1
    } else if let c = item["click"] as? [Int], c.count == 2 {
        clickAt(Double(c[0]), Double(c[1]), count: item["count"] as? Int ?? 1); count += 1
    } else if let target = item["clickText"] as? String {
        let screen = boolArg(item, "screen")
        let regex = boolArg(item, "regex")
        let exact = boolArg(item, "exact")
        let timeout = doubleArg(item, "timeout", default: 1.5)
        let t0 = Date()
        let (hit, scans, scanMs, total) = pollScan(windowID: wid, screen: screen, pattern: target, regex: regex, exact: exact, timeout: timeout)
        guard let m = hit else {
            fail("clickText \(q(target)) not found within \(timeout)s (screen=\(screen) scans=\(scans) scan_ms=\(scanMs) total_elements=\(total))")
        }
        if screen {
            clickGlobal(m.cx, m.cy)
        } else {
            clickGlobal(winX + m.cx, winY + m.cy)
        }
        usleep(60000)
        let wall = Int(Date().timeIntervalSince(t0) * 1000)
        print("clickText \(q(target)) -> \(m.kind) \(q(m.text)) c=\(Int(m.cx)),\(Int(m.cy)) scans=\(scans) wall=\(wall)ms")
        count += 1
    } else if let target = item["waitText"] as? String {
        let screen = boolArg(item, "screen")
        let regex = boolArg(item, "regex")
        let exact = boolArg(item, "exact")
        let timeout = doubleArg(item, "timeout", default: 1.5)
        let t0 = Date()
        let (hit, scans, scanMs, total) = pollScan(windowID: wid, screen: screen, pattern: target, regex: regex, exact: exact, timeout: timeout)
        guard let m = hit else {
            fail("waitText \(q(target)) timed out after \(timeout)s (screen=\(screen) scans=\(scans) scan_ms=\(scanMs) total_elements=\(total))")
        }
        let wall = Int(Date().timeIntervalSince(t0) * 1000)
        print("waitText \(q(target)) -> \(m.kind) \(q(m.text)) c=\(Int(m.cx)),\(Int(m.cy)) scans=\(scans) wall=\(wall)ms")
        count += 1
    } else if let target = item["waitTitle"] as? String {
        let timeout = doubleArg(item, "timeout", default: 2.0)
        let exact = boolArg(item, "exact")
        let t0 = Date()
        let deadline = t0.addingTimeInterval(max(0.05, timeout))
        var matched = false
        var currentTitle = initialTitle
        while true {
            if let w = (CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]])?.first(where: {
                ($0[kCGWindowNumber as String] as? Int) == wid
            }) {
                currentTitle = (w[kCGWindowName as String] as? String) ?? ""
            }
            let a = currentTitle.lowercased(), b = target.lowercased()
            if exact ? (a == b) : a.contains(b) { matched = true; break }
            if Date() >= deadline { break }
            usleep(60000)
        }
        let ms = Int(Date().timeIntervalSince(t0) * 1000)
        if !matched { fail("waitTitle \(q(target)) timed out after \(timeout)s (current=\(q(currentTitle)))") }
        print("waitTitle \(q(target)) -> title=\(q(currentTitle)) wall=\(ms)ms")
        count += 1
    } else if let t = item["type"] as? String {
        let mode = ((item["mode"] as? String) ?? "").lowercased()
        let explicitPaste = item["paste"] as? Bool
        let useUnicode = mode == "unicode" || mode == "keys" || (explicitPaste == false && mode.isEmpty)
        if useUnicode { typeText(t) } else { pasteText(t) } // paste is the safe default for native fields (Finder inline rename)
        count += 1
    } else if let t = item["fill"] as? String {
        pasteText(t)
        count += 1
    } else if let k = item["key"] as? String {
        sendKeyChord(k); count += 1
    } else if let w = item["wait"] as? Double {
        usleep(useconds_t(max(0, w) * 1_000_000)); count += 1
    } else if let w = item["wait"] as? Int {
        usleep(useconds_t(max(0, w) * 1_000_000)); count += 1
    } else {
        fail("bad step: \(item)")
    }
}
let elapsed = Int(Date().timeIntervalSince(flowStart) * 1000)
print("ok \(count) steps window=\(wid) pid=\(pid) elapsed=\(elapsed)ms")
