import AppKit
import SwiftUI

private let base = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Application Support/基米奈")
private let helper = URL(fileURLWithPath: CommandLine.arguments[0]).standardizedFileURL
    .deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("Resources/Core/manage.py")

private struct Preferences {
    var host = ""
    var agy = "neon"
    var claude = "sonnet"
    var network = false
    init() {
        if let data = try? Data(contentsOf: base.appendingPathComponent("host-config.json")),
           let p = try? JSONSerialization.jsonObject(with: data) as? [String:Any] {
            host = p["host"] as? String ?? ""
            agy = p["model"] as? String ?? "neon"
            claude = p["claude"] as? String ?? "sonnet"
            network = p["network"] as? Bool ?? false
        }
    }
}

private typealias SetupState<Value> = SwiftUI.State<Value>
private struct ServiceView: View {
    @SetupState private var prefs = Preferences()
    @SetupState private var remote = !Preferences().host.isEmpty
    @SetupState private var busy = false
    @SetupState private var failed = false
    @SetupState private var text = "已安装服务的 Mac 可以直接连接。"
    @SetupState private var confirm = ""
    @SetupState private var confirming = false
    @SetupState private var showingCode = false
    @SetupState private var serial = 0
    private var host: String { remote ? prefs.host.trimmingCharacters(in: .whitespaces) : "" }

    private func run(_ operation: String) {
        guard !busy else { return }
        if remote && host.isEmpty { text = "请填写远程 Mac 的 SSH 别名。"; failed = true; return }
        let args = ["-B",helper.path,operation,"--host",host,"--model",prefs.agy,"--claude",prefs.claude] + (prefs.network || remote ? ["--network"] : [])
        serial += 1
        let current = serial
        busy = true
        failed = false
        showingCode = false
        text = operation == "install" ? "正在核对安装文件和启动状态…" : "正在连接服务…"
        DispatchQueue.global(qos:.userInitiated).async {
            let p = Process(), out = Pipe()
            p.executableURL = URL(fileURLWithPath:"/usr/bin/python3")
            p.arguments = args
            p.standardInput = FileHandle.nullDevice
            p.standardOutput = out
            p.standardError = out
            do {
                try p.run()
                let data = out.fileHandleForReading.readDataToEndOfFile()
                p.waitUntilExit()
                let result = String(decoding:data,as:UTF8.self).trimmingCharacters(in:.whitespacesAndNewlines)
                let bad = p.terminationStatus != 0
                DispatchQueue.main.async {
                    busy = false
                    failed = bad
                    showingCode = operation == "pair" && !bad
                    text = result.isEmpty ? "请检查 Python 和命令行工具。" : result
                    if showingCode {
                        DispatchQueue.main.asyncAfter(deadline:.now()+600) {
                            if serial == current { text = "配对码已过期。"; showingCode = false }
                        }
                    }
                }
            } catch {
                DispatchQueue.main.async { busy = false; failed = true; text = "请先安装 macOS 命令行工具。" }
            }
        }
    }

    var body: some View {
        VStack(alignment:.leading,spacing:16) {
            HStack(spacing:12) {
                Image(systemName:"rectangle.connected.to.line.below").font(.system(size:25,weight:.medium)).foregroundStyle(.indigo)
                VStack(alignment:.leading,spacing:3) {
                    Text("服务与配对").font(.title2.bold())
                    Text("让基米奈在选定的 Mac 上运行。").foregroundStyle(.secondary)
                }
                Spacer()
                Button("检查状态"){run("status")}
            }
            Picker("运行位置",selection:$remote) {
                Text("本机").tag(false)
                Text("远程 Mac").tag(true)
            }.pickerStyle(.segmented).labelsHidden()
            if remote {
                TextField("SSH 别名或 用户名@主机", text:$prefs.host).textFieldStyle(.roundedBorder)
                Text("先在终端配置 SSH 免交互登录，并让两台设备连接同一 Tailscale 网络。").font(.callout).foregroundStyle(.secondary)
            } else {
                Toggle("允许通过 Tailscale 连接手机和其他 Mac",isOn:$prefs.network)
                Text("默认只接受本机连接。修改后点「安装或更新」生效。").font(.callout).foregroundStyle(.secondary)
            }
            GroupBox {
                VStack(alignment:.leading,spacing:12) {
                    HStack {
                        Text("模型与账号").font(.headline)
                        Spacer()
                        Button("打开 AGY 登录"){run("agy")}
                        Button("打开 Claude 登录"){run("claude")}
                    }
                    Text("先安装并登录自己的 AGY CLI。Claude Code 可选，登录在终端完成。").font(.callout).foregroundStyle(.secondary)
                    HStack {
                        Picker("基米奈",selection:$prefs.agy) {
                            Text("Neon Medium").tag("neon")
                            Text("Helium Medium").tag("helium")
                        }
                        Spacer().frame(width:18)
                        Picker("Claude",selection:$prefs.claude) {
                            Text("Sonnet").tag("sonnet")
                            Text("Opus").tag("opus")
                            Text("Haiku").tag("haiku")
                        }
                    }
                    Divider()
                    HStack {
                        Button("安装或更新"){run("install")}
                        Button("连接这台 Mac"){run("connect")}.buttonStyle(.borderedProminent)
                        Spacer()
                        Button("生成手机配对码"){ run("pair") }
                    }
                }.padding(10)
            }
            HStack(spacing:12) {
                if busy { ProgressView().controlSize(.small) }
                else { Image(systemName:failed ? "exclamationmark.circle" : showingCode ? "iphone" : "info.circle")
                    .foregroundStyle(failed ? Color.orange : Color.indigo).font(.title3) }
                Text(text).font(showingCode ? .system(size:15,weight:.medium,design:.monospaced) : .body)
                    .textSelection(.enabled).lineLimit(4).fixedSize(horizontal:false,vertical:true)
                Spacer(minLength:0)
            }.padding(12).frame(maxWidth:.infinity,minHeight:65,alignment:.leading)
                .background(.quaternary.opacity(0.45),in:RoundedRectangle(cornerRadius:11))
            HStack {
                Button("启动"){run("start")}
                Button("停止"){confirm="stop"; confirming=true}
                Button("查看 AGY 终端"){run("attach")}
                Spacer()
                Button("卸载服务",role:.destructive){confirm="uninstall"; confirming=true}
            }
        }.padding(23).frame(width:556).disabled(busy)
        .alert(confirm=="stop" ? "停止选中 Mac 上的服务？" : "卸载选中 Mac 上的服务？",isPresented:$confirming) {
            Button("取消",role:.cancel){ }
            Button("继续",role:.destructive){run(confirm)}
        } message: {
            Text(confirm=="stop" ? "手机和桌面会暂时断开。可以随时重新启动。" : "将停止服务并移除登录项和程序文件。聊天、配对和工作区会保留。")
        }
        .onChange(of:remote) { _ in serial += 1; text = "点「检查状态」查看所选 Mac。"; showingCode = false; failed = false }
    }
}

class SetupDelegate: NSObject, NSApplicationDelegate {
    var window:NSWindow?
    func applicationDidFinishLaunching(_ note:Notification) {
        let view = NSHostingController(rootView:ServiceView())
        let w = NSWindow(contentViewController:view)
        w.title="基米奈"
        w.styleMask=[.titled,.closable,.miniaturizable]
        w.isReleasedWhenClosed=false
        w.center()
        w.makeKeyAndOrderFront(nil)
        self.window=w
        NSApp.activate(ignoringOtherApps:true)
    }
    func applicationShouldTerminateAfterLastWindowClosed(_ sender:NSApplication) -> Bool { true }
}
let app = NSApplication.shared
let delegate = SetupDelegate()
app.delegate = delegate
app.setActivationPolicy(.regular)
app.run()
