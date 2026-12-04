import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

private let colorSpace = CGColorSpace(name: CGColorSpace.sRGB)!

private func color(_ hex: UInt32, opacity: CGFloat = 1) -> CGColor {
    CGColor(
        srgbRed: CGFloat((hex >> 16) & 255) / 255,
        green: CGFloat((hex >> 8) & 255) / 255,
        blue: CGFloat(hex & 255) / 255,
        alpha: opacity
    )
}

private func render(size: Int, to url: URL) throws {
    let context = CGContext(
        data: nil, width: size, height: size, bitsPerComponent: 8,
        bytesPerRow: size * 4, space: colorSpace,
        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
    )!
    context.scaleBy(x: CGFloat(size) / 1024, y: CGFloat(size) / 1024)

    let plate = CGRect(x: 100, y: 104, width: 824, height: 824)
    let outline = CGPath(roundedRect: plate, cornerWidth: 188, cornerHeight: 188, transform: nil)

    context.saveGState()
    context.setShadow(offset: CGSize(width: 0, height: -19), blur: 41, color: color(0x002c25, opacity: 0.29))
    context.setFillColor(color(0x005447))
    context.addPath(outline)
    context.fillPath()
    context.restoreGState()

    context.saveGState()
    context.addPath(outline)
    context.clip()
    let fill = CGGradient(
        colorsSpace: colorSpace,
        colors: [color(0x12a490), color(0x087869), color(0x04463f)] as CFArray,
        locations: [0, 0.53, 1]
    )!
    context.drawLinearGradient(
        fill, start: CGPoint(x: 195, y: 950), end: CGPoint(x: 826, y: 100), options: []
    )
    context.restoreGState()

    let edge = CGPath(
        roundedRect: plate.insetBy(dx: 2.5, dy: 2.5),
        cornerWidth: 185.5, cornerHeight: 185.5, transform: nil
    )
    context.setStrokeColor(color(0xffffff, opacity: 0.24))
    context.setLineWidth(5)
    context.addPath(edge)
    context.strokePath()

    // Two arrows share the same proportions as the transfer mark in the app.
    for (y, start, end, direction, tint) in [
        (616.0, 279.0, 745.0, 1.0, UInt32(0xfafffd)),
        (408.0, 745.0, 279.0, -1.0, UInt32(0xc7fae9)),
    ] {
        context.saveGState()
        context.setShadow(offset: CGSize(width: 0, height: -7), blur: 12, color: color(0x003b31, opacity: 0.32))
        context.setStrokeColor(color(tint))
        context.setLineWidth(63)
        context.setLineCap(.round)
        context.setLineJoin(.round)
        context.move(to: CGPoint(x: start, y: y))
        context.addLine(to: CGPoint(x: end, y: y))
        context.move(to: CGPoint(x: end - 104 * direction, y: y + 95))
        context.addLine(to: CGPoint(x: end, y: y))
        context.addLine(to: CGPoint(x: end - 104 * direction, y: y - 95))
        context.strokePath()
        context.restoreGState()
    }

    let destination = CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil)!
    CGImageDestinationAddImage(destination, context.makeImage()!, nil)
    guard CGImageDestinationFinalize(destination) else {
        throw CocoaError(.fileWriteUnknown)
    }
}

guard CommandLine.arguments.count == 2 else {
    FileHandle.standardError.write(Data("Usage: swift scripts/render-macos-icon.swift <output.iconset>\n".utf8))
    exit(2)
}
let output = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
try FileManager.default.createDirectory(at: output, withIntermediateDirectories: true)
for size in [16, 32, 128, 256, 512] {
    try render(size: size, to: output.appendingPathComponent("icon_\(size)x\(size).png"))
    try render(size: size * 2, to: output.appendingPathComponent("icon_\(size)x\(size)@2x.png"))
}
