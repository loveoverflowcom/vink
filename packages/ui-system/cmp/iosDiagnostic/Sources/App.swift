import UIKit
import VinkDiagnostics

@main
class AppDelegate: UIResponder, UIApplicationDelegate {}

/// The only scene of the host; `project.yml` names this class in the scene manifest.
class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?
    var session: NativeSession?
    var motionObserver: NSObjectProtocol?

    func scene(_ scene: UIScene, willConnectTo sceneSession: UISceneSession, options connectionOptions: UIScene.ConnectionOptions) {
        guard let windowScene = scene as? UIWindowScene else { return }
        let args = ProcessInfo.processInfo.arguments.filter { $0.hasPrefix("--") }
        let session = NativeSession(args: args)
        self.session = session
        let window = UIWindow(windowScene: windowScene)
        // Holds the launch colour until Compose draws its first frame.
        window.backgroundColor = UIColor(named: "LaunchBackground")
        window.rootViewController = session.controller()
        window.makeKeyAndVisible()
        self.window = window
        motionObserver = NotificationCenter.default.addObserver(forName: UIAccessibility.reduceMotionStatusDidChangeNotification, object: nil, queue: .main) { [weak self, weak scene] _ in
            self?.activity(scene?.activationState == .foregroundActive)
        }
        activity(true)
    }

    func sceneDidDisconnect(_ scene: UIScene) {
        if let motionObserver { NotificationCenter.default.removeObserver(motionObserver) }
        motionObserver = nil
    }

    private func activity(_ active: Bool) {
        session?.setActivity(active: active, reducedMotion: UIAccessibility.isReduceMotionEnabled)
    }
    func sceneDidBecomeActive(_ scene: UIScene) { activity(true) }
    func sceneWillResignActive(_ scene: UIScene) { activity(false) }
}
