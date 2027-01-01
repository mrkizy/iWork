// macOS application-hosted tests only. No code in this target is linked into iWork.
import AppKit
import Foundation
import WebKit
import XCTest

@MainActor
final class Desktop: XCTestCase {
    private func webView(in node: NSView) -> WKWebView? {
        if let wk = node as? WKWebView { return wk }
        for child in node.subviews {
            if let wk = webView(in: child) { return wk }
        }
        return nil
    }

    private func waitForWindow(measuring: Bool = false) async throws -> WKWebView {
        let deadline = ProcessInfo.processInfo.systemUptime + 20
        while ProcessInfo.processInfo.systemUptime < deadline {
            for window in NSApp.windows {
                if let view = window.contentView, let wk = webView(in: view),
                   wk.url?.scheme == "tauri" && !wk.isLoading {
                    return wk
                }
            }
            try await Task.sleep(nanoseconds: measuring ? 8_000_000 : 125_000_000)
        }
        throw NSError(domain: "No loaded iWork window", code: 1)
    }

    private func screenshot(_ wk: WKWebView, at url: URL) async throws {
        let pic = try await wk.takeSnapshot(configuration: nil)
        let data = try XCTUnwrap(pic.tiffRepresentation)
        let image = try XCTUnwrap(NSBitmapImageRep(data: data))
        let png = try XCTUnwrap(image.representation(using: .png, properties: [:]))
        try png.write(to: url, options: .atomic)
    }

    private func output(_ value: [String: Any], at url: URL) throws {
        try JSONSerialization.data(withJSONObject: value, options: [.sortedKeys])
            .write(to: url, options: .atomic)
    }

    // Only the display containing this test window; never enumerate other windows.
    private func display(_ view: WKWebView) -> [String: Any] {
        guard let window = view.window, let screen = window.screen,
              let id = screen.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? UInt32
        else { return [:] }
        let viewport = window.convertToScreen(view.convert(view.bounds, to: nil))
        var result: [String: Any] = [
            "id":id, "width":screen.frame.width, "height":screen.frame.height,
            "active":CGDisplayIsActive(id) != 0, "online":CGDisplayIsOnline(id) != 0,
            "asleep":CGDisplayIsAsleep(id) != 0, "keyWindow":window.isKeyWindow,
            "appActive":NSApp.isActive, "windowVisible":window.isVisible,
            "viewportOnScreen":!viewport.isEmpty && screen.frame.contains(viewport),
        ]
        if #available(macOS 12.0, *) { result["maximumFramesPerSecond"] = screen.maximumFramesPerSecond }
        return result
    }

    // Use the kernel start time, not the start of XCTest or DOMContentLoaded.
    private func startup(in root: URL, entered: Double) async throws {
        var info = proc_bsdinfo()
        let size = Int32(MemoryLayout<proc_bsdinfo>.size)
        guard proc_pidinfo(getpid(), PROC_PIDTBSDINFO, 0, &info, size) == size else {
            return XCTFail("没有此测试进程的启动时间")
        }
        let created = Double(info.pbi_start_tvsec) + Double(info.pbi_start_tvusec) / 1_000_000
        let wk = try await waitForWindow(measuring: true)
        let world = WKContentWorld.world(name: "iWorkDesktopTests")
        let ready = #"""
        const menu = document.querySelector('.sidebar');
        return !document.hidden && !!menu && menu.innerText.includes('后台已连接') &&
          menu.querySelector('.count')?.innerText.trim() === '428' &&
          menu.querySelector('.side-projects')?.innerText.includes('季度报告') &&
          !!document.querySelector('.composer textarea:not(:disabled)');
        """#
        wk.window?.makeKeyAndOrderFront(nil)
        let activated = NSApp.isActive || NSRunningApplication.current.activate(options: [])
        for _ in 0..<500 {
            if NSApp.isActive, wk.window?.isKeyWindow == true,
               try await wk.callAsyncJavaScript(ready, arguments: [:],
                    in: nil, contentWorld: world) as? Bool == true {
                let restored = Date().timeIntervalSince1970
                let keys = try await typeInWindow(wk, world: world, step: ["home": true, "count": 2])
                let result: [String: Any] = [
                    "pid":getpid(), "created":created, "entered":entered, "step":0,
                    "ready":restored, "restoring":true, "metrics":keys, "display":display(wk),
                    "visible":wk.window?.occlusionState.contains(.visible) ?? false,
                ]
                try output(result, at: root.appendingPathComponent("startup.result"))
                try await screenshot(wk, at: root.appendingPathComponent("startup.png"))
                return
            }
            try await Task.sleep(nanoseconds: 8_000_000)
        }
        let rendered = try await wk.callAsyncJavaScript(ready, arguments: [:],
            in: nil, contentWorld: world) as? Bool == true
        try output(["activated":activated, "rendered":rendered, "display":display(wk)],
                   at: root.appendingPathComponent("startup-failure.json"))
        XCTFail("未见可操作的季度报告项目、待答复信件或前台输入框")
    }

    func testApplication() async throws {
        let entered = Date().timeIntervalSince1970
        let env = ProcessInfo.processInfo.environment
        let root = URL(fileURLWithPath: try XCTUnwrap(env["IWORK_TEST_RUN"])).resolvingSymlinksInPath()
        let host = Bundle.main.bundleURL.resolvingSymlinksInPath()
        func samePath(_ path: String?, _ leaf: String) -> Bool {
            guard let path else {return false}
            let lhs = try? FileManager.default.attributesOfItem(atPath:path)
            let rhs = try? FileManager.default.attributesOfItem(atPath:root.appendingPathComponent(leaf).path)
            guard let a = lhs?[.systemFileNumber] as? NSNumber, let b = rhs?[.systemFileNumber] as? NSNumber else {return false}
            return a == b && (lhs?[.systemNumber] as? NSNumber) == (rhs?[.systemNumber] as? NSNumber)
        }
        guard let identifier = Bundle.main.bundleIdentifier,
              identifier == "dev.iwork.client" || identifier.hasPrefix("dev.iwork.client.test"),
              samePath(host.path, "iWork.app"),
              samePath(env["IWORK_DATA_DIR"], "data"),
              samePath(env["IWORK_WORK_ROOT"], "work")
        else { return XCTFail("The test must use an isolated iWork installation: \(host.path), \(root.path), \(Bundle.main.bundleIdentifier ?? "-")") }
        if FileManager.default.fileExists(atPath: root.appendingPathComponent("startup-check").path) {
            try await startup(in: root, entered: entered)
            return
        }
        let bridge = root.appendingPathComponent("steps")
        let source = try String(contentsOf: Bundle(for: Desktop.self)
            .url(forResource: "page", withExtension: "js")!, encoding: .utf8)
        let measure = try String(contentsOf: Bundle(for: Desktop.self)
            .url(forResource: "measure", withExtension: "js")!, encoding: .utf8)
        let stream = try String(contentsOf: Bundle(for: Desktop.self)
            .url(forResource: "stream", withExtension: "js")!, encoding: .utf8)
        let wk = try await waitForWindow()
        let world = WKContentWorld.world(name: "iWorkDesktopTests")
        let start = ProcessInfo.processInfo.systemUptime
        try String(getpid()).write(to: root.appendingPathComponent("client.pid"), atomically: true, encoding: .utf8)
        var slot = 1
        var last = -60.0
        while ProcessInfo.processInfo.systemUptime - start < 36_000 {
            let elapsed = ProcessInfo.processInfo.systemUptime - start
            if elapsed - last >= 15 {
                let ready: Any? = try await wk.callAsyncJavaScript(
                    "return document.body?.innerText?.includes('后台已连接') || false",
                    arguments: [:], in: nil, contentWorld: world)
                try output(["elapsed":elapsed, "connected":ready ?? false, "time":Date().timeIntervalSince1970],
                           at: root.appendingPathComponent("heartbeat.json"))
                last = elapsed
            }
            let file = bridge.appendingPathComponent(String(format: "%05d", slot))
            let request = file.appendingPathExtension("json")
            if !FileManager.default.fileExists(atPath: request.path) {
                try await Task.sleep(nanoseconds: 220_000_000)
                continue
            }
            let step = try XCTUnwrap(try JSONSerialization.jsonObject(with: Data(contentsOf: request)) as? [String: Any])
            let action = step["op"] as? String
            var result: [String: Any] = ["elapsed":elapsed, "time":Date().timeIntervalSince1970, "step":slot]
            do {
                if action == "stream-start" || action == "stream-end" {
                    result["metrics"] = try await wk.callAsyncJavaScript(stream, arguments: ["step":step],
                                                                        in: nil, contentWorld: world)
                    result["visible"] = wk.window?.occlusionState.contains(.visible) ?? false
                } else if action == "native-typing" {
                    result["metrics"] = try await typeInWindow(wk, world: world, step: step)
                    result["visible"] = wk.window?.occlusionState.contains(.visible) ?? false
                } else if action == "measure" || action == "metrics" {
                    result["metrics"] = try await wk.callAsyncJavaScript(measure, arguments: ["step":step],
                                                                        in: nil, contentWorld: world)
                    result["visible"] = wk.window?.occlusionState.contains(.visible) ?? false
                } else if action == "shot" {
                    try await screenshot(wk, at: file.appendingPathExtension("png"))
                } else if action == "close-window" {
                    let window = try XCTUnwrap(wk.window)
                    result["before"] = window.isVisible
                    window.performClose(nil)
                    for _ in 0..<100 {
                        if !window.isVisible { break }
                        try await Task.sleep(nanoseconds: 50_000_000)
                    }
                    result["after"] = window.isVisible
                } else if action == "size", let w = step["width"] as? Int, let h = step["height"] as? Int {
                    wk.window?.setContentSize(NSSize(width: max(880, min(1800, w)), height: max(640, min(1080, h))))
                } else if action != "finish" {
                    if action != "dump" {
                        let before = ProcessInfo.processInfo.systemUptime
                        _ = try await wk.callAsyncJavaScript(source, arguments: ["step": step],
                                                              in: nil, contentWorld: world)
                        result["dispatch_ms"] = (ProcessInfo.processInfo.systemUptime - before) * 1000
                        try await Task.sleep(nanoseconds: 90_000_000)
                    }
                    let before = ProcessInfo.processInfo.systemUptime
                    let observation: Any? = try await wk.callAsyncJavaScript(
                        source, arguments: ["step": ["op": "dump"]], in: nil, contentWorld: world)
                    result["observe_ms"] = (ProcessInfo.processInfo.systemUptime - before) * 1000
                    result["page"] = observation
                }
            } catch let error as NSError {
                result["error"] = error.userInfo["WKJavaScriptExceptionMessage"] as? String ?? error.localizedDescription
            }
            if result["metrics"] != nil { result["display"] = display(wk) }
            try output(result, at: file.appendingPathExtension("result"))
            if action == "finish" { return }
            slot += 1
        }
        XCTFail("The test did not signal completion")
    }
}
