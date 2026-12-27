// Standalone artwork. Render only into the distribution staging directory.
import AppKit

let folder = URL(fileURLWithPath: CommandLine.arguments[1],isDirectory:true)
func color(_ n:Int, _ alpha:CGFloat=1)->NSColor {
    .init(srgbRed:CGFloat(n>>16)/255,green:CGFloat((n>>8)&255)/255,blue:CGFloat(n&255)/255,alpha:alpha)
}
func circle(_ x:CGFloat,_ y:CGFloat,_ r:CGFloat, _ c:NSColor) {
    c.setFill()
    NSBezierPath(ovalIn:NSRect(x:x-r,y:y-r,width:2*r,height:2*r)).fill()
}
func star(_ x:CGFloat,_ y:CGFloat,_ r:CGFloat,_ c:NSColor) {
    let p=NSBezierPath()
    p.move(to:.init(x:x,y:y+r))
    for i in 0..<4 {
        let a=CGFloat(i)*CGFloat.pi/2
        p.curve(to:.init(x:x+cos(a)*r,y:y-sin(a)*r),
            controlPoint1:.init(x:x+sin(a)*r*0.28,y:y+cos(a)*r*0.28),
            controlPoint2:.init(x:x+cos(a)*r*0.28,y:y-sin(a)*r*0.28))
    }
    p.close(); c.setFill();p.fill()
}
func picture(_ name:String,_ orange:Bool,_ state:String,_ size:Int=512) throws {
    let rep=NSBitmapImageRep(bitmapDataPlanes:nil,pixelsWide:size,pixelsHigh:size,bitsPerSample:8,samplesPerPixel:4,hasAlpha:true,isPlanar:false,colorSpaceName:.deviceRGB,bytesPerRow:0,bitsPerPixel:0)!
    let gc=NSGraphicsContext(bitmapImageRep:rep)!
    NSGraphicsContext.current=gc
    let s=CGFloat(size)/512
    gc.cgContext.scaleBy(x:s,y:s)
    let base=color(orange ? 0xF6794C:0x6263DB), light=color(orange ? 0xFFD592:0xA0D6FA)
    if state=="back" {
        for i in 0..<7 {
            let a=CGFloat(i)*0.55
            star(275+cos(a)*205,255+sin(a)*185,CGFloat(i%3+1)*10,base.withAlphaComponent(0.4))
        }
    }
    let body=NSBezierPath(roundedRect:.init(x:69,y:76,width:374,height:348),xRadius:170,yRadius:163)
    NSGradient(starting:light,ending:base)!.draw(in:body,angle:-67)
    NSColor.white.withAlphaComponent(0.45).setStroke();body.lineWidth=4;body.stroke()
    let ink=color(orange ? 0x492837:0x272852)
    let sleep=state=="sleeping", happy=state=="done", busy=state=="working" || state=="busy"
    let shift:CGFloat = state=="ask" ? 15:(busy ? -12:0)
    for x:CGFloat in [194,318] {
        let p=NSBezierPath()
        if sleep || happy {
            p.move(to:.init(x:x-17,y:251))
            p.curve(to:.init(x:x+17,y:251),controlPoint1:.init(x:x-6,y:happy ? 268:233),controlPoint2:.init(x:x+6,y:happy ? 268:233))
            ink.setStroke();p.lineWidth=11;p.lineCapStyle = .round;p.stroke()
        } else {
            ink.setFill()
            NSBezierPath(roundedRect:.init(x:x+shift-13,y:busy ? 228:238,width:26,height:43),xRadius:13,yRadius:13).fill()
            circle(x+shift-3,busy ? 258:268,4,.white)
        }
        circle(x+(x<255 ? -30:30),208,15,color(0xFFC3C7,0.7))
    }
    let p=NSBezierPath()
    p.move(to:.init(x:239+shift,y:214))
    p.curve(to:.init(x:273+shift,y:214),controlPoint1:.init(x:246+shift,y:198),controlPoint2:.init(x:266+shift,y:198))
    ink.setStroke();p.lineWidth=8;p.lineCapStyle = .round;p.stroke()
    if state=="ask" || sleep {
        let t=sleep ? "z" : "?"
        (t as NSString).draw(at:.init(x:371,y:344),withAttributes:[.font:NSFont.systemFont(ofSize:90,weight:.bold),.foregroundColor:base])
    } else {
        star(397,397,happy ? 78:58,color(orange ? 0x807BFF:0xFFB55B))
        star(340,450,24,base)
    }
    gc.flushGraphics()
    NSGraphicsContext.current=nil
    try rep.representation(using:.png,properties:[:])!.write(to:folder.appendingPathComponent(name))
}
for name in ["working","sleeping","idle","busy","done","received","ask","back"] {
    try picture("public-"+name+".png",false,name)
    try picture("public-claude-"+name+".png",true,name)
}
