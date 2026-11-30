import SwiftUI

/// A full-width action that shows its own progress, as Pair does (1.8): its title on ink; Waiting, the working grid on
/// slightly faded ink; Done, a seal and the outcome on a bordered surface; Failed, the retry title back on ink.
@MainActor
public struct ProgressButton: View {
    public enum Phase: Hashable, Sendable {
        case ready(String)
        case waiting
        case done(String)
        case failed(String)
    }

    let phase: Phase
    let action: () -> Void
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    public init(_ phase: Phase, action: @escaping () -> Void) {
        self.phase = phase
        self.action = action
    }

    public var body: some View {
        Button(action: action) {
            switch phase {
            case .ready(let title), .failed(let title):
                Text(title)
            case .waiting:
                GradientSpinner(size: 14).accessibilityLabel("Working")
            case .done(let title):
                HStack(spacing: Space.s) {
                    Seal(size: 18)
                    Text(title)
                }
            }
        }
        .buttonStyle(.action(Self.kind(phase), fullWidth: true))
        .opacity(phase == .waiting ? 0.85 : 1)
        .allowsHitTesting(Self.taps(phase))
        .animation(reduceMotion ? nil : .snappy, value: phase)
    }

    nonisolated static func kind(_ phase: Phase) -> ActionButtonStyle.Kind {
        if case .done = phase { return .secondary }
        return .primary
    }

    /// Waiting and Done have nothing to tap.
    nonisolated static func taps(_ phase: Phase) -> Bool {
        switch phase {
        case .ready, .failed: true
        case .waiting, .done: false
        }
    }
}
