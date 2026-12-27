// ui-ax — small native accessibility helper for local-eyes (macOS).
// local-eyes — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani)
// https://github.com/mortezabahmani/local-eyes
// License: Local-Eyes Restricted Commercial License 1.0 (LERCL-1.0, see LICENSE).
// Attribution and link are required for any use; commercial use is reserved to the Licensor.
//
// Native apps with a rich accessibility tree (Finder, System Settings,
// Utterfinch, etc.) should use this layer first. It works even when an app's
// window is off-screen / hidden, unlike global pointer clicks.
//
// Commands:
//   ui-ax dump    --app NAME [--role R] [--name S] [--value V] [--json]
//   ui-ax click   --app NAME [--role R] --name S [--exact] [--index N]
//   ui-ax set     --app NAME [--role R] --name S --value V [--exact] [--index N]
//   ui-ax wait    --app NAME [--role R] [--name S] [--value V] [--timeout 2]
//   ui-ax windows --app NAME [--json]
// --app accepts an application name, bundle id, path, or process id.
import Foundation
import AppKit
import ApplicationServices
import CoreGraphics

func fail(_ msg: String) -> Never {
    FileHandle.standardError.write(("ui-ax: " + msg + "\n").data(using: .utf8)!)
    exit(1)
}
func q(_ s: String) -> String {
    let d = try! JSONSerialization.data(withJSONObject: [s], options: [])
    let str = String(data: d, encoding: .utf8)!
    return String(str.dropFirst().dropLast())
}
func expandPath(_ p: String) -> String { NSString(string: p).expandingTildeInPath }

func resolveApp(_ target: String) -> (pid: pid_t, name: String, bundle: String) {
    if let pid = pid_t(target) {
        if let app = NSRunningApplication(processIdentifier: pid) {
            return (pid, app.localizedName ?? "pid-\(pid)", app.bundleIdentifier ?? "")
        }
        fail("no running process with pid \(pid)")
    }
    let t = target.lowercased()
    let tName = (target as NSString).lastPathComponent.lowercased().replacingOccurrences(of: ".app", with: "")
    let apps = NSWorkspace.shared.runningApplications.filter { !$0.isTerminated }
    func match(_ exact: Bool) -> NSRunningApplication? {
        for a in apps {
            let vals = [
                a.localizedName ?? "",
                a.bundleIdentifier ?? "",
                a.executableURL?.lastPathComponent ?? "",
                (a.bundleURL?.lastPathComponent ?? "").replacingOccurrences(of: ".app", with: "")
            ].map { $0.lowercased() }
            let hit = exact ? vals.contains(t) || vals.contains(tName) : vals.contains(where: { $0.contains(t) || (!tName.isEmpty && $0.contains(tName)) })
            if hit { return a }
        }
        return nil
    }
    guard let app = match(true) ?? match(false), let pid = Optional(app.processIdentifier) else { fail("app '\(target)' is not running") }
    return (pid, app.localizedName ?? target, app.bundleIdentifier ?? "")
}

// MARK: AX tree traversal
struct AXNode {
    let role: String
    let title: String
    let desc: String
    let help: String
    let value: String
    let el: AXUIElement
    var primaryName: String { !title.isEmpty ? title : (!desc.isEmpty ? desc : help) }
    func matchesName(_ pattern: String, exact: Bool) -> Bool {
        let p = pattern.lowercased()
        let names = [title, desc, help].filter { !$0.isEmpty }
        if exact { return names.contains { $0.lowercased() == p } }
        return names.contains { $0.lowercased().contains(p) }
    }
}
func attrString(_ el: AXUIElement, _ attr: CFString) -> String {
    var v: CFTypeRef?
    guard AXUIElementCopyAttributeValue(el, attr, &v) == .success, let val = v else { return "" }
    if CFGetTypeID(val) == CFStringGetTypeID() { return (val as? String) ?? "" }
    if CFGetTypeID(val) == CFBooleanGetTypeID() { return (val as? Bool) == true ? "1" : "0" }
    if let n = val as? NSNumber { return n.stringValue }
    return "\(val)"
}
func axChildren(_ el: AXUIElement) -> [AXUIElement] {
    var v: CFTypeRef?
    guard AXUIElementCopyAttributeValue(el, kAXChildrenAttribute as CFString, &v) == .success, let val = v else { return [] }
    if CFGetTypeID(val) == CFArrayGetTypeID() {
        let arr = unsafeBitCast(val, to: CFArray.self)
        let n = CFArrayGetCount(arr)
        var out: [AXUIElement] = []
        out.reserveCapacity(n)
        for i in 0..<min(n, 80) {
            let p = CFArrayGetValueAtIndex(arr, i)
            out.append(unsafeBitCast(p, to: AXUIElement.self))
        }
        return out
    }
    return []
}
func normalizeRole(_ s: String) -> String {
    var r = s
    if r.hasPrefix("AX") { r = String(r.dropFirst(2)) }
    return r.lowercased()
}
func collectNodes(pid: pid_t, maxNodes: Int = 1500, maxDepth: Int = 50) -> [AXNode] {
    let app = AXUIElementCreateApplication(pid)
    var out: [AXNode] = []
    var seen = Set<CFHashCode>()
    func visit(_ el: AXUIElement, _ depth: Int) {
        if out.count >= maxNodes || depth > maxDepth { return }
        let h = CFHash(el)
        if seen.contains(h) { return }
        seen.insert(h)
        let role = normalizeRole(attrString(el, kAXRoleAttribute as CFString))
        if role == "menubar" { return }
        let title = attrString(el, kAXTitleAttribute as CFString)
        let desc = attrString(el, kAXDescriptionAttribute as CFString)
        let help = attrString(el, kAXHelpAttribute as CFString)
        let value = attrString(el, kAXValueAttribute as CFString)
        if !role.isEmpty {
            out.append(AXNode(role: role, title: title, desc: desc, help: help, value: value, el: el))
        }
        for c in axChildren(el) { visit(c, depth + 1) }
    }
    // Visit the app root children, then explicitly visit its main/focused
    // windows. SwiftUI / menu-bar apps often expose a window only through
    // AXMainWindow/AXFocusedWindow while AXWindows is empty.
    visit(app, 0)
    for attr in [kAXMainWindowAttribute, kAXFocusedWindowAttribute] {
        var v: CFTypeRef?
        if AXUIElementCopyAttributeValue(app, attr as CFString, &v) == .success, let val = v,
           CFGetTypeID(val) == AXUIElementGetTypeID() {
            visit(unsafeBitCast(val, to: AXUIElement.self), 0)
        }
    }
    var wv: CFTypeRef?
    if AXUIElementCopyAttributeValue(app, kAXWindowsAttribute as CFString, &wv) == .success,
       let val = wv, CFGetTypeID(val) == CFArrayGetTypeID() {
        let arr = unsafeBitCast(val, to: CFArray.self)
        for i in 0..<min(CFArrayGetCount(arr), 20) {
            let p = CFArrayGetValueAtIndex(arr, i)
            visit(unsafeBitCast(p, to: AXUIElement.self), 0)
        }
    }
    return out
}
func sameValue(_ a: String, _ b: String) -> Bool {
    func norm(_ s: String) -> String {
        let l = s.lowercased()
        if l == "true" || l == "yes" || l == "on" || l == "checked" { return "1" }
        if l == "false" || l == "no" || l == "off" || l == "unchecked" { return "0" }
        return l
    }
    return norm(a) == norm(b)
}
func roleMatches(_ nodeRole: String, _ query: String) -> Bool {
    let r = normalizeRole(query)
    if r == nodeRole { return true }
    // SwiftUI toggles are AXCheckBox in the raw tree; callers commonly ask for "switch".
    if r == "switch" && (nodeRole == "checkbox" || nodeRole == "radiobutton") { return true }
    if r == "checkbox" && (nodeRole == "switch" || nodeRole == "radiobutton") { return true }
    return false
}
func findMatches(_ nodes: [AXNode], role: String?, name: String?, value: String?, exact: Bool) -> [AXNode] {
    var list = nodes
    if let role = role { list = list.filter { roleMatches($0.role, role) } }
    if let value = value { list = list.filter { sameValue($0.value, value) } }
    if let name = name {
        let exactMatches = list.filter { $0.matchesName(name, exact: true) }
        if !exactMatches.isEmpty { list = exactMatches }
        else if exact { list = [] }
        else { list = list.filter { $0.matchesName(name, exact: false) } }
    }
    return list
}

// MARK: parse args
let argv = CommandLine.arguments
guard argv.count >= 2 else { fail("usage: ui-ax <dump|click|set|wait|windows> --app NAME ...") }
let command = argv[1].lowercased()
var opts: [String: String] = [:]
var flags = Set<String>()
var i = 2
while i < argv.count {
    let a = argv[i]
    if a == "--json" || a == "--exact" { flags.insert(a); i += 1; continue }
    if a == "--help" || a == "-h" {
        print("""
        usage: ui-ax <command> --app NAME [options]
          dump    [--role R] [--name S] [--value V] [--json]
          click   [--role R] [--name S] [--exact] [--index N]
          set     [--role R] [--name S] --value V [--exact] [--index N]
          wait    [--role R] [--name S] [--value V] [--timeout 2] [--interval 0.05]
          windows [--json]
        --app accepts an app name, bundle id, path, or pid.
        """)
        exit(0)
    }
    if a.hasPrefix("--") && i + 1 < argv.count { opts[String(a.dropFirst(2))] = argv[i + 1]; i += 2; continue }
    i += 1
}
guard let appArg = opts["app"] else { fail("--app is required") }
let app = resolveApp(appArg)

if command == "windows" {
    let list = (CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]]) ?? []
    var out: [[String: Any]] = []
    for w in list where ((w[kCGWindowOwnerPID as String] as? Int) ?? 0) == Int(app.pid) {
        let b = w[kCGWindowBounds as String] as? [String: Any] ?? [:]
        let onNum = w[kCGWindowIsOnscreen as String] as? NSNumber
        let onBool = (w[kCGWindowIsOnscreen as String] as? Bool) ?? false
        let onscreen = onNum?.boolValue ?? onBool
        out.append([
            "id": "w-\(w[kCGWindowNumber as String] ?? "")",
            "title": w[kCGWindowName as String] as? String ?? "",
            "on_screen": onscreen,
            "layer": w[kCGWindowLayer as String] as? Int ?? 0,
            "x": Int(b["X"] as? Double ?? 0), "y": Int(b["Y"] as? Double ?? 0),
            "width": Int(b["Width"] as? Double ?? 0), "height": Int(b["Height"] as? Double ?? 0)
        ])
    }
    if flags.contains("--json") {
        let d = try! JSONSerialization.data(withJSONObject: out, options: [.sortedKeys])
        print(String(data: d, encoding: .utf8)!)
    } else {
        for w in out {
            let id = w["id"] as? String ?? ""
            let title = w["title"] as? String ?? ""
            let onScreen = (w["on_screen"] as? Bool) == true
            print("\(id) onscreen=\(onScreen ? 1 : 0) layer=\(w["layer"] ?? 0) x=\(w["x"] ?? 0) y=\(w["y"] ?? 0) w=\(w["width"] ?? 0) h=\(w["height"] ?? 0) title=\(q(title))")
        }
    }
    exit(0)
}

let role = opts["role"]
let name = opts["name"]
let value = opts["value"]
let exact = flags.contains("--exact")
let index = Int(opts["index"] ?? "0") ?? 0

if command == "dump" {
    let nodes = collectNodes(pid: app.pid)
    let matches = findMatches(nodes, role: role, name: name, value: value, exact: exact)
    if flags.contains("--json") {
        let arr: [[String: Any]] = matches.prefix(300).map { ["role": $0.role, "name": $0.primaryName, "value": $0.value] }
        let d = try! JSONSerialization.data(withJSONObject: arr, options: [.sortedKeys])
        print(String(data: d, encoding: .utf8)!)
    } else {
        for n in matches.prefix(300) {
            print("\(n.role) \(q(n.primaryName)) value=\(q(n.value))")
        }
    }
    exit(0)
}

if command == "wait" {
    let timeout = Double(opts["timeout"] ?? "2") ?? 2.0
    let interval = Double(opts["interval"] ?? "0.05") ?? 0.05
    let deadline = Date().addingTimeInterval(max(0.05, timeout))
    let t0 = Date()
    while true {
        let nodes = collectNodes(pid: app.pid, maxNodes: 600)
        let matches = findMatches(nodes, role: role, name: name, value: value, exact: exact)
        if let hit = matches.first {
            let ms = Int(Date().timeIntervalSince(t0) * 1000)
            print("ok wait \(hit.role) \(q(hit.primaryName)) value=\(q(hit.value)) waited=\(ms)ms")
            exit(0)
        }
        if Date() >= deadline { fail("wait timeout after \(timeout)s: app=\(app.name) role=\(role ?? "*") name=\(name ?? "*") value=\(value ?? "*")") }
        usleep(useconds_t(interval * 1_000_000))
    }
}

if command == "click" || command == "set" {
    let nodes = collectNodes(pid: app.pid)
    let matches = findMatches(nodes, role: role, name: name, value: value, exact: exact)
    guard index >= 0 && index < matches.count else {
        fail("no match for role=\(role ?? "*") name=\(name ?? "*") value=\(value ?? "*") (app=\(app.name))")
    }
    let target = matches[index]
    if command == "click" {
        let err = AXUIElementPerformAction(target.el, kAXPressAction as CFString)
        usleep(120000)
        print("\(err == .success ? "ok" : "warn") click \(target.role) \(q(target.primaryName)) err=\(err.rawValue)")
        if err != .success && err != .cannotComplete { exit(1) }
    } else {
        guard let raw = value else { fail("set needs --value") }
        let lv = raw.lowercased()
        let setter: CFTypeRef
        if lv == "1" || lv == "true" || lv == "on" { setter = kCFBooleanTrue as CFTypeRef }
        else if lv == "0" || lv == "false" || lv == "off" { setter = kCFBooleanFalse as CFTypeRef }
        else if let num = Int(raw) { setter = NSNumber(value: num) as CFTypeRef }
        else { setter = raw as CFString }
        let err = AXUIElementSetAttributeValue(target.el, kAXValueAttribute as CFString, setter)
        usleep(120000)
        print("\(err == .success ? "ok" : "warn") set \(target.role) \(q(target.primaryName)) value=\(q(raw)) err=\(err.rawValue)")
        if err != .success { exit(1) }
    }
    exit(0)
}

fail("unknown command '\(command)'")
