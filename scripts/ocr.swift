import Foundation
import Vision
import AppKit

// Usage: swift scripts/ocr.swift <image> [<image> ...]
for path in CommandLine.arguments.dropFirst() {
    let url = URL(fileURLWithPath: path)
    guard let image = NSImage(contentsOf: url),
          let tiff = image.tiffRepresentation,
          let rep = NSBitmapImageRep(data: tiff),
          let cg = rep.cgImage else {
        print("!! cannot load \(path)")
        continue
    }
    print("===== \(path) \(cg.width)x\(cg.height) =====")
    let request = VNRecognizeTextRequest()
    request.recognitionLevel = .accurate
    request.recognitionLanguages = ["zh-Hans", "en-US"]
    request.usesLanguageCorrection = true
    let handler = VNImageRequestHandler(cgImage: cg, options: [:])
    do {
        try handler.perform([request])
        let observations = (request.results ?? []).sorted {
            let a = $0.boundingBox, b = $1.boundingBox
            if abs(a.midY - b.midY) > 0.02 { return a.midY > b.midY }
            return a.minX < b.minX
        }
        for obs in observations {
            guard let text = obs.topCandidates(1).first?.string else { continue }
            let b = obs.boundingBox
            let x = Int(b.minX * CGFloat(cg.width))
            let y = Int((1 - b.maxY) * CGFloat(cg.height))
            print(String(format: "[%4d,%4d %4dx%3d] %@", x, y, Int(b.width * CGFloat(cg.width)), Int(b.height * CGFloat(cg.height)), text))
        }
    } catch {
        print("!! OCR error: \(error)")
    }
}
