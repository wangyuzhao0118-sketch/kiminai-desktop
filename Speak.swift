// 朗读：从标准输入收声音，边收边放。主程序关掉它就是停止。
// 第一个字节是 S：后面 4 字节采样率（大端），再是 16 位单声道声音。是 T：后面是文字，改用系统声音念。
// 测试：KIMINAI_MUTE=1 时照常走流程但不出声。
import AVFoundation
import Foundation

func read(_ n: Int) -> Data {
    var d = Data(count: n), at = 0
    while at < n {
        let got = d.withUnsafeMutableBytes { Darwin.read(0, $0.baseAddress! + at, n - at) }
        if got < 0 && errno == EINTR { continue }
        if got <= 0 { break }
        at += got
    }
    return d.prefix(at)
}
let muted = ProcessInfo.processInfo.environment["KIMINAI_MUTE"] != nil
let kind = read(1).first  // 一次只读一个字节，剩下的原样留给 say
if kind == UInt8(ascii: "T") {
    let args = (muted ? ["/bin/cat"] : ["/usr/bin/say", "-v", "Tingting"]).map { (s: String) -> UnsafeMutablePointer<CChar>? in strdup(s) } + [nil]
    execv(args[0]!, args); exit(1)
}
let head = read(4), rate = Double(head.reduce(0) { $0 << 8 | Int($1) })
guard kind == UInt8(ascii: "S"), head.count == 4, (8000...96000).contains(rate) else { exit(kind == nil ? 0 : 1) }

let format = AVAudioFormat(standardFormatWithSampleRate: rate, channels: 1)!
let engine = AVAudioEngine(), node = AVAudioPlayerNode(), q = DispatchQueue(label: "speak")
var waiting: [AVAudioPCMBuffer] = [], held = 0.0, left = 0, playing = false, ended = false
let preroll = 1.5  // 先攒这么多秒再放，宁可晚一点，中途不断
engine.attach(node); engine.connect(node, to: engine.mainMixerNode, format: format)
engine.mainMixerNode.outputVolume = muted ? 0 : 1
do { try engine.start() } catch { exit(2) }
// 拔了耳机就停，不突然外放
let watch = NotificationCenter.default.addObserver(forName: .AVAudioEngineConfigurationChange, object: engine, queue: nil) { _ in exit(0) }
// 桌面版退出了，声音也停
let parent = getppid(), gone = DispatchSource.makeProcessSource(identifier: parent, eventMask: .exit, queue: q)
gone.setEventHandler { exit(0) }; gone.resume()
if parent == 1 { exit(0) }
func put(_ b: AVAudioPCMBuffer) {
    left += 1
    node.scheduleBuffer(b, completionCallbackType: .dataPlayedBack) { _ in q.async {
        left -= 1
        if left == 0 { if ended { exit(0) }; playing = false; node.pause() }  // 没跟上，重新攒一段
    } }
}
func go() { waiting.forEach(put); waiting = []; held = 0; playing = true; node.play() }
Thread.detachNewThread {
    while true {
        let d = read(9600), n = d.count / 2
        if n > 0, let b = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(n)) {
            b.frameLength = AVAudioFrameCount(n)
            d.withUnsafeBytes { p in for i in 0..<n { b.floatChannelData![0][i] = Float(Int16(littleEndian: p.loadUnaligned(fromByteOffset: i * 2, as: Int16.self))) / 32768 } }
            q.async {
                if playing { put(b); return }
                waiting.append(b); held += Double(n) / rate
                if held >= preroll { go() }
            }
        }
        if d.count < 9600 { break }
    }
    q.async { ended = true; if !waiting.isEmpty { go() } else if left == 0 { exit(0) } }
}
RunLoop.main.run()
