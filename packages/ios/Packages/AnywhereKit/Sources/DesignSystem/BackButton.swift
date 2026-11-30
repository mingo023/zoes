import SwiftUI

/// The round Back button at a pushed screen's leading edge.
@MainActor
public struct BackButton: View {
    @Environment(\.dismiss) private var dismiss

    public init() {}

    public var body: some View {
        CircleButton(.chevronLeft, label: "Back") { dismiss() }
    }
}
