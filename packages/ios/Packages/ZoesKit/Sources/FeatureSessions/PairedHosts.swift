import Stores
import SwiftUI

extension EnvironmentValues {
    /// Every paired Mac, for what spans them: the Bots list and the count Options shows. Empty where the shell sets none.
    @Entry public var pairedHosts: [HostModel] = []
}
