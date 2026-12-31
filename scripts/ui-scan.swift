// SPDX-License-Identifier: AGPL-3.0-or-later
// ui-scan — local macOS window scanner for agents.
// AlterC sidecars — Copyright (c) 2026 Morteza Bahmani (@mortezabahmani)
// https://github.com/AlterMode/alterc
// License: AGPL-3.0-or-later (see LICENSE).
// Captures a window (or reads an image), reads text with Apple Vision OCR,
// finds candidate controls with the Rocuronium Core ML detector (5.2 MB), and
// prints one compact list of elements with centers, boxes and text. No image
// leaves the Mac and every run is a short-lived process (no daemon, no idle RAM).
//
// Build: swiftc -O scripts/ui-scan.swift -o ~/.local/bin/ui-scan
import Foundation
import Vision
import CoreML
import AppKit
import CoreGraphics

struct Options {
    var app: String?
    var windowID: Int?
    var image: String?
    var crop: String?
    var langs: [String]?
    var minConf: Float = 0.25
    var limit: Int = 0
    var maxText: Int = 120
    var json = false
    var noOCR = false
    var noDetect = false
    var compileOnly = false
    var model: String?
    var version = false
    var grep: String?
    var compact = false
}
func parseArgs() -> Options {
    var o = Options(); var i = 1; let a = CommandLine.arguments
    while i < a.count {
        switch a[i] {
        case "--app": i += 1; if i < a.count { o.app = a[i] }
        case "--window-id": i += 1; if i < a.count { o.windowID = Int(a[i].replacingOccurrences(of: "w-", with: "")) }
        case "--image": i += 1; if i < a.count { o.image = a[i] }
        case "--crop": i += 1; if i < a.count { o.crop = a[i] }
        case "--lang": i += 1; if i < a.count { o.langs = a[i].split(separator: ",").map { String($0).trimmingCharacters(in: .whitespaces) } }
        case "--min-conf": i += 1; if i < a.count { o.minConf = Float(a[i]) ?? 0.25 }
        case "--limit": i += 1; if i < a.count { o.limit = Int(a[i]) ?? 0 }
        case "--max-text": i += 1; if i < a.count { o.maxText = Int(a[i]) ?? 120 }
        case "--json": o.json = true
        case "--no-ocr": o.noOCR = true
        case "--no-detect": o.noDetect = true
        case "--compile-only": o.compileOnly = true
        case "--model": i += 1; if i < a.count { o.model = a[i] }
        case "--version": o.version = true
        case "--grep": i += 1; if i < a.count { o.grep = a[i] }
        case "--compact": o.compact = true
        case "--help", "-h":
            print("""
            usage: ui-scan [--app APP | --window-id ID | --image PATH] [--crop x,y,w,h]
                           [--json] [--compact] [--grep REGEX] [--min-conf 0.25]
                           [--limit N] [--max-text 120] [--lang en-US,fa-IR]
                           [--no-ocr] [--no-detect] [--model PATH]
                           [--compile-only] [--version]
            Prints one line per element: id kind "text" | c=cx,cy | box=x,y,w,h | conf=0.85
            kind is control (detector box) or text (OCR line). control centers follow
            the text inside the box; horizontally split rows become separate text items.
            """)
            exit(0)
        default: break
        }
        i += 1
    }
    return o
}
func fail(_ msg: String) -> Never {
    FileHandle.standardError.write(("ui-scan: " + msg + "\n").data(using: .utf8)!)
    exit(1)
}
func expandPath(_ p: String) -> String {
    NSString(string: p).expandingTildeInPath
}
func pickWindow(app: String, onScreenOnly: Bool) -> (id: Int, pid: Int, title: String, bounds: CGRect)? {
    let opts: CGWindowListOption = onScreenOnly ? [.optionOnScreenOnly, .excludeDesktopElements] : [.optionAll]
    guard let list = CGWindowListCopyWindowInfo(opts, kCGNullWindowID) as? [[String: Any]] else { return nil }
    let target = app.lowercased()
    var best: (Int, Int, String, CGRect)? = nil
    for w in list {
        let owner = (w[kCGWindowOwnerName as String] as? String) ?? ""
        let name = (w[kCGWindowName as String] as? String) ?? ""
        guard owner.lowercased() == target || owner.lowercased().contains(target) || name.lowercased() == target else { continue }
        let layer = (w[kCGWindowLayer as String] as? Int) ?? 0
        guard layer == 0 else { continue }
        guard let id = w[kCGWindowNumber as String] as? Int else { continue }
        let pid = (w[kCGWindowOwnerPID as String] as? Int) ?? 0
        let b = w[kCGWindowBounds as String] as? [String: Any]
        let rect = CGRect(x: b?["X"] as? Double ?? 0, y: b?["Y"] as? Double ?? 0,
                          width: b?["Width"] as? Double ?? 0, height: b?["Height"] as? Double ?? 0)
        if rect.height < 100 { continue }
        let area = rect.width * rect.height
        if best == nil || area > best!.3.width * best!.3.height {
            best = (id, pid, name.isEmpty ? owner : name, rect)
        }
    }
    return best
}
func findWindow(app: String) -> (id: Int, pid: Int, title: String, bounds: CGRect, onScreen: Bool) {
    if let hit = pickWindow(app: app, onScreenOnly: true) {
        return (hit.id, hit.pid, hit.title, hit.bounds, true)
    }
    if pickWindow(app: app, onScreenOnly: false) != nil {
        fail("no on-screen window for app '\(app)': it is minimized, hidden, or in another Space. Bring it to the front (ui-app activate '\(app)') or pass --window-id.")
    }
    fail("no capturable window for app '\(app)' (hidden or not running?); try ui-ax windows --app '\(app)'")
}

struct Box {
    let conf: Float
    let x: Int; let y: Int; let w: Int; let h: Int
}
struct Line {
    let text: String
    let conf: Float
    let x: Int; let y: Int; let w: Int; let h: Int
}
struct Element {
    let kind: String
    let text: String
    let x: Int; let y: Int; let w: Int; let h: Int
    let cx: Int; let cy: Int
    let conf: Float
}

// MARK: model location
let modelDir = expandPath("~/.local/share/local-eyes")
let legacyModel = expandPath("~/.local/share/opencode/rocuronium/model.mlmodelc")

func compilePackage(_ pkg: String) -> String? {
    let fm = FileManager.default
    let sibling = (pkg as NSString).deletingLastPathComponent + "/model.mlmodelc"
    if fm.fileExists(atPath: sibling) { return sibling }
    do {
        let tmp = try MLModel.compileModel(at: URL(fileURLWithPath: pkg))
        try? fm.removeItem(atPath: sibling)
        try fm.copyItem(at: tmp, to: URL(fileURLWithPath: sibling))
        return sibling
    } catch {
        return nil
    }
}

func resolveModelPath(_ explicit: String?) -> String? {
    let fm = FileManager.default
    var candidates: [String] = []
    if let m = explicit, !m.isEmpty { candidates.append(expandPath(m)) }
    if let env = ProcessInfo.processInfo.environment["LOCAL_EYES_MODEL"], !env.isEmpty {
        candidates.append(expandPath(env))
    }
    candidates.append(contentsOf: [
        modelDir + "/model.mlmodelc",
        modelDir + "/model.mlpackage",
        legacyModel,
        expandPath("~/.local/share/opencode/rocuronium/model.mlmodelc")
    ])
    for c in candidates {
        var isDir: ObjCBool = false
        guard fm.fileExists(atPath: c, isDirectory: &isDir), isDir.boolValue else { continue }
        if c.hasSuffix(".mlmodelc") { return c }
        if c.hasSuffix(".mlpackage") { return compilePackage(c) }
        // bare directory: look for model.mlmodelc then model.mlpackage inside
        let innerCompiled = c + "/model.mlmodelc"
        if fm.fileExists(atPath: innerCompiled) { return innerCompiled }
        let innerPkg = c + "/model.mlpackage"
        if fm.fileExists(atPath: innerPkg) { return compilePackage(innerPkg) }
    }
    return nil
}

func loadDetector(_ explicit: String?) -> (VNCoreMLModel, Double)? {
    guard let path = resolveModelPath(explicit) else { return nil }
    let t0 = Date()
    do {
        let ml = try MLModel(contentsOf: URL(fileURLWithPath: path))
        let vn = try VNCoreMLModel(for: ml)
        return (vn, Date().timeIntervalSince(t0))
    } catch {
        FileHandle.standardError.write("ui-scan: cannot load model at \(path): \(error)\n".data(using: .utf8)!)
        return nil
    }
}

let opts = parseArgs()
let fm = FileManager.default

if opts.version {
    print("ui-scan 1.2.0")
    exit(0)
}

if opts.compileOnly {
    guard let path = resolveModelPath(opts.model) else { fail("no model package found; run install.sh or set LOCAL_EYES_MODEL") }
    guard let _ = try? MLModel(contentsOf: URL(fileURLWithPath: path)) else { fail("model did not load: \(path)") }
    print(path)
    exit(0)
}

// MARK: capture / load image
let tCapture = Date()
var tmpPath: String? = nil
var cg: CGImage
var header: String
if let path = opts.image {
    let p = expandPath(path)
    guard let img = NSImage(contentsOfFile: p), let c = img.cgImage(forProposedRect: nil, context: nil, hints: nil) else {
        fail("cannot read image at \(p)")
    }
    cg = c
    header = "image \((p as NSString).lastPathComponent) \(c.width)x\(c.height)"
} else {
    if !CGPreflightScreenCaptureAccess() {
        fail("Screen Recording permission is not granted; grant it in System Settings → Privacy & Security → Screen Recording, reopen/relaunch AlterC.")
    }
    let tmp = NSTemporaryDirectory() + "local-eyes-\(getpid()).png"
    tmpPath = tmp
    var capArgs = ["-x", "-o"]
    if let app = opts.app {
        let win = findWindow(app: app)
        capArgs += ["-l", String(win.id), tmp]
        header = "window \(win.title) id=\(win.id) bounds=\(Int(win.bounds.width))x\(Int(win.bounds.height))"
        if !win.onScreen { header += " offscreen=1" }
    } else if let wid = opts.windowID {
        capArgs += ["-l", String(wid), tmp]
        header = "window id=\(wid)"
    } else {
        capArgs += [tmp]
        header = "screen"
    }
    let p = Process(); p.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture"); p.arguments = capArgs
    do { try p.run(); p.waitUntilExit() } catch { fail("screencapture failed: \(error)") }
    defer { try? fm.removeItem(atPath: tmp) }
    guard p.terminationStatus == 0, let img = NSImage(contentsOfFile: tmp),
          let c = img.cgImage(forProposedRect: nil, context: nil, hints: nil) else {
        fail("could not capture window (offscreen/hidden, or Screen Recording permission missing)")
    }
    cg = c
}
if let cropStr = opts.crop {
    let v = cropStr.split(separator: ",").compactMap { Int($0) }
    guard v.count == 4, let cropped = cg.cropping(to: CGRect(x: v[0], y: v[1], width: v[2], height: v[3])) else {
        fail("bad --crop, expected x,y,w,h")
    }
    cg = cropped
}
let capMs = Int(Date().timeIntervalSince(tCapture) * 1000)
let W = cg.width, H = cg.height

// MARK: OCR
var lines: [Line] = []
var ocrMs = 0
var ocrError: String? = nil
if !opts.noOCR {
    let t0 = Date()
    let langs: [String] = (opts.langs?.isEmpty == false) ? opts.langs! : ["en-US", "fa-IR"]
    func run(_ level: VNRequestTextRecognitionLevel) throws -> [VNRecognizedTextObservation] {
        let req = VNRecognizeTextRequest()
        req.recognitionLevel = level
        req.recognitionLanguages = langs
        req.usesLanguageCorrection = true
        try VNImageRequestHandler(cgImage: cg, options: [:]).perform([req])
        return req.results ?? []
    }
    var results: [VNRecognizedTextObservation] = []
    do {
        results = try run(.accurate)
        if results.isEmpty { results = try run(.fast) }
    } catch {
        ocrError = "\(error)"
    }
    let Wd = Double(W), Hd = Double(H)
    for obs in results {
        guard let c = obs.topCandidates(1).first else { continue }
        let b = obs.boundingBox
        let x = Int((b.minX * Wd).rounded()), y = Int(((1 - b.maxY) * Hd).rounded())
        let w = max(1, Int((b.width * Wd).rounded())), h = max(1, Int((b.height * Hd).rounded()))
        lines.append(Line(text: c.string, conf: c.confidence, x: x, y: y, w: w, h: h))
    }
    ocrMs = Int(Date().timeIntervalSince(t0) * 1000)
}

// MARK: detector
var boxes: [Box] = []
var loadMs = 0
var detectMs = 0
var detectStatus = "off"
if !opts.noDetect {
    if let (model, loadSecs) = loadDetector(opts.model) {
        loadMs = Int(loadSecs * 1000)
        let t0 = Date()
        let req = VNCoreMLRequest(model: model)
        req.imageCropAndScaleOption = .scaleFill
        do {
            try VNImageRequestHandler(cgImage: cg, options: [:]).perform([req])
            let Wd = Double(W), Hd = Double(H)
            for obs in (req.results as? [VNRecognizedObjectObservation] ?? []) {
                let conf = obs.confidence
                if conf < opts.minConf { continue }
                let b = obs.boundingBox
                let x1 = Int((b.minX * Wd).rounded()), x2 = Int((b.maxX * Wd).rounded())
                let y1 = Int(((1 - b.maxY) * Hd).rounded()), y2 = Int(((1 - b.minY) * Hd).rounded())
                let bw = x2 - x1, bh = y2 - y1
                if bw < 4 || bh < 4 { continue }
                if Double(bw * bh) > 0.55 * Wd * Hd { continue } // skip near-full-window containers
                boxes.append(Box(conf: conf, x: x1, y: y1, w: bw, h: bh))
            }
            detectStatus = "on"
        } catch {
            detectStatus = "error"
            FileHandle.standardError.write("ui-scan: detector failed, keeping OCR text only: \(error)\n".data(using: .utf8)!)
        }
        detectMs = Int(Date().timeIntervalSince(t0) * 1000)
    } else {
        detectStatus = "missing"
        FileHandle.standardError.write("ui-scan: model not found; continuing OCR-only (run install.sh or pass --no-detect)\n".data(using: .utf8)!)
    }
}
if opts.noOCR && opts.noDetect { fail("both OCR and detector are disabled") }

// MARK: merge OCR lines into control boxes (smallest containing box wins)
var assigned = Array(repeating: false, count: lines.count)
var boxLines = [[Int]](repeating: [], count: boxes.count)
func intersectionArea(_ l: Line, _ b: Box) -> Double {
    let x1 = max(l.x, b.x), y1 = max(l.y, b.y)
    let x2 = min(l.x + l.w, b.x + b.w), y2 = min(l.y + l.h, b.y + b.h)
    if x2 <= x1 || y2 <= y1 { return 0 }
    return Double((x2 - x1) * (y2 - y1))
}
for (li, line) in lines.enumerated() {
    let lcx = line.x + line.w / 2, lcy = line.y + line.h / 2
    let lineArea = Double(max(1, line.w * line.h))
    var bestIndex = -1
    var bestArea = Double.greatestFiniteMagnitude
    for (bi, b) in boxes.enumerated() {
        let centerInside = lcx >= b.x - 2 && lcx <= b.x + b.w + 2 && lcy >= b.y - 2 && lcy <= b.y + b.h + 2
        let overlap = intersectionArea(line, b) / lineArea
        guard centerInside || overlap >= 0.5 else { continue }
        let boxArea = Double(b.w * b.h)
        if boxArea < bestArea { bestArea = boxArea; bestIndex = bi }
    }
    if bestIndex >= 0 {
        boxLines[bestIndex].append(li)
        assigned[li] = true
    }
}

func truncate(_ s: String, _ maxLen: Int) -> String {
    if maxLen <= 0 || s.count <= maxLen { return s }
    return String(s.prefix(maxLen)) + "..."
}
var elements: [Element] = []
for (bi, b) in boxes.enumerated() {
    let idxs = boxLines[bi].sorted { a, c in
        lines[a].y != lines[c].y ? lines[a].y < lines[c].y : lines[a].x < lines[c].x
    }
    if idxs.isEmpty {
        elements.append(Element(kind: "control", text: "", x: b.x, y: b.y, w: b.w, h: b.h,
                                cx: b.x + b.w / 2, cy: b.y + b.h / 2, conf: b.conf))
        continue
    }
    // If a box spans several horizontally separated text items (label + value,
    // two columns), keep each text center clickable instead of one misleading
    // box-center control.
    var minCx = Int.max, maxCx = Int.min
    for i in idxs {
        let c = lines[i].x + lines[i].w / 2
        minCx = min(minCx, c); maxCx = max(maxCx, c)
    }
    let horizontalSpread = Double(maxCx - minCx)
    if idxs.count >= 2 && horizontalSpread > max(60.0, 0.30 * Double(b.w)) {
        for i in idxs {
            let l = lines[i]
            elements.append(Element(kind: "text", text: truncate(l.text, opts.maxText),
                                    x: l.x, y: l.y, w: l.w, h: l.h,
                                    cx: l.x + l.w / 2, cy: l.y + l.h / 2, conf: l.conf))
        }
        continue
    }
    var seen = Set<String>()
    var parts: [String] = []
    var sumCx = 0, sumCy = 0
    for i in idxs {
        let l = lines[i]
        let t = l.text.trimmingCharacters(in: .whitespacesAndNewlines)
        if !t.isEmpty && !seen.contains(t) { seen.insert(t); parts.append(t) }
        sumCx += l.x + l.w / 2
        sumCy += l.y + l.h / 2
    }
    let text = truncate(parts.joined(separator: " / "), opts.maxText)
    // Anchor text-bearing controls on the text they contain; a wide row box or a
    // dropdown row often has dead space at its geometric center.
    let cx = sumCx / max(1, idxs.count)
    let cy = sumCy / max(1, idxs.count)
    elements.append(Element(kind: "control", text: text, x: b.x, y: b.y, w: b.w, h: b.h,
                            cx: cx, cy: cy, conf: b.conf))
}
for (li, line) in lines.enumerated() where !assigned[li] {
    elements.append(Element(kind: "text", text: truncate(line.text, opts.maxText),
                            x: line.x, y: line.y, w: line.w, h: line.h,
                            cx: line.x + line.w / 2, cy: line.y + line.h / 2, conf: line.conf))
}
elements.sort { a, b in
    if a.y != b.y { return a.y < b.y }
    if a.x != b.x { return a.x < b.x }
    return a.kind < b.kind
}
let totalBeforeFilter = elements.count
if let pattern = opts.grep {
    do {
        let regex = try NSRegularExpression(pattern: pattern, options: [.caseInsensitive])
        elements = elements.filter { e in
            let range = NSRange(e.text.startIndex..<e.text.endIndex, in: e.text)
            return regex.firstMatch(in: e.text, options: [], range: range) != nil
        }
    } catch {
        fail("bad --grep regex: \(error)")
    }
}
if opts.limit > 0 && elements.count > opts.limit { elements = Array(elements.prefix(opts.limit)) }

func jsonString(_ s: String) -> String {
    let d = try! JSONSerialization.data(withJSONObject: [s], options: [])
    let str = String(data: d, encoding: .utf8)!
    return String(str.dropFirst().dropLast())
}

let scanMs = ocrMs + detectMs
let matchNote = opts.grep == nil ? "" : " matched=\(elements.count)/\(totalBeforeFilter)"
if opts.json {
    var out = "{\"width\":\(W),\"height\":\(H),\"ms\":{\"capture\":\(capMs),\"load\":\(loadMs),\"ocr\":\(ocrMs),\"detect\":\(detectMs)},\"count\":\(elements.count),\"total\":\(totalBeforeFilter),\"elements\":["
    for (i, e) in elements.enumerated() {
        if i > 0 { out += "," }
        if opts.compact {
            out += "{\"i\":\(i + 1),\"kind\":\"\(e.kind)\",\"text\":\(jsonString(e.text)),\"center\":[\(e.cx),\(e.cy)]}"
        } else {
            out += "{\"i\":\(i + 1),\"kind\":\"\(e.kind)\",\"text\":\(jsonString(e.text)),\"center\":[\(e.cx),\(e.cy)],\"box\":[\(e.x),\(e.y),\(e.w),\(e.h)],\"conf\":\(String(format: "%.2f", e.conf))}"
        }
    }
    out += "]}"
    print(out)
} else {
    print("# \(header) \(W)x\(H) \(elements.count) elements\(matchNote) scan=\(String(format: "%.2f", Double(scanMs) / 1000.0))s (ocr=\(ocrMs)ms detect=\(detectMs)ms detect=\(detectStatus))")
    for (i, e) in elements.enumerated() {
        let q = e.text.isEmpty ? "" : " " + jsonString(e.text)
        if opts.compact {
            print("\(i + 1) \(e.kind)\(q) | c=\(e.cx),\(e.cy)")
        } else {
            print("\(i + 1) \(e.kind)\(q) | c=\(e.cx),\(e.cy) | box=\(e.x),\(e.y),\(e.w),\(e.h) | conf=\(String(format: "%.2f", e.conf))")
        }
    }
}
FileHandle.standardError.write(String(format: "ui-scan capture=%dms load=%dms ocr=%dms detect=%dms status=%@\n", capMs, loadMs, ocrMs, detectMs, detectStatus).data(using: .utf8)!)
if let err = ocrError {
    FileHandle.standardError.write("ui-scan: OCR error: \(err)\n".data(using: .utf8)!)
}
