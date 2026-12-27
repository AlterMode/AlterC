// ui-act — tiny scripted-input runner for local-eyes (macOS).
// local-eyes — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani)
// https://github.com/mortezabahmani/local-eyes
// License: Local-Eyes Restricted Commercial License 1.0 (LERCL-1.0, see LICENSE).
// Attribution and link are required for any use; commercial use is reserved to the Licensor.
// Runs a JSON list of steps against one window without bringing it to the front:
//   ui-act --window-id 251 --steps '[{"click":[2026,52]},{"wait":0.4},{"type":"hello"},{"key":"cmd+a"}]'
// Steps: {"click":[x,y]} window-pixel coords, {"type":"text"} via clipboard paste,
// {"key":"cmd+a"} key combo, {"wait":0.5} seconds. No daemon, no state kept.
import Foundation
import AppKit
import ApplicationServices
import CoreGraphics

struct Step {
    let click: [Double]?
    let text: String?
    let key: String?
    let wait: Double?
}
func fail(_ msg: String) -> Never {
    FileHandle.standardError.write(("ui-act: " + msg + "\n").data(using: .utf8)!)
    exit(1)
}
func findWindow(id: Int) -> (pid: pid_t, bounds: CGRect) {
    let opts: CGWindowListOption = [.optionAll]
    guard let list = CGWindowListCopyWindowInfo(opts, kCGNullWindowID) as? [[String: Any]] else { fail("no window list") }
    for w in list {
        guard let wid = w[kCGWindowNumber as String] as? Int, wid == id else { continue }
        let pid = (w[kCGWindowOwnerPID as String] as? Int) ?? 0
        let b = w[kCGWindowBounds as String] as? [String: Any]
        let rect = CGRect(x: b?["X"] as? Double ?? 0, y: b?["Y"] as? Double ?? 0,
                          width: b?["Width"] as? Double ?? 0, height: b?["Height"] as? Double ?? 0)
        return (pid_t(pid), rect)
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
        print("usage: ui-act --window-id ID --steps '<json array>' | --file path")
        exit(0)
    default: break
    }
    i += 1
}
guard let wid = windowID, let raw = stepsText else { fail("need --window-id and --steps/--file") }
let (pid, bounds) = findWindow(id: wid)
let winX = bounds.origin.x, winY = bounds.origin.y
let source = CGEventSource(stateID: .hidSystemState)
// Bring the target app to the front. NSRunningApplication.activate alone did not
// make System Settings frontmost on macOS 27; AX frontmost + open fallback does.
let axApp = AXUIElementCreateApplication(pid)
AXUIElementSetAttributeValue(axApp, kAXFrontmostAttribute as CFString, kCFBooleanTrue)
NSRunningApplication(processIdentifier: pid)?.activate(options: [.activateAllWindows])
usleep(300000)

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
func clickAt(_ x: Double, _ y: Double, count: Int = 1) {
    let pt = CGPoint(x: winX + x, y: winY + y)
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

guard let data = raw.data(using: .utf8),
      let arr = try? JSONSerialization.jsonObject(with: data) as? [[String: Any]] else {
    fail("--steps must be a JSON array of objects")
}
var count = 0
for item in arr {
    if let c = item["click"] as? [Double], c.count == 2 {
        clickAt(c[0], c[1], count: item["count"] as? Int ?? 1); count += 1
    } else if let c = item["click"] as? [Int], c.count == 2 {
        clickAt(Double(c[0]), Double(c[1]), count: item["count"] as? Int ?? 1); count += 1
    } else if let t = item["type"] as? String {
        if item["paste"] as? Bool == true { pasteText(t) } else { typeText(t) }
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
print("ok \(count) steps window=\(wid) pid=\(pid)")
