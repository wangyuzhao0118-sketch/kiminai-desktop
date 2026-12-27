import AppKit
import WebKit

@_silgen_name("kimi_sound")
private func playCue(_ name: UnsafePointer<CChar>, _ preview: Int32)

// 独立的本地窗口。父进程只传一条学习资料，退出时只交回用户选定的问题和难点。
final class Study: NSObject, NSWindowDelegate, WKNavigationDelegate, WKScriptMessageHandler {
    let request: [String: Any]
    let win: NSWindow
    let web: WKWebView
    var reply: [String: String] = [:]
    var ready = false

    init(_ request: [String: Any]) {
        self.request = request
        let options = WKWebViewConfiguration()
        options.websiteDataStore = .nonPersistent()
        options.preferences.javaScriptCanOpenWindowsAutomatically = false
        web = WKWebView(frame: .zero, configuration: options)
        let height = min(860, (NSScreen.main?.visibleFrame.height ?? 850) - 85)
        win = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 660, height: height),
                       styleMask: [.titled, .closable, .resizable, .miniaturizable],
                       backing: .buffered, defer: false)
        super.init()
        win.title = "基米奈 · 学习室"
        win.minSize = NSSize(width: 360, height: 440)
        win.isReleasedWhenClosed = false
        win.contentView = web
        win.delegate = self
        web.navigationDelegate = self
        web.configuration.userContentController.add(self, name: "kimiStudy")
        win.center()
    }

    func start() {
        let folder = URL(fileURLWithPath: CommandLine.arguments[0]).deletingLastPathComponent().deletingLastPathComponent()
        guard let html = try? String(contentsOf: folder.appendingPathComponent("Resources/study.html"), encoding: .utf8) else { exit(2) }
        web.loadHTMLString(html, baseURL: nil)
        win.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        let permitted = !ready && action.targetFrame?.isMainFrame == true && action.request.url?.absoluteString == "about:blank"
        decisionHandler(permitted ? .allow : .cancel)
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        guard !ready else { return }
        ready = true
        web.callAsyncJavaScript("startStudy(config); return true", arguments: ["config": request], in: nil, in: .page) { result in
            if case .failure = result { exit(3) }
        }
    }

    func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        guard message.frameInfo.isMainFrame, let str = message.body as? String,
              str.utf8.count < 48000,
              let obj = try? JSONSerialization.jsonObject(with: Data(str.utf8)) as? [String:String],
              let text = obj["text"] else { return }
        switch obj["kind"] {
        case "sound" where text.utf8.count <= 24 && !text.contains("\0"):
            text.withCString { playCue($0, 0) }
        case "habit": reply["habit"] = text
        case "save": reply["review"] = text
        case "draft" where !text.isEmpty && text.count <= 6000:
            reply["draft"] = text
            win.close()
        default: break
        }
    }

    func windowWillClose(_ notification: Notification) { finish() }
    @objc func finish() {
        if let data = try? JSONSerialization.data(withJSONObject: reply) {
            FileHandle.standardOutput.write(data)
        }
        exit(0)
    }
}
let data = FileHandle.standardInput.readDataToEndOfFile()
guard let request = try? JSONSerialization.jsonObject(with: data) as? [String:Any] else { exit(1) }
let app = NSApplication.shared
app.setActivationPolicy(.regular)
let study = Study(request)
let main = NSMenu()
let menu = NSMenu()
let entry = main.addItem(withTitle: "学习室", action: nil, keyEquivalent: "")
main.setSubmenu(menu, for: entry)
menu.addItem(withTitle: "关闭", action: #selector(Study.finish), keyEquivalent: "w").target = study
menu.addItem(withTitle: "退出", action: #selector(Study.finish), keyEquivalent: "q").target = study
let edit = NSMenu()
main.setSubmenu(edit, for: main.addItem(withTitle: "编辑", action: nil, keyEquivalent: ""))
for (t,a,k) in [("撤销","undo:","z"),("剪切","cut:","x"),("复制","copy:","c"),("粘贴","paste:","v"),("全选","selectAll:","a")] {
    edit.addItem(withTitle: t, action: Selector(a), keyEquivalent: k)
}
app.mainMenu = main
study.start()
app.run()
