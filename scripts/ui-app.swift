// ui-app — small app lifecycle helper for local-eyes (macOS).
// local-eyes — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani)
// https://github.com/mortezabahmani/local-eyes
// License: Local-Eyes Restricted Commercial License 1.0 (LERCL-1.0, see LICENSE).
// Attribution and link are required for any use; commercial use is reserved to the Licensor.
//
// launch/quit/activate an app and wait until it is ready (process, AX, window)
// without fixed sleeps. No daemon.
//
//   ui-app launch <path|name|bundle-id> [--wait-ax] [--wait-window] [--timeout 5]
//   ui-app quit <path|name|bundle-id> [--timeout 3]
//   ui-app activate <path|name|bundle-id>
//   ui-app status <path|name|bundle-id>
import Foundation
import AppKit
import ApplicationServices
import CoreGraphics

func fail(_ msg: String) -> Never {
    FileHandle.standardError.write(("ui-app: " + msg + "\n").data(using: .utf8)!)
    exit(1)
}
func expandPath(_ p: String) -> String { NSString(string: p).expandingTildeInPath }
func appBases(_ target: String) -> [String] {
    var out: [String] = []
    let noApp = target.hasSuffix(".app") ? String(target.dropLast(4)) : target
    let base = (noApp as NSString).lastPathComponent
    out.append(target)
    out.append(noApp)
    out.append(base)
    out.append((base + ".app"))
    return out.map { $0.lowercased() }
}
func resolveRunning(_ target: String) -> NSRunningApplication? {
    let bases = appBases(target)
    let apps = NSWorkspace.shared.runningApplications.filter { !$0.isTerminated }
    for a in apps {
        let vals: [String] = [
            a.localizedName ?? "",
            a.bundleIdentifier ?? "",
            a.executableURL?.lastPathComponent ?? "",
            a.bundleURL?.path ?? "",
            (a.bundleURL?.lastPathComponent ?? "").replacingOccurrences(of: ".app", with: "")
        ].map { $0.lowercased() }
        for v in vals where !v.isEmpty {
            if bases.contains(v) { return a }
            if bases.contains(where: { $0.hasSuffix(".app") && v == $0.replacingOccurrences(of: ".app", with: "") }) { return a }
        }
    }
    // fallback substring match for a unique app name
    let t = (target.lowercased() as NSString).lastPathComponent.replacingOccurrences(of: ".app", with: "")
    let hits = apps.filter { ((($0.localizedName ?? "") + " " + ($0.bundleIdentifier ?? "")).lowercased()).contains(t) }
    return hits.count == 1 ? hits[0] : nil
}
func windowsForPid(_ pid: pid_t) -> [[String: Any]] {
    let list = (CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]]) ?? []
    return list.filter { (($0[kCGWindowOwnerPID as String] as? Int) ?? 0) == Int(pid) }.map { w in
        let b = w[kCGWindowBounds as String] as? [String: Any] ?? [:]
        let id = (w[kCGWindowNumber as String] as? Int) ?? 0
        let onNum = w[kCGWindowIsOnscreen as String] as? NSNumber
        let onBool = (w[kCGWindowIsOnscreen as String] as? Bool) ?? false
        let on = onNum?.boolValue ?? onBool
        return [
            "id": "w-\(id)", "title": w[kCGWindowName as String] as? String ?? "",
            "on_screen": on, "onScreen": on, "layer": (w[kCGWindowLayer as String] as? Int) ?? 0,
            "width": Int(b["Width"] as? Double ?? 0), "height": Int(b["Height"] as? Double ?? 0)
        ]
    }
}
func mainWindowInfo(pid: pid_t) -> [String: Any]? {
    windowsForPid(pid).filter { ($0["layer"] as? Int ?? 0) == 0 && ($0["height"] as? Int ?? 0) >= 100 }.sorted {
        (($0["width"] as? Int ?? 0) * ($0["height"] as? Int ?? 0)) > (($1["width"] as? Int ?? 0) * ($1["height"] as? Int ?? 0))
    }.first
}
func axReady(pid: pid_t) -> Bool {
    let ax = AXUIElementCreateApplication(pid)
    var v: CFTypeRef?
    if AXUIElementCopyAttributeValue(ax, kAXMainWindowAttribute as CFString, &v) == .success, v != nil { return true }
    var c: CFTypeRef?
    if AXUIElementCopyAttributeValue(ax, kAXChildrenAttribute as CFString, &c) == .success, let val = c,
       CFGetTypeID(val) == CFArrayGetTypeID(), CFArrayGetCount(unsafeBitCast(val, to: CFArray.self)) > 0 { return true }
    return false
}
func jq(_ s: String) -> String {
    let d = try! JSONSerialization.data(withJSONObject: [s], options: [])
    let str = String(data: d, encoding: .utf8)!
    return String(str.dropFirst().dropLast())
}

let argv = CommandLine.arguments
guard argv.count >= 3 else { fail("usage: ui-app <launch|quit|activate|status> <app> [options]") }
let command = argv[1].lowercased()
let target = expandPath(argv[2])
var waitAX = false, waitWindow = false
var timeout = 5.0
var i = 3
while i < argv.count {
    switch argv[i] {
    case "--wait-ax": waitAX = true; i += 1
    case "--wait-window": waitWindow = true; i += 1
    case "--timeout": if i + 1 < argv.count { timeout = Double(argv[i + 1]) ?? 5; i += 2 } else { i += 1 }
    default: i += 1
    }
}

if command == "status" {
    if let a = resolveRunning(target) {
        let ms = mainWindowInfo(pid: a.processIdentifier)
        print("running=1 pid=\(a.processIdentifier) bundle=\(jq(a.bundleIdentifier ?? "")) ax=\(axReady(pid: a.processIdentifier) ? 1 : 0) window=\(ms?["id"] as? String ?? "-") onscreen=\((ms?["onScreen"] as? Bool) == true ? 1 : 0)")
    } else {
        print("running=0")
    }
    exit(0)
}

if command == "activate" {
    guard let a = resolveRunning(target) else { fail("app '\(target)' is not running") }
    let pid = a.processIdentifier
    let ax = AXUIElementCreateApplication(pid)
    AXUIElementSetAttributeValue(ax, kAXFrontmostAttribute as CFString, kCFBooleanTrue)
    a.activate(options: [.activateAllWindows])
    usleep(250000)
    print("ok activate pid=\(pid) name=\(jq(a.localizedName ?? ""))")
    exit(0)
}

if command == "quit" {
    guard let a = resolveRunning(target) else { fail("app '\(target)' is not running") }
    let pid = a.processIdentifier
    let bundle = a.bundleIdentifier ?? ""
    let t0 = Date()
    let ok = a.terminate()
    let deadline = Date().addingTimeInterval(max(0.2, timeout))
    func stillRunning() -> Bool {
        NSWorkspace.shared.runningApplications.contains { $0.processIdentifier == pid && !$0.isTerminated }
    }
    // Some background / menu-bar apps ignore NSRunningApplication.terminate();
    // give it a short moment, then send the standard Apple Event quit.
    usleep(350000)
    if stillRunning() && !bundle.isEmpty {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/osascript")
        p.arguments = ["-e", "tell application id \"\(bundle)\" to quit"]
        try? p.run()
        p.waitUntilExit()
    }
    while Date() < deadline {
        if !stillRunning() {
            print("ok quit pid=\(pid) waited=\(Int(Date().timeIntervalSince(t0) * 1000))ms")
            exit(0)
        }
        usleep(30000)
    }
    fail("quit did not finish in \(timeout)s for pid \(pid) (request=\(ok))")
}

if command == "launch" {
    let t0 = Date()
    let p = Process()
    p.executableURL = URL(fileURLWithPath: "/usr/bin/open")
    p.arguments = ["-a", target]
    do { try p.run(); p.waitUntilExit() } catch { fail("open failed: \(error)") }
    if p.terminationStatus != 0 { fail("open -a '\(target)' failed rc=\(p.terminationStatus)") }
    let deadline = Date().addingTimeInterval(max(0.2, timeout))
    var app: NSRunningApplication? = nil
    while Date() < deadline {
        app = resolveRunning(target)
        if app != nil { break }
        usleep(30000)
    }
    guard let a = app else { fail("app did not start in \(timeout)s: '\(target)'") }
    let pid = a.processIdentifier
    if waitAX {
        while Date() < deadline {
            if axReady(pid: pid) { break }
            usleep(50000)
        }
        if !axReady(pid: pid) { fail("AX tree not ready in \(timeout)s for pid \(pid)") }
    }
    if waitWindow {
        while Date() < deadline {
            if mainWindowInfo(pid: pid) != nil { break }
            usleep(50000)
        }
        if mainWindowInfo(pid: pid) == nil { fail("no layer-0 window in \(timeout)s for pid \(pid)") }
    }
    let w = mainWindowInfo(pid: pid)
    let ms = Int(Date().timeIntervalSince(t0) * 1000)
    print("ok launch pid=\(pid) name=\(jq(a.localizedName ?? "")) waited=\(ms)ms window=\(w?["id"] as? String ?? "-") onscreen=\((w?["onScreen"] as? Bool) == true ? 1 : 0)")
    exit(0)
}

fail("unknown command '\(command)'")
