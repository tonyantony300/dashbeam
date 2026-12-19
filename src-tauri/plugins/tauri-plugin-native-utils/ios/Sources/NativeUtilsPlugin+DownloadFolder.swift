import Foundation
import Tauri

// Where received files are saved, and keeping access to it across launches.

extension NativeUtilsPlugin {
  static let downloadFolderBookmarkKey = "nativeUtils.downloadFolderBookmark"

  @objc func select_download_folder(_ invoke: Invoke) {
    Task { @MainActor in
      guard let parentVC = self.manager.viewController else {
        return invoke.reject("Unable to get parent view controller")
      }

      let session = FilePickingSession(contentTypes: [.folder]) { urls in
        self.pickingSession = nil
        // Like Android, a cancelled picker resolves with nothing.
        guard let url = urls?.first else { return invoke.resolve() }

        do {
          try self.setDownloadFolder(url)
          invoke.resolve(DownloadFolderSelectionResponse(uri: url.absoluteString, path: url.path))
        } catch {
          invoke.reject(error.localizedDescription)
        }
      }
      self.pickingSession = session
      session.start(on: parentVC)
    }
  }

  /// The folder picked with `select_download_folder` that this process holds
  /// access to, or nothing when there is none and receives use the default.
  /// The frontend reads this on launch instead of keeping its own copy, as
  /// the path can change between launches (e.g. the app's container moves
  /// on update) while the bookmark still resolves.
  @objc func get_download_folder(_ invoke: Invoke) {
    Task { @MainActor in
      guard let url = self.accessedDownloadFolder else { return invoke.resolve() }
      invoke.resolve(DownloadFolderSelectionResponse(uri: url.absoluteString, path: url.path))
    }
  }

  @MainActor
  func setDownloadFolder(_ url: URL) throws {
    guard url.startAccessingSecurityScopedResource() else {
      throw CocoaError(.fileReadNoPermission)
    }
    let bookmark = try url.bookmarkData()

    accessedDownloadFolder?.stopAccessingSecurityScopedResource()
    accessedDownloadFolder = url
    UserDefaults.standard.set(bookmark, forKey: Self.downloadFolderBookmarkKey)
  }

  /// Picker access ends with the process; the bookmark saved by
  /// `select_download_folder` restores it on the next launch.
  func restoreDownloadFolderAccess() {
    let defaults = UserDefaults.standard
    guard let bookmark = defaults.data(forKey: Self.downloadFolderBookmarkKey) else { return }

    var isStale = false
    guard let url = try? URL(resolvingBookmarkData: bookmark, bookmarkDataIsStale: &isStale),
      url.startAccessingSecurityScopedResource()
    else {
      NSLog("native-utils: download folder bookmark no longer resolves")
      return
    }
    if isStale, let refreshed = try? url.bookmarkData() {
      defaults.set(refreshed, forKey: Self.downloadFolderBookmarkKey)
    }
    accessedDownloadFolder = url
  }
}

// Keeps this file in the app: see keep_swift_extensions in ../../src/mobile.rs.
@_cdecl("native_utils_link_download_folder")
public func nativeUtilsLinkDownloadFolder() {}
