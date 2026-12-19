import Tauri
import UIKit

struct KeepScreenOnArgs: Decodable {
  let enabled: Bool
}

extension NativeUtilsPlugin {
  /// Stops the screen from dimming and locking while the app is in front,
  /// which would suspend it mid-transfer or mid-pairing.
  @objc func set_keep_screen_on(_ invoke: Invoke) {
    let args: KeepScreenOnArgs
    do {
      args = try invoke.parseArgs(KeepScreenOnArgs.self)
    } catch {
      invoke.reject(error.localizedDescription)
      return
    }
    Task { @MainActor in
      UIApplication.shared.isIdleTimerDisabled = args.enabled
      invoke.resolve()
    }
  }
}

// Keeps this file in the app: see keep_swift_extensions in ../../src/mobile.rs.
@_cdecl("native_utils_link_keep_screen_on")
public func nativeUtilsLinkKeepScreenOn() {}
