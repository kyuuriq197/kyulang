import CoreGraphics
import Foundation

/// Swift wrapper around the C ABI exported by the Rust `kyulang` static library.
final class KyuEngine {
    private let handle: OpaquePointer
    private var buffer: [UInt8] = []
    private var lastSequence: UInt64 = 0

    init?() {
        guard let created = kyu_app_new() else { return nil }
        handle = created
    }

    deinit {
        kyu_app_stop(handle)
        kyu_app_free(handle)
    }

    /// Run kyu source on the Rust VM thread. Returns 0 on success.
    @discardableResult
    func start(source: String) -> Int32 {
        let bytes = Array(source.utf8)
        return bytes.withUnsafeBufferPointer { pointer in
            kyu_app_start(handle, pointer.baseAddress, pointer.count)
        }
    }

    /// Ask the script to finish and wait for the VM thread to exit.
    func stop() {
        kyu_app_stop(handle)
    }

    /// `KYU_STATUS_*`: 0 idle, 1 running, 2 finished, 3 error.
    var status: Int32 {
        kyu_app_status(handle)
    }

    var lastError: String? {
        let needed = kyu_app_last_error(handle, nil, 0)
        guard needed > 0 else { return nil }
        var bytes = [UInt8](repeating: 0, count: needed)
        let written = bytes.withUnsafeMutableBufferPointer { pointer in
            kyu_app_last_error(handle, pointer.baseAddress, pointer.count)
        }
        guard written > 0 else { return nil }
        return String(decoding: bytes.prefix(written), as: UTF8.self)
    }

    /// Press or release a kyu key code (see `KyuKey`).
    func setKey(_ code: Int32, down: Bool) {
        kyu_app_key(handle, code, down ? 1 : 0)
    }

    /// Returns the newest frame as a `CGImage` when a new frame was published
    /// since the previous call, otherwise `nil`.
    func pollFrame() -> CGImage? {
        var width: UInt32 = 0
        var height: UInt32 = 0
        var sequence: UInt64 = 0

        if buffer.isEmpty {
            // Probe the required size first.
            let probe = kyu_app_copy_frame(handle, nil, 0, &width, &height, &sequence, lastSequence)
            guard probe == -1, width > 0, height > 0 else { return nil }
            buffer = [UInt8](repeating: 0, count: Int(width) * Int(height) * 4)
        }

        var result = buffer.withUnsafeMutableBufferPointer { pointer in
            kyu_app_copy_frame(
                handle,
                pointer.baseAddress,
                pointer.count,
                &width,
                &height,
                &sequence,
                lastSequence
            )
        }

        if result == -1 {
            // The surface grew (or was opened after the first probe): resize and retry.
            guard width > 0, height > 0 else { return nil }
            buffer = [UInt8](repeating: 0, count: Int(width) * Int(height) * 4)
            result = buffer.withUnsafeMutableBufferPointer { pointer in
                kyu_app_copy_frame(
                    handle,
                    pointer.baseAddress,
                    pointer.count,
                    &width,
                    &height,
                    &sequence,
                    lastSequence
                )
            }
        }
        guard result == 1, width > 0, height > 0 else { return nil }

        lastSequence = sequence
        let data = Data(buffer)
        guard let provider = CGDataProvider(data: data as CFData) else { return nil }
        return CGImage(
            width: Int(width),
            height: Int(height),
            bitsPerComponent: 8,
            bitsPerPixel: 32,
            bytesPerRow: Int(width) * 4,
            space: CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue),
            provider: provider,
            decode: nil,
            shouldInterpolate: false,
            intent: .defaultIntent
        )
    }
}
