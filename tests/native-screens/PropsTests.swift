// The props a server can send, and the forms a screen can't, through the Swift API that `sync`
// writes. test-ios puts this after the app's LairportScreens.swift, in the same file, because the
// parts it calls are private to that one.

// The types that the rest of the app's Swift gives LairportScreens.swift.
struct LairportScreenActions {
    let visit: (String, Bool, Bool) -> Void
    let post: (String, String, String, Bool) -> Void
    let back: () -> Void
    let reload: ([String]) -> Void
    let loadMore: (String) -> Void
    let showWebPage: () -> Void
    let forgetPages: () -> Void
    let fail: (Int) -> Void
    let theme: () -> String
    let setTheme: (String) -> Void
}

protocol LairportScreenHost: AnyObject {
    func show(over webview: WKWebView, page: Data, saved: Bool, refreshable: Bool, actions: LairportScreenActions) -> Bool
    func hide()
    func arrive(back: Bool, keepState: Bool)
    func forgetStates()
    func progress(kind: String, running: Bool, percent: Int?)
    func fail(_ message: String)
    func endVisit()
    var view: UIView? { get }
}

func lairportText(_ text: String) -> String { text }

@MainActor
enum Screens {
    static let tint = Color.accentColor
    static let all: [String: NativeScreen] = [:]
}

struct CheckUser: Decodable {
    let name: String
}

struct CheckProps: Decodable {
    let title: String
    let user: CheckUser
    let count: Int
    let note: String?
}

extension LairportScreens {
    /// What the log says about props that don't fit.
    func logged(_ error: Error) -> String { problem(error) }
}

@main
@MainActor
enum PropsTests {
    static var failures = 0

    static func check(_ name: String, _ passed: Bool, _ got: String) {
        if passed { return print("ok      \(name)") }
        failures += 1
        print("FAILED  \(name): \(got)")
    }

    static func main() throws {
        try readsProps(CommandLine.arguments[1])
        sendsOnlyJSON()
        exit(failures == 0 ? 0 : 1)
    }

    static func makeNavigator(post: @escaping (String, String) -> Void = { _, _ in }) -> NativeNavigator {
        NativeNavigator(actions: LairportScreenActions(
            visit: { _, _, _ in }, post: { url, data, _, _ in post(url, data) }, back: {}, reload: { _ in }, loadMore: { _ in },
            showWebPage: {}, forgetPages: {}, fail: { _ in }, theme: { "system" }, setTheme: { _ in }))
    }

    static func readsProps(_ file: String) throws {
        let fixture = try JSONSerialization.jsonObject(with: Data(contentsOf: URL(fileURLWithPath: file))) as? [String: Any]
        let cases = fixture?["cases"] as? [[String: Any]] ?? []
        check("props.json has cases", !cases.isEmpty, "none")
        for item in cases {
            let name = item["name"] as? String ?? ""
            let expected = item["ios"] as? [String: Any] ?? item
            let page = try JSONSerialization.data(withJSONObject: ["props": item["props"] ?? [:]])
            var read: CheckProps?
            let registered = screen(CheckProps.self) { props, _ -> Text in
                read = props
                return Text(props.title)
            }
            do {
                _ = try registered.content(page, makeNavigator())
                let reads = (expected["reads"] as? [Any])?.map { $0 is NSNull ? "none" : "\($0)" }
                let got = read.map { [$0.title, $0.user.name, "\($0.count)", $0.note ?? "none"] }
                check(name, got != nil && got == reads, "the screen got \(String(describing: got))")
            } catch {
                let problem = LairportScreens().logged(error)
                // The log has the prop's path in front, such as `user.name`.
                let path = problem.split(separator: "`", omittingEmptySubsequences: false).dropFirst().first ?? ""
                let refuses = expected["refuses"] as? String
                check(name, refuses != nil && path.split(separator: ".").last.map(String.init) == refuses, problem)
            }
        }
    }

    static func sendsOnlyJSON() {
        for (name, value) in [("a date", Date() as Any), ("NaN", Double.nan as Any)] {
            var sent: [String] = []
            let navigator = makeNavigator { url, data in sent.append("\(url) \(data)") }
            navigator.post("/check", ["title": "Milk", "value": value])
            check("a form with \(name) is not sent", sent.isEmpty && !navigator.processing, "\(sent)")
            navigator.post("/check", ["title": "Milk", "value": 1.5])
            check("the form goes without \(name)", sent == [#"/check {"title":"Milk","value":1.5}"#] && navigator.processing, "\(sent)")
        }
    }
}
