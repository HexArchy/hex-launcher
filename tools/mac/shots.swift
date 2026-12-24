// The interface in the engine it has on a Mac: opens routes of the mock UI in off-screen WKWebViews, takes a picture of each and writes
// what the page reports (errors of the console, blocked content, the checks of hex-e2e, the place of every element) next to it.
// Needs only the command line tools. No window is seen, nothing is asked: the pictures come from WKWebView, not from the screen.
//   swiftc -O tools/mac/shots.swift -o <temp>/shots && <temp>/shots --out=<dir> --routes-file=<file>     (node tools/legible.mjs --list > <file>)
//   <temp>/shots --out=<dir> --routes=home/0,settings/window --langs=ru --sizes=1280x800 --text=standard,largest
//   --js=<file>  a script that runs in every page after it has settled; what it returns goes to the "js" field of the .json
//   --jpg  smaller files  --wait=1700  --jobs=6  --scale=1 (2: every pixel of a Retina screen)  --live (animations on)  --no-csp
// Compare with Chromium on another computer: tools/mac/pair.mjs. Guide: docs/testing.md.
import AppKit
import UniformTypeIdentifiers
import WebKit

setbuf(stdout, nil)
let args = CommandLine.arguments.dropFirst()
func arg(_ k: String) -> String? { args.first { $0.hasPrefix("--\(k)=") }.map { String($0.dropFirst(k.count + 3)) } }
func flag(_ k: String) -> Bool { args.contains("--\(k)") }
func list(_ k: String, _ d: String) -> [String] { (arg(k) ?? d).split(separator: ",").map(String.init) }
func die(_ s: String) -> Never { FileHandle.standardError.write((s + "\n").data(using: .utf8)!); exit(2) }

let root = URL(fileURLWithPath: arg("root") ?? FileManager.default.currentDirectoryPath).standardizedFileURL
let ui = root.appendingPathComponent("crates/hex-app/ui").resolvingSymlinksInPath()
guard let outArg = arg("out") else { die("--out=<dir> is missing") }
let out = URL(fileURLWithPath: outArg)
func text(_ path: String) -> String {
    guard let s = try? String(contentsOfFile: path, encoding: .utf8) else { die("cannot read \(path); run it in the repository or give --root=") }
    return s
}
func read(_ p: String) -> String { text(root.appendingPathComponent(p).path) }

/// The list lives in tools/legible.mjs; `--routes-file` takes one route per line (`node tools/legible.mjs --list`).
let routes: [String] = arg("routes-file").map { text($0).split(whereSeparator: \.isNewline).map(String.init) } ?? list("routes", "")
if routes.isEmpty { die("--routes=<a,b> or --routes-file=<file> is missing") }
// an injected script has no address of its own to import from
let checks = read("crates/hex-e2e/js/checks.js").replacingOccurrences(of: "import('/js/", with: "import(location.protocol + '//' + location.host + '/js/")
let probe = read("tools/mac/probe.js")
let extra = arg("js").map { text($0) }
let scale = Double(arg("scale") ?? "1") ?? 1
let jpg = flag("jpg")
let settle = Double(arg("wait") ?? "1700") ?? 1700
/// The rules of the real app: what they block here is blocked there.
let csp: String? = flag("no-csp") ? nil : {
    let conf = try? JSONSerialization.jsonObject(with: Data(read("crates/hex-app/tauri.conf.json").utf8)) as? [String: Any]
    return ((conf?["app"] as? [String: Any])?["security"] as? [String: Any])?["csp"] as? String
}().map { $0.replacingOccurrences(of: "media-src", with: "media-src data:") }   // the videos of the mocks

struct Job { let route, lang, text: String; let w, h: Int
    var name: String { "\(route)-\(lang)-\(w)x\(h)-\(text)".replacingOccurrences(of: "[^A-Za-z0-9_.-]+", with: "_", options: .regularExpression) }
    var hash: String {
        var s = route + "&macos&lang=" + lang
        if route.range(of: "&(pad|kbd)", options: .regularExpression) == nil { s += "&kbd" }
        if !flag("live") { s += "&static" }
        if text != "standard" { s += "&text=" + text }
        return s
    }
    /// The same patience as tools/legible.mjs: replayed keys and screens that open late.
    var wait: Double {
        let keys = route.range(of: "keys=[^&]*", options: .regularExpression).map { route[$0].split(separator: ".").count } ?? 0
        let late = route.range(of: "sheet|ask|manage|artpick|artedit|saves|copies|off|system", options: .regularExpression) != nil
        return settle + 230 * Double(keys) + (late ? 900 : 0)
    }
}

/// The page comes from an own scheme, as in the app: no port, no network.
final class Files: NSObject, WKURLSchemeHandler {
    func webView(_ v: WKWebView, start task: WKURLSchemeTask) {
        let url = task.request.url!
        let f = ui.appendingPathComponent(url.path == "/" ? "index.html" : url.path).resolvingSymlinksInPath()
        guard f.path.hasPrefix(ui.path + "/"), let d = try? Data(contentsOf: f) else {
            task.didReceive(HTTPURLResponse(url: url, statusCode: 404, httpVersion: "HTTP/1.1", headerFields: ["Content-Type": "text/plain"])!)
            task.didFinish()
            return
        }
        var head = ["Content-Type": f.pathExtension == "js" ? "text/javascript" : UTType(filenameExtension: f.pathExtension)?.preferredMIMEType ?? "application/octet-stream", "Content-Length": "\(d.count)", "Accept-Ranges": "bytes"]
        if let csp, f.pathExtension == "html" { head["Content-Security-Policy"] = csp }
        // <video> asks for pieces
        var body = d, code = 200
        if let r = task.request.value(forHTTPHeaderField: "Range"), let m = r.range(of: #"\d+-\d*"#, options: .regularExpression) {
            let p = r[m].split(separator: "-", omittingEmptySubsequences: false)
            let a = min(Int(p[0]) ?? 0, max(0, d.count - 1)), b = min(Int(p[1]) ?? d.count - 1, d.count - 1)
            if a <= b { body = d.subdata(in: a..<(b + 1)); code = 206; head["Content-Range"] = "bytes \(a)-\(b)/\(d.count)"; head["Content-Length"] = "\(body.count)" }
        }
        task.didReceive(HTTPURLResponse(url: url, statusCode: code, httpVersion: "HTTP/1.1", headerFields: head)!)
        task.didReceive(body)
        task.didFinish()
    }
    func webView(_ v: WKWebView, stop task: WKURLSchemeTask) {}
}

let LISTEN = """
(() => {
  const say = (k, m) => webkit.messageHandlers.log.postMessage(k + ' ' + m);
  const text = (x) => x instanceof Error ? x.message + ' ' + (x.stack || '').split('\\n')[0] : typeof x === 'object' ? JSON.stringify(x) : String(x);
  for (const k of ['error', 'warn']) { const old = console[k]; console[k] = (...a) => { say('[' + k + ']', a.map(text).join(' ')); old.apply(console, a); }; }
  addEventListener('error', (e) => /^data:video/.test(e.target.src || '') || say('[exception]', e.target !== window && e.target.tagName ? 'not loaded: ' + e.target.tagName + ' ' + (e.target.currentSrc || e.target.src || e.target.href || '').slice(0, 160) : e.message + ' ' + (e.filename || '').split('/').pop() + ':' + e.lineno), true);
  addEventListener('unhandledrejection', (e) => say('[exception]', 'unhandled: ' + text(e.reason)));
  addEventListener('securitypolicyviolation', (e) => say('[blocked]', e.violatedDirective + ' ' + e.blockedURI.slice(0, 160)));
})();
"""

final class Page: NSObject, WKNavigationDelegate, WKScriptMessageHandler {
    let view: WKWebView, window: NSWindow
    var logs: [String] = []
    var loaded: CheckedContinuation<Void, Never>?
    init(_ n: Int) {
        let c = WKWebViewConfiguration()
        c.websiteDataStore = .nonPersistent()
        c.setURLSchemeHandler(Files(), forURLScheme: "tauri")
        c.mediaTypesRequiringUserActionForPlayback = .all   // no sound
        c.userContentController.addUserScript(WKUserScript(source: LISTEN + checks, injectionTime: .atDocumentStart, forMainFrameOnly: true))
        view = WKWebView(frame: NSRect(x: 0, y: 0, width: 1280, height: 800), configuration: c)
        window = NSWindow(contentRect: NSRect(x: -30000, y: -30000, width: 1280, height: 800), styleMask: .borderless, backing: .buffered, defer: false)
        super.init()
        c.userContentController.add(self, name: "log")
        view.navigationDelegate = self
        // a window nobody sees gets no animation frames and slow timers; the switch is private, so it is asked for first
        let seen = Selector(("_setWindowOcclusionDetectionEnabled:"))
        if view.responds(to: seen) { (view as NSObject).perform(seen, with: nil) }
        window.contentView = view
        window.isReleasedWhenClosed = false
        window.ignoresMouseEvents = true
        window.orderBack(nil)
    }
    func userContentController(_ c: WKUserContentController, didReceive m: WKScriptMessage) { logs.append("\(m.body)") }
    func webView(_ v: WKWebView, didFinish n: WKNavigation!) { loaded?.resume(); loaded = nil }
    func webView(_ v: WKWebView, didFailProvisionalNavigation n: WKNavigation!, withError e: Error) { logs.append("[exception] \(e.localizedDescription)"); loaded?.resume(); loaded = nil }
    func webViewWebContentProcessDidTerminate(_ v: WKWebView) { logs.append("[exception] the web process ended"); loaded?.resume(); loaded = nil }

    @MainActor func run(_ j: Job, _ nr: Int) async -> Bool {
        window.setContentSize(NSSize(width: j.w, height: j.h))
        window.setFrameOrigin(NSPoint(x: -30000, y: -30000))
        logs = []
        await withCheckedContinuation { c in loaded = c; view.load(URLRequest(url: URL(string: "tauri://localhost/index.html?n=\(nr)#" + (j.hash.addingPercentEncoding(withAllowedCharacters: .urlFragmentAllowed) ?? j.hash))!)) }
        try? await Task.sleep(nanoseconds: UInt64(j.wait * 1e6))
        var r: [String: Any] = ["route": j.route, "lang": j.lang, "size": "\(j.w)x\(j.h)", "text": j.text]
        do {
            if let x = extra { r["js"] = try await view.callAsyncJavaScript(x, arguments: ["lang": j.lang], contentWorld: .page) ?? NSNull() }
            for (k, v) in (try await view.callAsyncJavaScript(probe, arguments: ["lang": j.lang], contentWorld: .page) as? [String: Any]) ?? [:] { r[k] = v }
        } catch { logs.append("[exception] script: \((error as NSError).userInfo["WKJavaScriptExceptionMessage"] ?? error)") }
        do {
            let c = WKSnapshotConfiguration()
            c.rect = NSRect(x: 0, y: 0, width: j.w, height: j.h)
            let img = try await view.takeSnapshot(configuration: c)
            let b = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(Double(j.w) * scale), pixelsHigh: Int(Double(j.h) * scale), bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
            NSGraphicsContext.saveGraphicsState()
            NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: b)
            NSGraphicsContext.current?.imageInterpolation = .high
            img.draw(in: NSRect(x: 0, y: 0, width: b.pixelsWide, height: b.pixelsHigh))
            NSGraphicsContext.restoreGraphicsState()
            try b.representation(using: jpg ? .jpeg : .png, properties: [.compressionFactor: 0.9])!.write(to: out.appendingPathComponent(j.name + (jpg ? ".jpg" : ".png")))
        } catch { logs.append("[exception] picture: \(error.localizedDescription)") }
        r["logs"] = logs
        try? JSONSerialization.data(withJSONObject: r, options: [.sortedKeys]).write(to: out.appendingPathComponent(j.name + ".json"))
        for l in logs { print("\(j.route) \(j.lang) \(j.w)x\(j.h) \(j.text): \(l.prefix(260))") }
        return logs.isEmpty
    }
}

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)   // no Dock icon, never in front
try? FileManager.default.createDirectory(at: out, withIntermediateDirectories: true)
var todo: [Job] = []
for s in list("sizes", "1280x800,2560x1440") { for t in list("text", "standard") { for l in list("langs", "ru,en") { for r in routes {
    let p = s.split(separator: "x").compactMap { Int($0) }
    if p.count != 2 { die("--sizes=<width>x<height>,...") }
    todo.append(Job(route: r, lang: l, text: t, w: p[0], h: p[1]))
} } } }
let total = todo.count, started = Date()
Task { @MainActor in
    var bad = 0, nr = 0
    todo.reverse()
    await withTaskGroup(of: Void.self) { g in
        for n in 0..<min(Int(arg("jobs") ?? "6") ?? 6, total) {
            g.addTask { @MainActor in
                let p = Page(n)
                while let j = todo.popLast() { nr += 1; if !(await p.run(j, nr)) { bad += 1 } }
                p.window.close()
            }
        }
    }
    print("\(total) pictures in \(Int(Date().timeIntervalSince(started))) s, \(bad) with messages")
    exit(bad > 0 ? 1 : 0)
}
app.run()
