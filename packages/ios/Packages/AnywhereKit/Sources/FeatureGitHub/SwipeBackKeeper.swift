#if os(iOS)
    import SwiftUI
    import UIKit

    /// Keeps edge-swipe Back working on a screen that hides the system bar: UIKit turns the gesture off with the bar.
    struct SwipeBackKeeper: UIViewControllerRepresentable {
        func makeUIViewController(context: Context) -> Keeper { Keeper() }

        func updateUIViewController(_ controller: Keeper, context: Context) {}

        final class Keeper: UIViewController, UIGestureRecognizerDelegate {
            private weak var stack: UINavigationController?
            private weak var original: UIGestureRecognizerDelegate?

            override func viewWillAppear(_ animated: Bool) {
                super.viewWillAppear(animated)
                guard let stack = navigationController, let gesture = stack.interactivePopGestureRecognizer else { return }
                self.stack = stack
                if gesture.delegate !== self { original = gesture.delegate }
                gesture.delegate = self
            }

            override func viewDidDisappear(_ animated: Bool) {
                super.viewDidDisappear(animated)
                if let gesture = stack?.interactivePopGestureRecognizer, gesture.delegate === self { gesture.delegate = original }
            }

            func gestureRecognizerShouldBegin(_ gestureRecognizer: UIGestureRecognizer) -> Bool {
                (stack?.viewControllers.count ?? 0) > 1
            }
        }
    }
#endif
