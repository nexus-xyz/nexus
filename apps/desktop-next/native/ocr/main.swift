import Foundation
import Vision

struct Word: Encodable {
    let text: String
    let box: [CGFloat]
}

struct Line: Encodable {
    let text: String
    let box: [CGFloat]
    let words: [Word]
    let confidence: Float
}

func box(_ rect: CGRect) -> [CGFloat] {
    [rect.minX, 1 - rect.maxY, rect.maxX, 1 - rect.minY].map { min(1, max(0, $0)) }
}

let request = VNRecognizeTextRequest()
request.recognitionLevel = .accurate
request.usesLanguageCorrection = true
if #available(macOS 13, *) { request.automaticallyDetectsLanguage = true }
let image = FileHandle.standardInput.readDataToEndOfFile()
do {
    try VNImageRequestHandler(data: image).perform([request])
    let encoder = JSONEncoder()
    for result in request.results ?? [] {
        guard let best = result.topCandidates(1).first else { continue }
        let words = try best.string.split(whereSeparator: { $0.isWhitespace }).map { part in
            let rect = try best.boundingBox(for: part.startIndex..<part.endIndex)
            return Word(text: String(part), box: box(rect?.boundingBox ?? result.boundingBox))
        }
        let line = Line(text: best.string, box: box(result.boundingBox), words: words, confidence: best.confidence)
        FileHandle.standardOutput.write(try encoder.encode(line) + Data([10]))
    }
} catch {
    if (error as NSError).domain == NSOSStatusErrorDomain && (error as NSError).code == -6662 { exit(78) }
    exit(1)
}
