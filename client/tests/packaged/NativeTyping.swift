// Isolated XCTest host only. No global keystrokes, pasteboard, or screen capture.
import AppKit
import Foundation
import WebKit

@MainActor
extension Desktop {
    private func typingError(_ message: String) -> NSError {
        NSError(domain: "iWork.Keys", code: 1, userInfo: [NSLocalizedDescriptionKey: message])
    }

    private func foreground(_ view: WKWebView) -> Bool {
        guard let window = view.window, let screen = window.screen, window.isVisible,
              window.isKeyWindow, NSApp.isActive, window.occlusionState.contains(.visible),
              let id = screen.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? UInt32
        else { return false }
        return CGDisplayIsOnline(id) != 0 && CGDisplayIsActive(id) != 0 && CGDisplayIsAsleep(id) == 0
    }

    private func press(_ key: String, window: NSWindow) throws {
        guard NSApp.keyWindow === window else { throw typingError("测试窗口失去键盘焦点") }
        let (code, character): (UInt16, String)
        switch key {
        case "m": (code, character) = (46, "m")
        case "delete": (code, character) = (51, "\u{7f}")
        default: throw typingError("不允许的按键")
        }
        for kind: NSEvent.EventType in [.keyDown, .keyUp] {
            guard let event = NSEvent.keyEvent(with: kind, location: .zero, modifierFlags: [],
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                context: nil, characters: character, charactersIgnoringModifiers: character,
                isARepeat: false, keyCode: code) else { throw typingError("未生成窗口按键") }
            window.sendEvent(event)
        }
    }

    private func gray(_ image: NSImage) throws -> [String: Any] {
        guard let source = image.cgImage(forProposedRect: nil, context: nil, hints: nil)
        else { throw typingError("快照没有像素") }
        let width = source.width, height = source.height
        var bytes = Data(count: width * height)
        try bytes.withUnsafeMutableBytes { pixels in
            guard let context = CGContext(data: pixels.baseAddress, width: width, height: height,
                bitsPerComponent: 8, bytesPerRow: width, space: CGColorSpaceCreateDeviceGray(),
                bitmapInfo: CGImageAlphaInfo.none.rawValue) else { throw typingError("无法读取快照") }
            context.draw(source, in: CGRect(x: 0, y: 0, width: width, height: height))
        }
        return ["width":width, "height":height, "gray":bytes.base64EncodedString()]
    }

    func typeInWindow(_ view: WKWebView, world: WKContentWorld, step: [String: Any]) async throws -> [String: Any] {
        let count = step["count"] as? Int ?? 60
        let label = (step["home"] as? Bool == true) ? "说出想法" : "插话"
        guard foreground(view), let window = view.window, (2...240).contains(count), count.isMultiple(of: 2)
        else { throw typingError("需要可见的专用前台窗口与 2 到 240 之间的偶数样本数") }
        let prepare = #"""
        const fields = [...document.querySelectorAll('.composer textarea')].filter(
            el=>el.getAttribute('aria-label')===label && el.getClientRects().length && !el.disabled);
        const e=fields[0];
        if(fields.length!==1 || e.value!=='' || document.hidden) throw Error('需要空白可见输入框');
        e.focus({preventScroll:true});
        const r=e.getBoundingClientRect(), c=getComputedStyle(e);
        if(document.activeElement!==e || !document.hasFocus() || r.top<0 || r.bottom>innerHeight ||
           r.left<0 || r.right>innerWidth || r.width<80) throw Error('输入框未完整显示或失焦');
        globalThis.typingProbe?.stop();
        const state={field:e,events:[]};
        function record(ev){
          const row={trusted:ev.isTrusted,type:ev.inputType,at:Date.now(),time:performance.now(),
                     visible:!document.hidden,focused:document.activeElement===e&&document.hasFocus(),
                     length:e.value.length,expected:/^m{0,2}$/.test(e.value)};
          state.events.push(row);
          requestAnimationFrame(t=>{row.rAF=t;row.frameAt=Date.now();row.stillVisible=!document.hidden});
        }
        e.addEventListener('input',record);
        state.stop=()=>e.removeEventListener('input',record);
        globalThis.typingProbe=state;
        return [r.left,r.top,Math.min(70,r.width),Math.min(40,r.height),parseFloat(c.fontSize)];
        """#
        // Check the expected value and the event that delivered it. Leave the page intact on error.
        let observed = #"""
        const s=globalThis.typingProbe;
        const row=s.events[index];
        return row && row.frameAt ? {...row,received:s.events.length,ok:s.field.value===value,
          focusedNow:document.activeElement===s.field&&document.hasFocus(),visibleNow:!document.hidden} : null;
        """#
        guard let area = try await view.callAsyncJavaScript(prepare, arguments: ["label":label],
            in: nil, contentWorld: world) as? [Double], area.count == 5 else { throw typingError("没有测量区域") }
        let rect = CGRect(x: area[0], y: area[1], width: area[2], height: area[3])
        guard view.bounds.contains(rect) else { throw typingError("测量区域越界") }
        let snapshot = WKSnapshotConfiguration()
        snapshot.rect = rect
        snapshot.afterScreenUpdates = true
        var rows = [[String: Any]]()
        var expected = ""
        // One real prefix character avoids measuring the disappearance of the placeholder.
        for index in 0..<(count + 2) {
            let key = index == 0 || (index < count && index % 2 == 1) ? "m" : "delete"
            guard foreground(view) else { throw typingError("测试窗口失去前台状态") }
            if key == "m" { expected += "m" } else { expected.removeLast() }
            let epoch = Date().timeIntervalSince1970
            let start = ProcessInfo.processInfo.systemUptime
            try press(key, window: window)
            var event: [String: Any]?
            while ProcessInfo.processInfo.systemUptime - start < 1 {
                event = try await view.callAsyncJavaScript(observed,
                    arguments: ["index":index, "value":expected], in: nil, contentWorld: world) as? [String: Any]
                if event != nil { break }
                try await Task.sleep(nanoseconds: 1_000_000)
            }
            guard let event, event["received"] as? Int == index + 1, event["ok"] as? Bool == true
            else { throw typingError("未观察到对应的原生输入和下一帧，序号 \(index)") }
            let pic = try await view.takeSnapshot(configuration: snapshot)
            let end = ProcessInfo.processInfo.systemUptime
            let endEpoch = Date().timeIntervalSince1970
            rows.append(["index":index, "key":key, "value":expected, "epoch":epoch, "start":start,
                         "end":end, "captured":endEpoch, "elapsedMs":(end-start)*1000,
                         "window":foreground(view), "event":event, "pixels":try gray(pic)])
        }
        _ = try await view.callAsyncJavaScript(
            "globalThis.typingProbe.stop();delete globalThis.typingProbe;return true",
            arguments: [:], in: nil, contentWorld: world)
        return ["count":count, "area":area, "label":label, "rows":rows]
    }
}
