// Build a single launch mark for the Dock, Finder and Android. No character art is used.
import AppKit
let out = URL(fileURLWithPath: CommandLine.arguments[1],isDirectory:true)
let fm = FileManager.default
let palette = [0xA695FC,0x7964E9,0x5844C7]
let mark = """
M 50 74
C 31 74 20.5 65.6 20.5 52.5
C 20.5 48.4 21.6 44.6 23.2 41.3
C 22.9 36.6 23.1 31.9 24.7 27.3
C 25.4 25.2 26.7 24.6 28.8 25.1
C 33.6 26.2 38.1 29.1 41.9 32.2
C 47.2 31.2 52.8 31.2 58.1 32.2
C 61.9 29.1 66.4 26.2 71.2 25.1
C 73.3 24.6 74.6 25.2 75.3 27.3
C 76.9 31.9 77.1 36.6 76.8 41.3
C 78.4 44.6 79.5 48.4 79.5 52.5
C 79.5 65.6 69 74 50 74 Z
M 48.8 39
C 49.1 37.6 50.9 37.6 51.2 39
C 53.0 46.9 55.7 49.5 63.3 51.3
C 64.7 51.6 64.7 53.4 63.3 53.7
C 55.7 55.5 53.0 58.1 51.2 66
C 50.9 67.4 49.1 67.4 48.8 66
C 47.0 58.1 44.3 55.5 36.7 53.7
C 35.3 53.4 35.3 51.6 36.7 51.3
C 44.3 49.5 47.0 46.9 48.8 39 Z
"""
func vector(_ data:String) -> CGPath {
    var parts=data.split(whereSeparator:{$0.isWhitespace}).makeIterator()
    let path=CGMutablePath()
    func point() -> CGPoint { CGPoint(x:Double(parts.next()!)!,y:Double(parts.next()!)!) }
    while let op=parts.next() {
        switch op {
        case "M": path.move(to:point())
        case "C": let a=point(), b=point();path.addCurve(to:point(),control1:a,control2:b)
        case "Z": path.closeSubpath()
        default: fatalError("Unknown command")
        }
    }
    return path
}
let silhouette=vector(mark)
let tile=vector("""
M 50 8.5
C 73 8.5 78.5 8.5 85 15
C 91.5 21.5 91.5 27 91.5 50
C 91.5 73 91.5 78.5 85 85
C 78.5 91.5 73 91.5 50 91.5
C 27 91.5 21.5 91.5 15 85
C 8.5 78.5 8.5 73 8.5 50
C 8.5 27 8.5 21.5 15 15
C 21.5 8.5 27 8.5 50 8.5 Z
""")
let srgb=CGColorSpace(name:CGColorSpace.sRGB)!
func rgb(_ n:Int,_ alpha:CGFloat=1) -> CGColor {
    CGColor(colorSpace:srgb,components:[CGFloat(n>>16)/255,CGFloat((n>>8)&255)/255,CGFloat(n&255)/255,alpha])!
}
func icon(_ size:Int,_ output:String) throws {
    let bitmap=NSBitmapImageRep(bitmapDataPlanes:nil,pixelsWide:size,pixelsHigh:size,bitsPerSample:8,samplesPerPixel:4,hasAlpha:true,isPlanar:false,colorSpaceName:.deviceRGB,bytesPerRow:0,bitsPerPixel:0)!
    let g=NSGraphicsContext(bitmapImageRep:bitmap)!.cgContext
    let unit=CGFloat(size)/100
    g.translateBy(x:0,y:CGFloat(size));g.scaleBy(x:unit,y:-unit)
    func gradient(_ colors:[Int]){
        g.drawLinearGradient(CGGradient(colorsSpace:srgb,colors:colors.map{rgb($0)} as CFArray,locations:nil)!,
          start:CGPoint(x:26,y:7),end:CGPoint(x:72,y:92),options:[.drawsBeforeStartLocation,.drawsAfterEndLocation])
    }
    g.saveGState()
    g.setShadow(offset:CGSize(width:0,height:-unit*0.9),blur:1.7*unit,color:rgb(0x140D34,0.19))
    g.addPath(tile);g.setFillColor(rgb(0x998AEE));g.fillPath()
    g.restoreGState()
    g.addPath(tile);g.clip()
    gradient(palette)
    g.addPath(tile);g.setStrokeColor(rgb(0xFFFFFF,0.38));g.setLineWidth(0.95);g.strokePath()
    g.addPath(silhouette);g.clip(using:.evenOdd)
    gradient([0xFFFFFF,0xF6F4FF])
    g.flush()
    try bitmap.representation(using:.png,properties:[:])!.write(to:out.appendingPathComponent(output))
}
try fm.createDirectory(at:out.appendingPathComponent("AppIcon.iconset"),withIntermediateDirectories:true)
for n in [16,32,128,256,512] {
    try icon(n,"AppIcon.iconset/icon_\(n)x\(n).png")
    try icon(n*2,"AppIcon.iconset/icon_\(n)x\(n)@2x.png")
}
try icon(1024,"Kiminai.png")
let path=mark.replacingOccurrences(of:"\n",with:" ")
let front="""
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="108dp" android:height="108dp"
    android:viewportWidth="108" android:viewportHeight="108">
    <group android:scaleX="0.79" android:scaleY="0.79"
        android:translateX="14.5" android:translateY="14.5">
        <path android:fillColor="#FFFFFF" android:fillType="evenOdd"
            android:pathData="\(path)" />
    </group>
</vector>

"""
let back="""
<shape xmlns:android="http://schemas.android.com/apk/res/android" android:shape="rectangle">
    <gradient android:angle="270" android:startColor="#A695FC"
        android:centerColor="#7964E9" android:endColor="#5844C7" />
</shape>

"""
for (n,s) in [("icon_front",front),("icon_back",back)] {
    try s.write(to:out.appendingPathComponent(n+".xml"),atomically:true,encoding:.utf8)
}
