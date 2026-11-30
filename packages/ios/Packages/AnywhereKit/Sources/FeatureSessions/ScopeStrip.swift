import DesignSystem
import Stores
import SwiftUI

/// What Home's list shows: everything that wants a look, the threads, or one project by its path.
enum Scope: Hashable {
    case all
    case threads
    case project(String)
}

/// The row of tiles under Home's search: All, Threads, a divider, then each project with its pixel icon. It scrolls
/// sideways; the next tile is cut at the edge. Long-pressing a project offers what can be made in it.
@MainActor
struct ScopeStrip<ProjectMenu: View>: View {
    let projects: [HomeList.Section]
    @Binding var scope: Scope
    @Environment(\.projectFace) private var face
    @ViewBuilder let menu: (HomeList.Section) -> ProjectMenu

    var body: some View {
        ScrollView(.horizontal) {
            HStack(alignment: .top, spacing: 10) {
                tile(.icon(.layers), "All", .all)
                tile(.icon(.sessions), "Threads", .threads)
                if !projects.isEmpty {
                    RoundedRectangle(cornerRadius: 1).fill(Palette.text.color.opacity(0.2)).frame(width: 1, height: 32).padding(.top, 12)
                }
                ForEach(projects) { section in
                    tile(face(section.name), section.name, .project(section.id))
                        .contextMenu { menu(section) }
                }
            }
            .padding(.horizontal, Space.l)
            .padding(.vertical, 2)
        }
        .scrollIndicators(.never)
        .scrollClipDisabled()
    }

    private func tile(_ face: ProjectFace, _ name: String, _ target: Scope) -> some View {
        Button {
            Haptics.tap()
            scope = target
        } label: {
            ProjectTile(face, name: name, selected: scope == target)
        }
        .buttonStyle(.plain)
    }
}
