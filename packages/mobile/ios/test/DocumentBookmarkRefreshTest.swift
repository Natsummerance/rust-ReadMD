import Foundation

private final class Fixture {
    let selected = URL(string: "file:///owned-picker/Original%20%E4%B8%AD%E6%96%87.md")!
    let old = Data("old-authorized-bookmark".utf8), fresh = Data("fresh-authorized-bookmark".utf8)
    var records: [Data] = []
    var starts: [URL] = [], stops: [URL] = [], created: [URL] = []
    var useFresh = false, oldRemoved = false, createFails = false, resolveFails = false, stale = false
    var relocated: URL?, writeFault = ""

    func access() -> DocumentAccess {
        let resources = DocumentAccess.Resources(start: { self.starts.append($0); return true }, stop: { self.stops.append($0) },
            bookmark: { url in
                self.created.append(url)
                if self.createFails { throw NSError(domain: "NSFileProviderErrorDomain", code: -1005) }
                return self.useFresh ? self.fresh : self.old
            }, resolve: { data in
                if data == self.old {
                    if self.oldRemoved { throw NSError(domain: "NSFileProviderErrorDomain", code: -1005) }
                    return (self.selected, false)
                }
                guard data == self.fresh, !self.resolveFails else { throw CocoaError(.fileReadUnknown) }
                return (self.relocated ?? self.selected, self.stale)
            })
        return DocumentAccess(resources: resources, bookmarks: .init(load: { self.records }, save: { records in
            let fault = self.writeFault; self.writeFault = ""
            if fault == "before" { throw CocoaError(.fileWriteOutOfSpace) }
            if fault != "ignored" { self.records = records }
            if fault == "after" { throw CocoaError(.fileWriteUnknown) }
        }))
    }
}

@main
struct DocumentBookmarkRefreshTest {
    static func main() throws {
        do {
            let fixture = Fixture(), access = fixture.access()
            var proofs = 0
            precondition(!access.refreshBookmarkAfterSave(path: fixture.selected.path, documentID: "doc", operationID: "op") { _, _, _ in proofs += 1; return true })
            precondition(proofs == 0 && fixture.starts.isEmpty && fixture.created.isEmpty, "A bare path never creates or acquires authority")
        }
        do {
            let fixture = Fixture(), access = fixture.access(), path = try access.open(fixture.selected)
            fixture.useFresh = true; fixture.oldRemoved = true
            let oldRecords = fixture.records
            var proofArgs: [String] = []
            precondition(access.refreshBookmarkAfterSave(path: path, documentID: "doc-complete", operationID: "op-complete") {
                proofArgs = [$0, $1, $2]; return true
            })
            precondition(proofArgs == ["doc-complete", "op-complete", path])
            precondition(fixture.starts == [fixture.selected] && fixture.created == [fixture.selected, fixture.selected])
            precondition(fixture.records.first == fixture.fresh && oldRecords.allSatisfy(fixture.records.contains))
            access.release(path)
            let reopened = fixture.access()
            let reopenedPath = try reopened.retain(path)
            precondition(reopenedPath == path, "Fresh record must reopen even when the old bookmark no longer resolves")
            reopened.release(path)
            precondition(fixture.starts.count == 2 && fixture.stops.count == 2)
        }
        for failure in ["proof", "create", "resolve", "stale", "relocated", "before", "after", "ignored"] {
            let fixture = Fixture(), access = fixture.access(), path = try access.open(fixture.selected)
            fixture.useFresh = true
            let originalRecords = fixture.records
            fixture.createFails = failure == "create"; fixture.resolveFails = failure == "resolve"; fixture.stale = failure == "stale"
            if failure == "relocated" { fixture.relocated = URL(fileURLWithPath: "/other-owned-fixture/Different.md") }
            if ["before", "after", "ignored"].contains(failure) { fixture.writeFault = failure }
            precondition(!access.refreshBookmarkAfterSave(path: path, documentID: "doc", operationID: "op") { _, _, _ in failure != "proof" })
            precondition(fixture.records == originalRecords, "A failed refresh must retain the old bookmark bytes exactly")
            precondition(fixture.starts.count == 1 && fixture.stops.isEmpty, "Refresh must neither acquire another scope nor release the held one")
            if failure == "proof" { precondition(fixture.created.count == 1, "A rejected proof must not create a bookmark") }
            access.release(path); precondition(fixture.stops.count == 1)
        }
        do {
            let fixture = Fixture(), access = fixture.access(), path = try access.open(fixture.selected)
            fixture.useFresh = true
            var proofs = 0
            precondition(!access.refreshBookmarkAfterSave(path: "/owned-picker/Sibling.md", documentID: "doc", operationID: "op") { _, _, _ in proofs += 1; return true })
            access.release(path)
            precondition(!access.refreshBookmarkAfterSave(path: path, documentID: "doc", operationID: "op") { _, _, _ in proofs += 1; return true })
            precondition(proofs == 0 && fixture.created.count == 1, "Released or unrelated URLs cannot borrow a former picker grant")
        }
        print("Document bookmark refresh: native proof binding, held original URL, fresh reopen, refusal, rollback and scope balance passed (injected system operations)")
    }
}
