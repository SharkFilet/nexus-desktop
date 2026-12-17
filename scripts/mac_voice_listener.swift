import AVFoundation
import Foundation
import Speech

func emit(_ type: String, _ text: String = "") {
    var obj: [String: String] = ["type": type]
    if !text.isEmpty {
        obj["text"] = text
    }
    if let data = try? JSONSerialization.data(withJSONObject: obj),
       let line = String(data: data, encoding: .utf8) {
        print(line)
        fflush(stdout)
    }
}

var mode = "once"
var wakeWord = "nexus"
let args = CommandLine.arguments
var i = 1
while i < args.count {
    if args[i] == "--mode", i + 1 < args.count {
        mode = args[i + 1]
        i += 2
    } else if args[i] == "--wake-word", i + 1 < args.count {
        wakeWord = args[i + 1].lowercased()
        i += 2
    } else if args[i] == "--device", i + 1 < args.count {
        i += 2
    } else {
        i += 1
    }
}

let sem = DispatchSemaphore(value: 0)
var authOk = false
SFSpeechRecognizer.requestAuthorization { status in
    authOk = (status == .authorized)
    sem.signal()
}
sem.wait()

if !authOk {
    emit("error", "macOS Speech Recognition permission not granted (check System Settings > Privacy & Security > Speech Recognition).")
    exit(1)
}

guard let recognizer = SFSpeechRecognizer(), recognizer.isAvailable else {
    emit("error", "Speech recognizer unavailable on this Mac.")
    exit(1)
}

let engine = AVAudioEngine()
let request = SFSpeechAudioBufferRecognitionRequest()
request.shouldReportPartialResults = true
if #available(macOS 13.0, *), recognizer.supportsOnDeviceRecognition {
    request.requiresOnDeviceRecognition = true
}

let inputNode = engine.inputNode
let format = inputNode.outputFormat(forBus: 0)
inputNode.installTap(onBus: 0, bufferSize: 1024, format: format) { buffer, _ in
    request.append(buffer)
}

do {
    engine.prepare()
    try engine.start()
} catch {
    emit("error", "Failed to start audio engine: \(error.localizedDescription)")
    exit(1)
}

emit("ready")
var lastText = ""
var lastChange = Date()
var emitted = false

let task = recognizer.recognitionTask(with: request) { result, error in
    if let res = result {
        let txt = res.bestTranscription.formattedString.trimmingCharacters(in: .whitespacesAndNewlines)
        if txt != lastText {
            lastText = txt
            lastChange = Date()
        }
        if res.isFinal && !txt.isEmpty && !emitted {
            emitted = true
            if mode == "once" {
                emit("transcript", txt)
                exit(0)
            } else if txt.lowercased().contains(wakeWord) {
                let cleaned = txt.replacingOccurrences(of: wakeWord, with: "", options: .caseInsensitive)
                    .trimmingCharacters(in: .whitespacesAndNewlines)
                emit("transcript", cleaned.isEmpty ? wakeWord : cleaned)
                exit(0)
            }
        }
    }
    if let err = error {
        if !emitted {
            emit("error", err.localizedDescription)
        }
        exit(1)
    }
}

Timer.scheduledTimer(withTimeInterval: 0.4, repeats: true) { _ in
    let now = Date()
    if mode == "once" && !lastText.isEmpty && now.timeIntervalSince(lastChange) > 1.6 && !emitted {
        emitted = true
        emit("transcript", lastText)
        engine.stop()
        task.finish()
        exit(0)
    }
    if mode == "once" && now.timeIntervalSince(lastChange) > 14.0 {
        engine.stop()
        task.cancel()
        exit(0)
    }
}

RunLoop.current.run()
