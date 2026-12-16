import AppKit
import Foundation

/// libghostty-backed terminal host. All Ghostty integration lives in
/// Terminal/ — nothing outside this folder imports Ghostty.
@MainActor
final class GhosttyTerminalHost {
    private(set) var surfaceView: GhosttySurfaceView?

    var view: NSView? { surfaceView }

    /// The session this host presents; forwarded to the surface so
    /// app-level events (bell, progress) can be attributed.
    var sessionID: Session.ID? {
        didSet { surfaceView?.sessionID = sessionID }
    }

    var onEvent: ((Session.ID, SurfaceEvent) -> Void)?

    var onChildExited: (() -> Void)?

    func attach(to spec: ProcessSpec) {
        // If a surface already exists for this spec, keep it — switching
        // sessions must not rebuild terminals.
        if let surfaceView, surfaceView.hasProcessExited() == false {
            return
        }
        close()

        let view = GhosttySurfaceView(spec: spec)
        view.sessionID = sessionID
        view.onEvent = { [weak self] id, event in
            self?.onEvent?(id, event)
        }
        view.onChildExited = { [weak self] in
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    self?.onChildExited?()
                }
            }
        }
        surfaceView = view
    }

    func focus() {
        guard let surfaceView else { return }
        surfaceView.window?.makeFirstResponder(surfaceView)
    }

    /// Gives up the keyboard if the terminal has it.
    func unfocus() {
        guard let surfaceView, let window = surfaceView.window, window.firstResponder === surfaceView else { return }
        window.makeFirstResponder(nil)
    }

    /// Pastes `text` into the terminal without submitting it. False if
    /// there is no terminal to paste into.
    @discardableResult
    func sendText(_ text: String) -> Bool {
        surfaceView?.sendText(text) ?? false
    }

    /// Destroys the terminal surface (terminating its process). Metadata is
    /// unaffected.
    func close() {
        surfaceView?.onChildExited = nil
        surfaceView?.onEvent = nil
        surfaceView?.removeFromSuperview()
        surfaceView?.destroy()
        surfaceView = nil
    }
}
