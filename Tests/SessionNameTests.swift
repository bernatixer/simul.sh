import Foundation
@testable import SimulCore

@MainActor
func registerSessionNameTests() {
    test("Session names: a manual rename trims whitespace and ignores empty or unchanged names") {
        var session = Session(title: "My chosen name", workingDirectory: "/repo", agentID: "claude")
        expect(!session.rename(to: " \n\t "), "an empty title cannot clear the name")
        expect(!session.rename(to: " My chosen name "), "an unchanged name needs no save")
        expect(session.rename(to: "  Auth refactor\n"), "a new name replaces the old one")
        expectEqual(session.title, "Auth refactor", "outer whitespace is trimmed")
    }

    test("Session names: confirming an existing automatic name makes it a manual name") {
        var session = Session(title: "Fix sidebar", workingDirectory: "/repo", agentID: "codex")
        session.titleOrigin = .provider
        expect(session.rename(to: session.title), "a manual confirmation saves the new origin")
        expectEqual(session.titleOrigin, .provided, "the user chose this name")
        expect(!session.rename(to: session.title), "a second confirmation needs no save")
    }

    test("Session names: older records preserve their names conservatively") {
        let session = Session(title: "repo", workingDirectory: "/repo", agentID: "claude")
        let data = try JSONEncoder().encode(session)
        var json = try JSONSerialization.jsonObject(with: data) as! [String: Any]
        json.removeValue(forKey: "titleOrigin")
        let loaded = try JSONDecoder().decode(Session.self, from: JSONSerialization.data(withJSONObject: json))
        expectEqual(loaded.titleOrigin, .provided, "older records keep their names as supplied")
        expectEqual(loaded.title, "repo", "a name matching the directory may have been chosen manually")
    }
}
