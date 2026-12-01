import UIKit

@main
final class App: UIResponder, UIApplicationDelegate {
    func application(_ application: UIApplication, configurationForConnecting session: UISceneSession,
                     options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        let configuration = UISceneConfiguration(name: "ReadMD", sessionRole: session.role)
        configuration.delegateClass = ReaderScene.self
        return configuration
    }
}

final class ReaderScene: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?
    private let reader = Reader()

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions) {
        guard let scene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: scene)
        window.rootViewController = reader
        self.window = window
        window.makeKeyAndVisible()
        reader.receive(options.urlContexts.map(\.url))
    }

    func scene(_ scene: UIScene, openURLContexts contexts: Set<UIOpenURLContext>) {
        reader.receive(contexts.map(\.url))
    }
}
