import AppShell
import CodeView
import DesignSystem
import FeatureChat
import FeatureFiles
import FeatureGit
import FeatureGitHub
import FeaturePairing
import FeatureSessions
import FeatureSettings
import FeatureTerminal
import LiveActivityUI
import MarkdownView
import Stores

/// Every feature's gallery scenes, for the macOS PNG renderer and the app's debug `-scene` launch.
@MainActor
public enum GalleryIndex {
    public static var scenes: [GalleryScene] {
        AppShellGallery.scenes + PairingGallery.scenes + SettingsGallery.scenes + NotificationsGallery.scenes + SessionsGallery.scenes
            + NewSessionGallery.scenes + AutomationsGallery.scenes
            + ChatGallery.scenes + TerminalGallery.scenes + GitGallery.scenes + GitHubGallery.scenes + FilesGallery.scenes
            + MarkdownGallery.scenes + CodeGallery.scenes + LiveActivityGallery.scenes + DesignSystemGallery.scenes
    }

    /// Paired Macs with sample sessions and no live connection, to click through the app without a Mac.
    public static func demoApp() -> AppModel { SettingsGallery.sampleApp() }
}
