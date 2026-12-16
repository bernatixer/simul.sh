import AppKit
import SwiftUI

@MainActor
enum Theme {
    static var background: Color { Color(nsColor: GhosttyRuntime.shared.backgroundColor) }

    /// A touch lighter than the terminal.
    static var sidebar: Color {
        let base = GhosttyRuntime.shared.backgroundColor
        return Color(nsColor: base.blended(withFraction: 0.035, of: .white) ?? base)
    }

    static let divider = Color(nsColor: NSColor.labelColor.withAlphaComponent(0.08))
    static let primaryText = Color(nsColor: .labelColor)
    static let secondaryText = Color(nsColor: .secondaryLabelColor)
    static let warningText = Color(nsColor: .systemOrange)
    static let errorText = Color(nsColor: .systemRed)
}
