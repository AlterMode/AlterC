// SPDX-License-Identifier: AGPL-3.0-or-later
// alterc-system — permission status and on-device Apple Speech helper for AlterC.
//
// Usage:
//   alterc-system status
//   alterc-system listen [--locale auto|fa-IR|en-US] [--max-seconds 15] [--out /path/result.json]
//
// `listen` records from the default microphone, recognizes speech with
// SFSpeechRecognizer, finishes after about a second of silence (or the max
// duration), and writes a JSON object to --out (and stdout).

import AVFoundation
import ApplicationServices
import CoreGraphics
import Foundation
import Speech

func jsonString(_ object: [String: Any]) -> String {
    guard let data = try? JSONSerialization.data(withJSONObject: object, options: []),
          let text = String(data: data, encoding: .utf8) else {
        return "{\"error\":\"json encoding failed\"}"
    }
    return text
}

func writeOutput(_ object: [String: Any], outPath: String?) {
    let text = jsonString(object)
    if let outPath, !outPath.isEmpty {
        do {
            try text.write(toFile: outPath, atomically: true, encoding: .utf8)
        } catch {
            FileHandle.standardError.write(Data("alterc-system: could not write \(outPath): \(error)\n".utf8))
        }
    }
    print(text)
    fflush(stdout)
}

/// Optional live input level meter. With `--levels`, writes one
/// `LV <0..1>` line to stderr roughly every 33 ms without touching the
/// final JSON written to stdout or --out.
final class LevelMeter {
    private let enabled: Bool
    private let lock = NSLock()
    private var sumSquares = 0.0
    private var frames = 0
    private var timer: DispatchSourceTimer?

    init(enabled: Bool) {
        self.enabled = enabled
    }

    func add(_ buffer: AVAudioPCMBuffer) {
        guard enabled, let channel = buffer.floatChannelData?[0] else { return }
        let count = Int(buffer.frameLength)
        if count == 0 { return }
        var sum = 0.0
        for i in 0..<count {
            let sample = Double(channel[i])
            sum += sample * sample
        }
        lock.lock()
        sumSquares += sum
        frames += count
        lock.unlock()
    }

    func start() {
        guard enabled else { return }
        let source = DispatchSource.makeTimerSource(queue: DispatchQueue.global(qos: .utility))
        source.schedule(deadline: .now() + .milliseconds(33), repeating: .milliseconds(33))
        source.setEventHandler { [weak self] in
            self?.emit()
        }
        source.resume()
        timer = source
    }

    func stop() {
        timer?.cancel()
        timer = nil
    }

    private func emit() {
        lock.lock()
        let rms = frames > 0 ? sqrt(sumSquares / Double(frames)) : 0.0
        sumSquares = 0.0
        frames = 0
        lock.unlock()
        // Speech RMS sits around 0.02–0.15; 0.083 maps to full scale.
        let level = min(1.0, max(0.0, rms * 12.0))
        let line = String(format: "LV %.3f\n", level)
        FileHandle.standardError.write(Data(line.utf8))
    }
}

func statusCommand() {
    let micStatus = AVCaptureDevice.authorizationStatus(for: .audio).rawValue
    let speechStatus = SFSpeechRecognizer.authorizationStatus().rawValue
    let supported = SFSpeechRecognizer.supportedLocales()
    let hasFa = supported.contains { $0.identifier.lowercased().hasPrefix("fa") }
    let hasEn = supported.contains { $0.identifier.lowercased() == "en-us" }
    let fa = hasFa ? SFSpeechRecognizer(locale: Locale(identifier: "fa-IR")) : nil
    let en = hasEn ? SFSpeechRecognizer(locale: Locale(identifier: "en-US")) : nil
    let result: [String: Any] = [
        "screen_capture": CGPreflightScreenCaptureAccess(),
        "accessibility": AXIsProcessTrusted(),
        "microphone": micStatus,
        "speech": speechStatus,
        "apple_fa": hasFa,
        "apple_en": hasEn,
        "on_device_fa": fa?.supportsOnDeviceRecognition ?? false,
        "on_device_en": en?.supportsOnDeviceRecognition ?? false,
        "system_locale": Locale.current.identifier
    ]
    print(jsonString(result))
}

func requestMicrophone() -> Bool {
    if AVCaptureDevice.authorizationStatus(for: .audio) == .authorized { return true }
    let sem = DispatchSemaphore(value: 0)
    var granted = false
    AVCaptureDevice.requestAccess(for: .audio) { ok in
        granted = ok
        sem.signal()
    }
    _ = sem.wait(timeout: .now() + 60)
    return granted
}

func requestSpeech() -> Bool {
    let current = SFSpeechRecognizer.authorizationStatus()
    if current == .authorized { return true }
    if current == .denied || current == .restricted { return false }
    let sem = DispatchSemaphore(value: 0)
    var granted = false
    SFSpeechRecognizer.requestAuthorization { status in
        granted = status == .authorized
        sem.signal()
    }
    _ = sem.wait(timeout: .now() + 60)
    return granted
}

func resolvedLocale(_ requested: String) -> String {
    if requested.isEmpty || requested == "auto" {
        return Locale.current.identifier
    }
    if requested == "fa" { return "fa-IR" }
    if requested == "en" { return "en-US" }
    return requested
}

func listenCommand(locale rawLocale: String, maxSeconds: Double, outPath: String?, levels: Bool = false) {
    let localeId = resolvedLocale(rawLocale)
    guard let recognizer = SFSpeechRecognizer(locale: Locale(identifier: localeId)) else {
        writeOutput(["error": "Speech recognition is not available for locale \(localeId)."], outPath: outPath)
        return
    }
    if !recognizer.isAvailable {
        writeOutput(["error": "Speech recognizer is not available right now. Check microphone/speech permissions and network settings."], outPath: outPath)
        return
    }
    guard requestMicrophone() else {
        writeOutput(["error": "Microphone permission is missing. Grant it to AlterC in System Settings → Privacy & Security → Microphone."], outPath: outPath)
        return
    }
    guard requestSpeech() else {
        writeOutput(["error": "Speech Recognition permission is missing. Grant it to AlterC in System Settings → Privacy & Security → Speech Recognition."], outPath: outPath)
        return
    }

    let engine = AVAudioEngine()
    let input = engine.inputNode
    let format = input.outputFormat(forBus: 0)
    if format.channelCount == 0 {
        writeOutput(["error": "No microphone input channel is available."], outPath: outPath)
        return
    }

    let request = SFSpeechAudioBufferRecognitionRequest()
    request.shouldReportPartialResults = true
    request.taskHint = .dictation
    let onDevice = recognizer.supportsOnDeviceRecognition
    request.requiresOnDeviceRecognition = onDevice
    if #available(macOS 13.0, *) {
        request.addsPunctuation = true
    }

    let lock = NSLock()
    var latestText = ""
    var finalText = ""
    var recognitionError: String?
    var speechStarted = false
    var lastSpeechAt = Date()
    var cancelled = false

    func textNow() -> String {
        lock.lock()
        defer { lock.unlock() }
        return finalText.isEmpty ? latestText : finalText
    }

    let task = recognizer.recognitionTask(with: request) { result, error in
        lock.lock()
        if let result {
            let text = result.bestTranscription.formattedString
            latestText = text
            if result.isFinal {
                finalText = text
            }
        }
        if let error {
            let ns = error as NSError
            // 1110 = no speech detected; handled by the silence guard too.
            if ns.code != 1110 {
                recognitionError = error.localizedDescription
            }
        }
        lock.unlock()
    }

    let silenceSeconds = 1.15
    let maxDuration = max(3.0, min(maxSeconds, 30.0))
    let levelMeter = LevelMeter(enabled: levels)

    input.installTap(onBus: 0, bufferSize: 1024, format: format) { buffer, _ in
        request.append(buffer)
        levelMeter.add(buffer)
        guard let channel = buffer.floatChannelData?[0] else { return }
        let frames = Int(buffer.frameLength)
        if frames == 0 { return }
        var sum: Float = 0
        for i in 0..<frames { sum += channel[i] * channel[i] }
        let rms = sqrt(sum / Float(frames))
        lock.lock()
        if rms > 0.008 {
            if !speechStarted || Date().timeIntervalSince(lastSpeechAt) > 0.8 {
                speechStarted = true
            }
            lastSpeechAt = Date()
        }
        lock.unlock()
    }

    do {
        engine.prepare()
        try engine.start()
    } catch {
        input.removeTap(onBus: 0)
        writeOutput(["error": "Could not start microphone: \(error.localizedDescription)"], outPath: outPath)
        return
    }
    levelMeter.start()

    let signals = [SIGINT, SIGTERM].map { sig -> DispatchSourceSignal in
        let source = DispatchSource.makeSignalSource(signal: sig, queue: .main)
        source.setEventHandler {
            lock.lock()
            cancelled = true
            lock.unlock()
        }
        source.resume()
        return source
    }
    signal(SIGINT, SIG_IGN)
    signal(SIGTERM, SIG_IGN)

    let startedAt = Date()
    var timeoutMessage: String?
    while true {
        RunLoop.current.run(until: Date().addingTimeInterval(0.05))
        lock.lock()
        let stopped = cancelled
        let hasError = recognitionError
        let hasWords = !(finalText.isEmpty && latestText.isEmpty)
        let spoken = speechStarted
        let silenceFor = Date().timeIntervalSince(lastSpeechAt)
        lock.unlock()

        if stopped { break }
        if let hasError {
            timeoutMessage = hasError
            break
        }
        let elapsed = Date().timeIntervalSince(startedAt)
        if elapsed >= maxDuration {
            if !hasWords { timeoutMessage = "No speech detected before the time limit." }
            break
        }
        if let current = textNow().nilIfEmpty, hasWords, spoken, silenceFor >= silenceSeconds {
            // Keep the final partial text; give the recognizer one more short tick in case a final arrives.
            _ = current
            break
        }
        if !spoken, elapsed >= 6.0 {
            timeoutMessage = "No speech was detected."
            break
        }
    }

    // Give the recognizer a brief moment to settle on the last words.
    if timeoutMessage == nil {
        RunLoop.current.run(until: Date().addingTimeInterval(0.25))
    }

    input.removeTap(onBus: 0)
    engine.stop()
    levelMeter.stop()
    request.endAudio()
    RunLoop.current.run(until: Date().addingTimeInterval(0.15))
    task.cancel()
    _ = signals // keep signal sources alive until here

    let text = textNow().trimmingCharacters(in: .whitespacesAndNewlines)
    var payload: [String: Any] = [
        "text": text,
        "locale": localeId,
        "on_device": onDevice
    ]
    if let timeoutMessage {
        payload["error"] = timeoutMessage
    } else if text.isEmpty {
        payload["error"] = "No speech was recognized."
    }
    writeOutput(payload, outPath: outPath)
}

// Record speech to a 16 kHz mono PCM WAV file for cloud transcription.
// Stops after ~1.15s of silence, 6s with no speech, or maxSeconds.
func recordCommand(maxSeconds: Double, outPath: String?, wavPath: String, levels: Bool = false) {
    guard requestMicrophone() else {
        writeOutput(["error": "Microphone permission is missing. Grant it to AlterC in System Settings → Privacy & Security → Microphone."], outPath: outPath)
        return
    }
    let engine = AVAudioEngine()
    let input = engine.inputNode
    let format = input.outputFormat(forBus: 0)
    if format.channelCount == 0 {
        writeOutput(["error": "No microphone input channel is available."], outPath: outPath)
        return
    }
    let url = URL(fileURLWithPath: wavPath)
    try? FileManager.default.removeItem(at: url)
    let settings: [String: Any] = [
        AVFormatIDKey: kAudioFormatLinearPCM,
        AVSampleRateKey: 16000.0,
        AVNumberOfChannelsKey: 1,
        AVLinearPCMBitDepthKey: 16,
        AVLinearPCMIsFloatKey: false,
        AVLinearPCMIsBigEndianKey: false
    ]
    guard let file = try? AVAudioFile(forWriting: url, settings: settings, commonFormat: .pcmFormatInt16, interleaved: false) else {
        writeOutput(["error": "Could not create recording file at \(wavPath)."], outPath: outPath)
        return
    }

    let lock = NSLock()
    var speechStarted = false
    var lastSpeechAt = Date()
    var cancelled = false
    let silenceSeconds = 1.15
    let maxDuration = max(3.0, min(maxSeconds, 30.0))
    let levelMeter = LevelMeter(enabled: levels)

    input.installTap(onBus: 0, bufferSize: 1024, format: format) { buffer, _ in
        levelMeter.add(buffer)
        guard let channel = buffer.floatChannelData?[0] else { return }
        let frames = Int(buffer.frameLength)
        if frames == 0 { return }
        var sum: Float = 0
        for i in 0..<frames { sum += channel[i] * channel[i] }
        let rms = sqrt(sum / Float(frames))
        lock.lock()
        if rms > 0.008 {
            if !speechStarted || Date().timeIntervalSince(lastSpeechAt) > 0.8 {
                speechStarted = true
            }
            lastSpeechAt = Date()
        }
        lock.unlock()
        // Convert the hardware buffer into the file's 16 kHz format.
        if let converter = AVAudioConverter(from: buffer.format, to: file.processingFormat) {
            let ratio = 16000.0 / buffer.format.sampleRate
            let outFrames = AVAudioFrameCount(Double(buffer.frameLength) * ratio)
            if outFrames > 0, let outBuffer = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: outFrames) {
                var error: NSError?
                let status = converter.convert(to: outBuffer, error: &error) { _, outStatus in
                    outStatus.pointee = .haveData
                    return buffer
                }
                if status != .error, outBuffer.frameLength > 0 {
                    try? file.write(from: outBuffer)
                }
            }
        } else {
            try? file.write(from: buffer)
        }
    }

    do {
        engine.prepare()
        try engine.start()
    } catch {
        input.removeTap(onBus: 0)
        writeOutput(["error": "Could not start microphone: \(error.localizedDescription)"], outPath: outPath)
        return
    }
    levelMeter.start()

    let signals = [SIGINT, SIGTERM].map { sig -> DispatchSourceSignal in
        let source = DispatchSource.makeSignalSource(signal: sig, queue: .main)
        source.setEventHandler {
            lock.lock()
            cancelled = true
            lock.unlock()
        }
        source.resume()
        return source
    }
    signal(SIGINT, SIG_IGN)
    signal(SIGTERM, SIG_IGN)

    let startedAt = Date()
    var message: String?
    while true {
        RunLoop.current.run(until: Date().addingTimeInterval(0.05))
        lock.lock()
        let stopped = cancelled
        let spoken = speechStarted
        let silenceFor = Date().timeIntervalSince(lastSpeechAt)
        lock.unlock()
        if stopped { break }
        let elapsed = Date().timeIntervalSince(startedAt)
        if elapsed >= maxDuration {
            if !spoken { message = "No speech detected before the time limit." }
            break
        }
        if spoken, silenceFor >= silenceSeconds { break }
        if !spoken, elapsed >= 6.0 {
            message = "No speech was detected."
            break
        }
    }

    input.removeTap(onBus: 0)
    engine.stop()
    levelMeter.stop()
    _ = signals
    let seconds = Date().timeIntervalSince(startedAt)
    var payload: [String: Any] = ["wav": wavPath, "seconds": seconds]
    if let message { payload["error"] = message }
    writeOutput(payload, outPath: outPath)
}

extension String {
    var nilIfEmpty: String? {
        isEmpty ? nil : self
    }
}

let args = Array(CommandLine.arguments.dropFirst())
if args.first == "status" || args.first == "--status" {
    statusCommand()
} else if args.first == "listen" || args.first == "--listen" {
    var locale = "auto"
    var maxSeconds = 15.0
    var outPath: String? = nil
    var levels = false
    var index = 1
    while index < args.count {
        switch args[index] {
        case "--locale":
            if index + 1 < args.count { locale = args[index + 1]; index += 1 }
        case "--max-seconds":
            if index + 1 < args.count, let value = Double(args[index + 1]) { maxSeconds = value; index += 1 }
        case "--out":
            if index + 1 < args.count { outPath = args[index + 1]; index += 1 }
        case "--levels":
            levels = true
        default:
            break
        }
        index += 1
    }
    listenCommand(locale: locale, maxSeconds: maxSeconds, outPath: outPath, levels: levels)
} else if args.first == "record" || args.first == "--record" {
    var maxSeconds = 15.0
    var outPath: String? = nil
    var wavPath = "/tmp/alterc-voice.wav"
    var levels = false
    var index = 1
    while index < args.count {
        switch args[index] {
        case "--max-seconds":
            if index + 1 < args.count, let value = Double(args[index + 1]) { maxSeconds = value; index += 1 }
        case "--out":
            if index + 1 < args.count { outPath = args[index + 1]; index += 1 }
        case "--wav":
            if index + 1 < args.count { wavPath = args[index + 1]; index += 1 }
        case "--levels":
            levels = true
        default:
            break
        }
        index += 1
    }
    recordCommand(maxSeconds: maxSeconds, outPath: outPath, wavPath: wavPath, levels: levels)
} else {
    print("usage: alterc-system status | listen [--locale auto|fa-IR|en-US] [--max-seconds 15] [--out file] [--levels] | record [--max-seconds 15] [--out file] [--wav file] [--levels]")
}
