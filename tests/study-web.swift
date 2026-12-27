// 先运行 python3 scripts/study.py --demo，再运行 swift tests/study-web.swift。
import AppKit
import WebKit

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let options = WKWebViewConfiguration()
options.websiteDataStore = .nonPersistent()
let web = WKWebView(frame: NSRect(x: 0, y: 0, width: 390, height: 750), configuration: options)
let answer = CommandLine.arguments.contains("--answer")
let matrix = CommandLine.arguments.contains("--matrix")
let html = try String(contentsOfFile: matrix ? "target/matrix.html" : answer ? "target/gradient.html" : "target/study.html", encoding: .utf8)
let checks = try String(contentsOfFile: matrix ? "tests/study-matrix-demo.js" : answer ? "tests/study-answer.js" : "tests/study-web.js", encoding: .utf8)

final class Check: NSObject, WKNavigationDelegate {
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        webView.callAsyncJavaScript(checks, in: nil, in: .page) { result in
            switch result {
            case .failure(let error):
                print(error as NSError)
                exit(1)
            case .success(let value):
                print(value)
                exit(0)
            }
        }
    }
}
let checker = Check()
web.navigationDelegate = checker
web.loadHTMLString(html, baseURL: nil)
DispatchQueue.main.asyncAfter(deadline: .now() + 30) {
    print("WebKit 测试超时")
    exit(2)
}
app.run()
