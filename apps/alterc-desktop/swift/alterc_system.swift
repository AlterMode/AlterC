// SPDX-License-Identifier: AGPL-3.0-or-later
// alterc-system — permission status and 16 kHz mono WAV recorder for AlterC.
//
// Usage:
//   alterc-system status
//   alterc-system request-microphone
//   alterc-system record [--max-seconds 15] [--out /path/result.json] [--wav /tmp/out.wav] [--levels]
//
// `record` captures from the default microphone into a 16 kHz mono PCM16 WAV
// for the Rust TinyASR worker. Recognition runs only in the local TinyASR
// worker; the helper itself does no speech recognition.

import AVFoundation
import ApplicationServices
import CoreGraphics
import Foundation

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
    let result: [String: Any] = [
        "screen_capture": CGPreflightScreenCaptureAccess(),
        "accessibility": AXIsProcessTrusted(),
        "microphone": micStatus,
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

func requestMicrophoneAuthorization() -> Int {
    if AVCaptureDevice.authorizationStatus(for: .audio) == .notDetermined {
        let sem = DispatchSemaphore(value: 0)
        AVCaptureDevice.requestAccess(for: .audio) { _ in sem.signal() }
        _ = sem.wait(timeout: .now() + 60)
    }
    return AVCaptureDevice.authorizationStatus(for: .audio).rawValue
}

// Record speech to a 16 kHz mono PCM WAV file for the local TinyASR worker.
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
} else if args.first == "request-microphone" || args.first == "--request-microphone" {
    print(jsonString(["microphone": requestMicrophoneAuthorization()]))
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
    print("usage: alterc-system status | request-microphone | record [--max-seconds 15] [--out file] [--wav file] [--levels]")
}
