import AppKit
import WebKit

@main
@MainActor
final class UpdateOverlay: NSObject, WKScriptMessageHandler, WKNavigationDelegate {
    private let panel: NSPanel
    private let view: WKWebView
    private var handoff = Handoff()
    private var armed: Handoff.Phase?

    static func main() {
        let args = Array(CommandLine.arguments.dropFirst())
        guard args.count == 6, let x = Double(args[2]), let y = Double(args[3]),
              let w = Double(args[4]), let h = Double(args[5]) else { return }
        NSApplication.shared.setActivationPolicy(.accessory)
        let overlay = UpdateOverlay(frame: CGRect(x: x, y: y, width: w, height: h), reduced: args[1] == "true")
        overlay.listen(version: args[0])
        overlay.armDeadline()
        NSApp.run()
    }

    private init(frame: CGRect, reduced: Bool) {
        panel = NSPanel(contentRect: frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        if reduced {
            config.userContentController.addUserScript(WKUserScript(source: "window.reduced = true", injectionTime: .atDocumentStart, forMainFrameOnly: true))
        }
        view = WKWebView(frame: CGRect(origin: .zero, size: frame.size), configuration: config)
        super.init()
        config.userContentController.add(self, name: "update")
        view.navigationDelegate = self
        panel.level = .floating
        panel.collectionBehavior = [.fullScreenAuxiliary, .ignoresCycle]
        panel.hidesOnDeactivate = false
        NSEvent.addLocalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown, .otherMouseDown]) { [weak self] event in
            guard let self, event.window === self.panel else { return event }
            self.apply(self.handoff.end())
            return nil
        }
        // Non-opaque, so the new window under it isn't occluded and keeps drawing frames.
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.contentView = view
        view.wantsLayer = true
        view.layer?.cornerRadius = 12
        view.layer?.masksToBounds = true
        // underPageBackgroundColor alone leaves opaque white behind the stars.
        view.setValue(false, forKey: "drawsBackground")
        guard let folder = Bundle.main.resourceURL else { exit(0) }
        let page = folder.appendingPathComponent("index.html")
        view.loadFileURL(page, allowingReadAccessTo: folder)
    }

    private func listen(version: String) {
        guard let id = Bundle.main.bundleIdentifier else { exit(0) }
        let name = Notification.Name("\(id).presented")
        DistributedNotificationCenter.default().addObserver(self, selector: #selector(presented), name: name, object: version,
                                                            suspensionBehavior: .deliverImmediately)
        NSWorkspace.shared.notificationCenter.addObserver(self, selector: #selector(activated), name: NSWorkspace.didActivateApplicationNotification, object: nil)
        // A byte means the install was cancelled. EOF means the old process exited.
        Thread {
            var byte: UInt8 = 0
            let stayed = read(STDIN_FILENO, &byte, 1) == 1
            DispatchQueue.main.async { self.apply(stayed ? self.handoff.end() : self.handoff.oldQuit()) }
        }.start()
    }

    private func armDeadline() {
        let phase = handoff.phase
        guard phase != armed, let limit = Handoff.timeout(phase) else { return }
        armed = phase
        DispatchQueue.main.asyncAfter(deadline: .now() + limit) { self.apply(self.handoff.timedOut(phase)) }
    }

    private func apply(_ effect: Handoff.Effect) {
        defer { armDeadline() }
        switch effect {
        case .none:
            break
        case .show:
            panel.alphaValue = 0
            panel.orderFrontRegardless()
            NSAnimationContext.runAnimationGroup { context in
                context.duration = 0.2
                panel.animator().alphaValue = 1
            } completionHandler: {
                DispatchQueue.main.async {
                    guard self.handoff.phase == .covering else { return }
                    try? FileHandle.standardOutput.write(contentsOf: Data([1]))
                }
            }
        case .finish:
            view.evaluateJavaScript("finishUpdate()") { _, error in
                if error != nil { self.apply(self.handoff.end()) }
            }
        case .dismiss:
            guard panel.isVisible else { exit(0) }
            NSAnimationContext.runAnimationGroup { context in
                context.duration = 0.15
                panel.animator().alphaValue = 0
            } completionHandler: {
                exit(0)
            }
        case .settleSwitch:
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { self.apply(self.handoff.otherAppActivated(settled: true)) }
        }
    }

    @objc private func presented(_ notification: Notification) {
        apply(handoff.presented())
    }

    @objc private func activated(_ notification: Notification) {
        let app = notification.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication
        guard let app, app.processIdentifier != getpid() else { return }
        if let id = app.bundleIdentifier, "\(id).update" == Bundle.main.bundleIdentifier { return }
        apply(handoff.otherAppActivated())
    }

    func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        switch message.body as? String {
        case "ready": apply(handoff.rendered())
        case "done": apply(handoff.end())
        default: break
        }
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        apply(handoff.end())
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        apply(handoff.end())
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        apply(handoff.end())
    }
}
