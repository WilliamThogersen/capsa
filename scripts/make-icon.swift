import AppKit

let out = CommandLine.arguments[1]
let size: CGFloat = 1024
let image = NSImage(size: NSSize(width: size, height: size))
image.lockFocus()
let tile = NSRect(x: 100, y: 100, width: 824, height: 824)
let shape = NSBezierPath(roundedRect: tile, xRadius: 185, yRadius: 185)
NSGraphicsContext.current?.saveGraphicsState()
let shadow = NSShadow()
shadow.shadowColor = NSColor(white: 0, alpha: 0.22)
shadow.shadowBlurRadius = 24
shadow.shadowOffset = NSSize(width: 0, height: -10)
shadow.set()
NSColor(srgbRed: 0.961, green: 0.953, blue: 0.945, alpha: 1).setFill()
shape.fill()
NSGraphicsContext.current?.restoreGraphicsState()
let wash = NSGradient(starting: NSColor(srgbRed: 0.992, green: 0.988, blue: 0.988, alpha: 1), ending: NSColor(srgbRed: 0.922, green: 0.910, blue: 0.894, alpha: 1))
wash?.draw(in: shape, angle: -90)
NSColor(white: 0, alpha: 0.08).setStroke()
shape.lineWidth = 3
shape.stroke()
let ink = NSColor(srgbRed: 0.110, green: 0.098, blue: 0.090, alpha: 1)
let centre = NSPoint(x: size / 2, y: size / 2)
let ring = NSBezierPath()
ring.appendArc(withCenter: centre, radius: 205, startAngle: 38, endAngle: 322)
ring.lineWidth = 96
ring.lineCapStyle = .round
ink.setStroke()
ring.stroke()
ink.setFill()
NSBezierPath(ovalIn: NSRect(x: centre.x - 62, y: centre.y - 62, width: 124, height: 124)).fill()
image.unlockFocus()
let rep = NSBitmapImageRep(data: image.tiffRepresentation!)!
try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: out))
