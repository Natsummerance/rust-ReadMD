use super::*;
use rusqlite::Connection;
use tempfile::TempDir;

const LOCATOR: &str = "provider://test-container/opaque-document";
const IDENTITY: &str = "provider-object:before";

struct Fixture {
    directory: TempDir,
    service: Service,
    head: Value,
    source: Vec<u8>,
    target: Vec<u8>,
    encoding: String,
}

impl Fixture {
    fn new(encoding: &str) -> Self {
        let directory = TempDir::new().unwrap();
        let service = Service::new(directory.path());
        let source = crate::text_encoding::encode("old\r\nkeep\r\n", encoding).unwrap();
        let target = crate::text_encoding::encode("new\r\nkeep\r\n", encoding).unwrap();
        let opened = service.handle(&json!({"action":"open","path":"/provider-test.md",
            "content":"old\r\nkeep\r\n","disk_content":"old\r\nkeep\r\n","disk_revision":raw_revision(&source),
            "encoding":encoding,"line_ending":"crlf"})).unwrap();
        let head = service.handle(&json!({"action":"propose","document_id":opened["document_id"],
            "generation":opened["generation"],"review_revision":opened["review_revision"],"call_id":"fixture-propose",
            "origin":"ai","task_id":"source-task","edits":[{"from":0,"to":3,"insert":"new"}]})).unwrap();
        Self {
            directory,
            service,
            head,
            source,
            target,
            encoding: encoding.into(),
        }
    }

    fn id(&self) -> &str {
        self.head["document_id"].as_str().unwrap()
    }

    fn request(&self, operation: &str) -> Value {
        json!({"action":"prepare_save","document_id":self.head["document_id"],
            "generation":self.head["generation"],"review_revision":self.head["review_revision"],
            "call_id":operation,"operation_id":operation,"target_path":"/provider-test.md",
            "disk_revision":raw_revision(&self.source),"target_disk_revision":raw_revision(&self.source),
            "expected_disk_revision":raw_revision(&self.target),"content":self.head["content"],
            "saved_content":self.head["content"],"encoding":self.encoding,"line_ending":"crlf",
            "edit_steps":[],"restore_projections":[],"history_projections":[],"resource_receipts":[]})
    }

    fn plan(&self) -> ProviderSavePlan {
        ProviderSavePlan {
            provider_kind: "test_provider".into(),
            provider_locator: LOCATOR.into(),
            source_identity: IDENTITY.into(),
            source_bytes: self.source.clone(),
            target_bytes: self.target.clone(),
        }
    }

    fn prepare(&self, operation: &str) -> Value {
        self.service
            .prepare_provider_save(&self.request(operation), self.plan())
            .unwrap()
    }

    fn begin(&self, operation: &str) -> PublicationPermit {
        self.service
            .begin_provider_publication(
                self.id(),
                operation,
                LOCATOR,
                IDENTITY,
                &raw_revision(&self.source),
            )
            .unwrap()
    }

    fn read(&self) -> Value {
        self.service
            .handle(&json!({"action":"read","document_id":self.id()}))
            .unwrap()
    }

    fn assert_bytes_retained(&self, operation: &str) {
        let database = Connection::open(self.directory.path().join("review.sqlite3")).unwrap();
        let (source, target): (Vec<u8>, Vec<u8>) = database
            .query_row(
                "SELECT source_bytes,target_bytes FROM review_provider_saves WHERE operation_id=?1",
                [operation],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(source, self.source);
        assert_eq!(target, self.target);
    }
}

#[test]
fn prepared_provider_save_is_in_review_database_and_reopen_keeps_both_versions() {
    let fixture = Fixture::new("utf-16-le");
    let prepared = fixture.prepare("provider-prepared");
    assert_eq!(prepared["provider_save"]["phase"], "prepared");
    assert_eq!(prepared["changes"], fixture.head["changes"]);
    fixture.assert_bytes_retained("provider-prepared");
    let reopened = Service::new(fixture.directory.path()).handle(&json!({"action":"open","path":"/provider-test.md",
        "content":"old\r\nkeep\r\n","disk_content":"old\r\nkeep\r\n","disk_revision":raw_revision(&fixture.source)})).unwrap();
    assert_eq!(reopened["provider_save"]["phase"], "prepared");
    assert_eq!(reopened["save_intent"]["intent_id"], prepared["intent_id"]);
    assert_eq!(reopened["content"], fixture.head["content"]);
    assert_eq!(reopened["changes"], fixture.head["changes"]);
    let database = Connection::open(fixture.directory.path().join("review.sqlite3")).unwrap();
    let payload: String = database
        .query_row("SELECT payload FROM review_provider_saves", [], |row| {
            row.get(0)
        })
        .unwrap();
    let record: Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(record["source_encoding"], "utf-16-le");
    assert_eq!(record["source_line_ending"], "crlf");
    assert_eq!(record["intent"]["content"], fixture.head["content"]);
    assert_eq!(record["intent"]["generation"], fixture.head["generation"]);
    assert!(record["reserved_bytes"].as_u64().unwrap() > 0);
    assert_eq!(
        database
            .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
            .unwrap(),
        review_store::SCHEMA_VERSION
    );
}

#[test]
fn abort_prepared_is_durable_preserves_review_and_fences_delayed_same_id_requests() {
    let fixture = Fixture::new("utf-16-le");
    fixture.prepare("provider-aborted");
    let restarted = Service::new(fixture.directory.path());
    restarted.handle(&json!({"action":"open","path":"/provider-test.md",
        "content":"old\r\nkeep\r\n","disk_content":"old\r\nkeep\r\n","disk_revision":raw_revision(&fixture.source)})).unwrap();
    let aborted = restarted.abort_prepared_provider_save(fixture.id(), "provider-aborted").unwrap();
    assert_eq!(aborted["provider_save"]["phase"], "aborted");
    assert_eq!(aborted["provider_save"]["verified"], false);
    assert_eq!(aborted["saved"], false);
    assert_eq!(aborted["error_code"], "provider_save_aborted");
    assert!(!aborted.to_string().contains(LOCATOR));
    assert!(!aborted.to_string().contains("/provider-test.md"));
    let current = fixture.read();
    for key in ["content", "changes", "generation", "review_revision", "disk_revision", "can_undo", "can_redo"] {
        assert_eq!(current[key], fixture.head[key], "abort changed {key}");
    }
    assert!(current["save_intent"].is_null());
    assert!(current["provider_save"].is_null());
    assert!(current["recovery"].is_null());
    fixture.assert_bytes_retained("provider-aborted");
    let restarted = Service::new(fixture.directory.path());
    assert_eq!(restarted.provider_save_status(fixture.id(), "provider-aborted").unwrap(), aborted);
    assert_eq!(restarted.abort_prepared_provider_save(fixture.id(), "provider-aborted").unwrap(), aborted);
    assert_eq!(fixture.prepare("provider-aborted"), aborted);
    assert_eq!(restarted.begin_provider_publication(fixture.id(), "provider-aborted", LOCATOR, IDENTITY,
        &raw_revision(&fixture.source)).err(), Some("provider_save_recovery_pending"));
    assert_eq!(restarted.observe_provider_save(fixture.id(), "provider-aborted", ProviderSaveObservation::Missing).unwrap(), aborted);
    // New user work gets a new ID; the old ID remains a permanent tombstone.
    assert_eq!(fixture.prepare("provider-after-abort")["provider_save"]["phase"], "prepared");
    assert_eq!(restarted.provider_save_status(fixture.id(), "provider-aborted").unwrap(), aborted);
}

#[test]
fn abort_does_not_create_missing_operations_or_downgrade_unknown_and_complete() {
    let fixture = Fixture::new("utf-8");
    assert_eq!(fixture.service.abort_prepared_provider_save(fixture.id(), "provider-not-yet-started").err(),
        Some("provider_save_not_found"));
    // An HTTP request may still be waiting to prepare this missing ID.
    assert_eq!(fixture.prepare("provider-not-yet-started")["provider_save"]["phase"], "prepared");
    let permit = fixture.begin("provider-not-yet-started");
    let pending = fixture.service.provider_save_status(fixture.id(), "provider-not-yet-started").unwrap();
    assert_eq!(fixture.service.abort_prepared_provider_save(fixture.id(), "provider-not-yet-started").unwrap(), pending);
    assert_eq!(fixture.read()["provider_save"]["phase"], "publication_unknown");
    assert_eq!(fixture.service.abort_prepared_provider_save("another-document", "provider-not-yet-started").err(),
        Some("provider_save_not_found"));
    let receipt = permit.verify_after_coordinator(LOCATOR, "provider-object:after", &fixture.target).unwrap();
    let completed = fixture.service.finish_provider_save(receipt).unwrap();
    assert_eq!(fixture.service.abort_prepared_provider_save(fixture.id(), "provider-not-yet-started").unwrap(), completed);
}

#[test]
fn prepared_abort_fences_a_request_paused_immediately_before_begin() {
    let fixture = Fixture::new("utf-8");
    fixture.prepare("provider-delayed-begin");
    let ready = std::sync::Barrier::new(2);
    let resume = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        let delayed = scope.spawn(|| {
            let service = Service::new(fixture.directory.path());
            ready.wait();
            resume.wait();
            service.begin_provider_publication(fixture.id(), "provider-delayed-begin", LOCATOR, IDENTITY,
                &raw_revision(&fixture.source)).err()
        });
        ready.wait();
        assert_eq!(fixture.service.abort_prepared_provider_save(fixture.id(), "provider-delayed-begin").unwrap()["provider_save"]["phase"], "aborted");
        resume.wait();
        assert_eq!(delayed.join().unwrap(), Some("provider_save_recovery_pending"));
    });
}

#[test]
fn concurrent_abort_and_begin_have_only_one_durable_winner() {
    for _ in 0..8 {
        let fixture = Fixture::new("utf-8");
        fixture.prepare("provider-abort-race");
        let start = std::sync::Barrier::new(3);
        let (aborted, publication) = std::thread::scope(|scope| {
            let abort = scope.spawn(|| {
                let service = Service::new(fixture.directory.path());
                start.wait();
                service.abort_prepared_provider_save(fixture.id(), "provider-abort-race").unwrap()
            });
            let begin = scope.spawn(|| {
                let service = Service::new(fixture.directory.path());
                start.wait();
                service.begin_provider_publication(fixture.id(), "provider-abort-race", LOCATOR, IDENTITY,
                    &raw_revision(&fixture.source))
            });
            start.wait();
            (abort.join().unwrap(), begin.join().unwrap())
        });
        if aborted["provider_save"]["phase"] == "aborted" {
            assert_eq!(publication.err(), Some("provider_save_recovery_pending"));
            assert!(fixture.read()["save_intent"].is_null());
        } else {
            assert_eq!(aborted["provider_save"]["phase"], "publication_unknown");
            assert!(publication.is_ok());
            assert_eq!(fixture.read()["provider_save"]["phase"], "publication_unknown");
        }
    }
}

#[test]
fn prepared_abort_uses_reserved_space_without_advancing_the_checkpoint() {
    let mut fixture = Fixture::new("utf-8");
    fixture.prepare("provider-abort-budget");
    let checkpoint = fixture.service.store.run(|tx| with_text_context(tx, || {
        Ok(load(tx, fixture.id())?.checkpoint)
    })).unwrap();
    fixture.service.store.byte_limit = fixture.service.store.run(review_store::used_bytes).unwrap();
    fixture.service.abort_prepared_provider_save(fixture.id(), "provider-abort-budget").unwrap();
    let current = fixture.service.store.run(|tx| with_text_context(tx, || {
        Ok(load(tx, fixture.id())?.checkpoint)
    })).unwrap();
    assert_eq!(current.content, checkpoint.content);
    assert_eq!(serde_json::to_value(current.changes).unwrap(), serde_json::to_value(checkpoint.changes).unwrap());
    assert_eq!(current.event_id, checkpoint.event_id);
}

#[test]
fn native_binding_requires_the_private_completed_verified_receipt_and_exact_locator() {
    let fixture = Fixture::new("utf-8-sig");
    let mut plan = fixture.plan(); plan.provider_kind = "ios_file_provider".into();
    fixture.service.prepare_provider_save(&fixture.request("provider-native"), plan).unwrap();
    assert!(fixture.service.completed_provider_save_binding(fixture.id(), "provider-native", LOCATOR).is_err());
    let permit = fixture.begin("provider-native");
    assert!(fixture.service.completed_provider_save_binding(fixture.id(), "provider-native", LOCATOR).is_err());
    let receipt = permit.verify_after_coordinator(LOCATOR, "provider-object:actual-after", &fixture.target).unwrap();
    let completed = fixture.service.finish_provider_save(receipt).unwrap();
    let binding = fixture.service.completed_provider_save_binding(fixture.id(), "provider-native", LOCATOR).unwrap();
    assert_eq!(binding.after_identity, "provider-object:actual-after");
    assert_eq!(binding.target_revision, raw_revision(&fixture.target));
    for (id, operation, locator) in [("other-document", "provider-native", LOCATOR),
        (fixture.id(), "other-operation", LOCATOR), (fixture.id(), "provider-native", "provider://another-object")]
    {
        assert!(fixture.service.completed_provider_save_binding(id, operation, locator).is_err());
    }
    // A persisted unverified/mismatched public receipt cannot act as native proof.
    for key in ["verified", "operation_id", "document_id"] {
        fixture.service.store.run(|tx| with_text_context(tx, || {
            let mut record = load_record(tx, fixture.id(), "provider-native")?;
            record.receipt = Some(completed.clone());
            let receipt = record.receipt.as_mut().unwrap();
            match key {
                "verified" => receipt["provider_save"]["verified"] = json!(false),
                "operation_id" => receipt["provider_save"]["operation_id"] = json!("forged"),
                _ => receipt["document_id"] = json!("forged"),
            }
            update_record(tx, &record)
        })).unwrap();
        assert!(fixture.service.completed_provider_save_binding(fixture.id(), "provider-native", LOCATOR).is_err());
    }
    let other = Fixture::new("utf-8");
    other.prepare("provider-wrong-kind");
    let receipt = other.begin("provider-wrong-kind").verify_after_coordinator(LOCATOR, "after", &other.target).unwrap();
    other.service.finish_provider_save(receipt).unwrap();
    assert!(other.service.completed_provider_save_binding(other.id(), "provider-wrong-kind", LOCATOR).is_err());
}

#[test]
fn native_journal_read_never_creates_or_migrates_a_missing_or_older_store() {
    let root = tempfile::tempdir().unwrap();
    let service = Service::new(root.path());
    assert!(service.completed_provider_save_binding("document", "operation", "/original.md").is_err());
    let path = root.path().join("review.sqlite3");
    assert!(!path.exists());
    let database = Connection::open(&path).unwrap();
    database.execute_batch("PRAGMA user_version=7; CREATE TABLE sentinel(value TEXT); INSERT INTO sentinel VALUES('retained')").unwrap();
    let before = std::fs::read(&path).unwrap();
    assert!(service.completed_provider_save_binding("document", "operation", "/original.md").is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(database.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0)).unwrap(), 7);
    assert_eq!(database.query_row("SELECT value FROM sentinel", [], |row| row.get::<_, String>(0)).unwrap(), "retained");
}

#[test]
fn unknown_publication_survives_restart_old_bytes_and_intended_bytes_without_auto_completion() {
    let fixture = Fixture::new("utf-8-sig");
    fixture.prepare("provider-unknown");
    let permit = fixture.begin("provider-unknown");
    assert_eq!(permit.operation_id(), "provider-unknown");
    assert_eq!(permit.bytes(), fixture.target);
    assert_eq!(
        fixture
            .service
            .provider_save_status(fixture.id(), "provider-unknown")
            .unwrap()["provider_save"]["phase"],
        "publication_unknown"
    );
    drop(permit); // Simulated exit after the durable barrier, before receipt.
    let restarted = Service::new(fixture.directory.path());
    for (bytes, content) in [
        (&fixture.source, "old\r\nkeep\r\n"),
        (&fixture.target, "new\r\nkeep\r\n"),
    ] {
        let reopened = restarted
            .handle(&json!({"action":"open","path":"/provider-test.md",
            "content":content,"disk_content":content,"disk_revision":raw_revision(bytes)}))
            .unwrap();
        assert_eq!(reopened["provider_save"]["phase"], "publication_unknown");
        assert!(!reopened["save_intent"].is_null());
        assert_eq!(reopened["changes"], fixture.head["changes"]);
        let observed = restarted
            .observe_provider_save(
                fixture.id(),
                "provider-unknown",
                ProviderSaveObservation::Present {
                    provider_locator: LOCATOR.into(),
                    identity: IDENTITY.into(),
                    bytes: bytes.clone(),
                },
            )
            .unwrap();
        assert_eq!(observed["saved"], false);
        assert_eq!(observed["provider_save"]["can_retry_write"], false);
        assert_eq!(observed["provider_save"]["phase"], "publication_unknown");
    }
    assert_eq!(
        restarted
            .provider_save_status(fixture.id(), "provider-unknown")
            .unwrap()["provider_save"]["observation"],
        "intended_bytes_present"
    );
    assert_eq!(
        restarted
            .begin_provider_publication(
                fixture.id(),
                "provider-unknown",
                LOCATOR,
                IDENTITY,
                &raw_revision(&fixture.source)
            )
            .err(),
        Some("provider_save_recovery_pending")
    );
    fixture.assert_bytes_retained("provider-unknown");
}

#[test]
fn only_trusted_receipt_finishes_and_pending_review_decisions_are_unchanged() {
    let mut fixture = Fixture::new("utf-16-be");
    fixture.head = fixture.service.handle(&json!({"action":"propose","document_id":fixture.id(),
        "generation":fixture.head["generation"],"review_revision":fixture.head["review_revision"],"call_id":"dependent-change",
        "origin":"ai","task_id":"second-task","dependencies":[fixture.head["changes"][0]["id"]],
        "edits":[{"from":4,"to":8,"insert":"next"}]})).unwrap();
    fixture.target = crate::text_encoding::encode("new\r\nnext\r\n", "utf-16-be").unwrap();
    fixture.prepare("provider-complete");
    let receipt = fixture
        .begin("provider-complete")
        .verify_after_coordinator(LOCATOR, "provider-object:after", &fixture.target)
        .unwrap();
    let finished = fixture.service.finish_provider_save(receipt).unwrap();
    assert_eq!(finished["ok"], true);
    assert_eq!(finished["saved"], true);
    assert_eq!(finished["provider_save"]["phase"], "complete");
    assert_eq!(finished["provider_save"]["verified"], true);
    assert_eq!(finished["saved_content"], "new\r\nnext\r\n");
    assert_eq!(
        finished["revision"],
        document_transaction::revision("new\r\nnext\r\n")
    );
    assert_eq!(finished["review"]["content"], "new\nnext\n");
    assert_eq!(finished["review"]["changes"], fixture.head["changes"]);
    let read = fixture.read();
    assert_eq!(read["changes"], fixture.head["changes"]);
    assert_eq!(read["generation"], fixture.head["generation"]);
    assert_eq!(read["review_revision"], fixture.head["review_revision"]);
    assert_eq!(read["disk_revision"], raw_revision(&fixture.target));
    assert!(read["save_intent"].is_null());
    assert!(read["recovery"].is_null());
    let restarted = Service::new(fixture.directory.path());
    assert_eq!(
        restarted
            .provider_save_status(fixture.id(), "provider-complete")
            .unwrap(),
        finished
    );
    fixture.assert_bytes_retained("provider-complete");
    let database = Connection::open(fixture.directory.path().join("review.sqlite3")).unwrap();
    let payload: String = database
        .query_row("SELECT payload FROM review_provider_saves", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&payload).unwrap()["after_identity"],
        "provider-object:after"
    );
    assert!(!finished.to_string().contains("/provider-test.md"));
    assert!(!finished.to_string().contains(LOCATOR));
    assert!(!finished.to_string().contains(IDENTITY));
}

#[test]
fn ordinary_json_cannot_finish_abort_or_forge_a_provider_publication() {
    let fixture = Fixture::new("utf-8");
    let prepared = fixture.prepare("provider-json");
    for phase in ["prepared", "publication_unknown"] {
        if phase == "publication_unknown" {
            drop(fixture.begin("provider-json"));
        }
        for action in ["commit_save", "abort_save"] {
            let request = json!({"action":action,"document_id":fixture.id(),"intent_id":prepared["intent_id"],
                "call_id":format!("forged-{phase}-{action}"),"disk_revision":raw_revision(&fixture.target),
                "content":fixture.head["content"],"provider_save":{"phase":"complete","verified":true}});
            assert_eq!(
                fixture.service.handle(&request).err(),
                Some("provider_save_recovery_pending")
            );
        }
        for action in [
            "prepare_provider_save",
            "begin_provider_publication",
            "finish_provider_save",
        ] {
            assert_eq!(fixture.service.handle(&json!({"action":action,"document_id":fixture.id(),"call_id":"forged-receipt",
                "operation_id":"provider-json","verified":true,"after_identity":"fake"})).err(), Some("review_invalid_request"));
        }
        assert_eq!(fixture.read()["provider_save"]["phase"], phase);
        assert_eq!(fixture.read()["changes"], fixture.head["changes"]);
    }
}

#[test]
fn raw_byte_cas_and_exact_post_write_observation_fail_closed() {
    let fixture = Fixture::new("utf-8-sig");
    let mut request = fixture.request("provider-stale");
    let mut plan = fixture.plan();
    plan.source_bytes = crate::text_encoding::encode("other\r\nkeep\r\n", "utf-8-sig").unwrap();
    request["disk_revision"] = json!(raw_revision(&plan.source_bytes));
    request["target_disk_revision"] = request["disk_revision"].clone();
    assert_eq!(
        fixture.service.prepare_provider_save(&request, plan).err(),
        Some("review_save_conflict")
    );
    assert_eq!(
        fixture
            .service
            .provider_save_status(fixture.id(), "provider-stale")
            .err(),
        Some("provider_save_not_found")
    );
    assert!(fixture.read()["save_intent"].is_null());
    fixture.prepare("provider-after-mismatch");
    assert_eq!(
        fixture
            .service
            .begin_provider_publication(
                fixture.id(),
                "provider-after-mismatch",
                LOCATOR,
                "changed-object",
                &raw_revision(&fixture.source)
            )
            .err(),
        Some("review_save_conflict")
    );
    assert_eq!(fixture.read()["provider_save"]["phase"], "prepared");
    let permit = fixture.begin("provider-after-mismatch");
    assert_eq!(
        permit
            .verify_after_coordinator(LOCATOR, "provider-object:after", &fixture.source)
            .err()
            .map(|error| error),
        Some("provider_save_recovery_pending")
    );
    assert_eq!(
        fixture.read()["provider_save"]["phase"],
        "publication_unknown"
    );
    fixture.assert_bytes_retained("provider-after-mismatch");
}

#[test]
fn missing_scope_missing_object_and_external_changes_only_add_recovery_observations() {
    let fixture = Fixture::new("utf-8");
    fixture.prepare("provider-observations");
    drop(fixture.begin("provider-observations"));
    for (observation, expected) in [
        (ProviderSaveObservation::Unavailable, "unavailable"),
        (ProviderSaveObservation::Missing, "missing"),
        (
            ProviderSaveObservation::Present {
                provider_locator: LOCATOR.into(),
                identity: "other-object".into(),
                bytes: fixture.source.clone(),
            },
            "conflict",
        ),
        (
            ProviderSaveObservation::Present {
                provider_locator: LOCATOR.into(),
                identity: IDENTITY.into(),
                bytes: b"external edit".to_vec(),
            },
            "conflict",
        ),
        (
            ProviderSaveObservation::Present {
                provider_locator: "other://object".into(),
                identity: IDENTITY.into(),
                bytes: fixture.target.clone(),
            },
            "conflict",
        ),
    ] {
        let status = fixture
            .service
            .observe_provider_save(fixture.id(), "provider-observations", observation)
            .unwrap();
        assert_eq!(status["provider_save"]["observation"], expected);
        assert_eq!(status["provider_save"]["phase"], "publication_unknown");
        assert_eq!(status["saved"], false);
        assert_eq!(fixture.read()["content"], fixture.head["content"]);
        assert_eq!(fixture.read()["changes"], fixture.head["changes"]);
        fixture.assert_bytes_retained("provider-observations");
    }
}

#[test]
fn operation_identity_replays_prepared_snapshot_but_never_reissues_unknown_permit() {
    let fixture = Fixture::new("utf-8");
    let prepared = fixture.prepare("provider-replay");
    let replayed = fixture.prepare("provider-replay");
    assert_eq!(replayed["save_intent"]["intent_id"], prepared["intent_id"]);
    let mut changed = fixture.plan();
    changed.provider_locator = "changed://binding".into();
    assert_eq!(
        fixture
            .service
            .prepare_provider_save(&fixture.request("provider-replay"), changed)
            .err(),
        Some("review_call_conflict")
    );
    drop(fixture.begin("provider-replay"));
    assert_eq!(
        fixture.prepare("provider-replay")["provider_save"]["phase"],
        "publication_unknown"
    );
    assert_eq!(
        fixture
            .service
            .begin_provider_publication(
                fixture.id(),
                "provider-replay",
                LOCATOR,
                IDENTITY,
                &raw_revision(&fixture.source)
            )
            .err(),
        Some("provider_save_recovery_pending")
    );
    let binding = fixture
        .service
        .provider_save_binding(fixture.id(), "provider-replay")
        .unwrap();
    assert_eq!(binding.provider_kind, "test_provider");
    assert_eq!(binding.provider_locator, LOCATOR);
    assert_eq!(binding.source_identity, IDENTITY);
    assert_eq!(binding.source_revision, raw_revision(&fixture.source));
    assert_eq!(
        fixture
            .service
            .provider_save_status("another-document", "provider-replay")
            .err(),
        Some("provider_save_not_found")
    );
}

#[test]
fn invalid_original_round_trip_and_mixed_line_ending_edits_never_prepare_publication() {
    let fixture = Fixture::new("utf-8-sig");
    let mut plan = fixture.plan();
    plan.source_bytes = b"\xef\xbb\xbf\xff".to_vec();
    let mut request = fixture.request("provider-invalid-encoding");
    request["disk_revision"] = json!(raw_revision(&plan.source_bytes));
    assert_eq!(
        fixture.service.prepare_provider_save(&request, plan).err(),
        Some("provider_save_round_trip_failed")
    );
    let mut plan = fixture.plan();
    plan.source_bytes = b"old\r\nkeep\n".to_vec();
    let mut request = fixture.request("provider-mixed");
    request["encoding"] = json!("utf-8");
    request["disk_revision"] = json!(raw_revision(&plan.source_bytes));
    assert_eq!(
        fixture.service.prepare_provider_save(&request, plan).err(),
        Some("provider_save_mixed_line_endings")
    );
    assert!(fixture.read()["save_intent"].is_null());
}

#[test]
fn completion_is_reserved_before_barrier_and_prepare_budget_failure_is_atomic() {
    let mut fixture = Fixture::new("utf-16-le");
    let initial_used = fixture.service.store.run(review_store::used_bytes).unwrap();
    fixture.service.store.byte_limit = initial_used + 100;
    assert_eq!(
        fixture
            .service
            .prepare_provider_save(&fixture.request("provider-no-room"), fixture.plan())
            .err(),
        Some("review_budget")
    );
    assert!(fixture.read()["save_intent"].is_null());
    assert_eq!(
        fixture
            .service
            .provider_save_status(fixture.id(), "provider-no-room")
            .err(),
        Some("provider_save_not_found")
    );
    fixture.service.store.byte_limit = review_store::DEFAULT_STORE_BYTES;
    fixture.prepare("provider-reserved");
    let prepared_used = fixture.service.store.run(review_store::used_bytes).unwrap();
    fixture.service.store.byte_limit = prepared_used;
    fixture
        .service
        .handle(&json!({"action":"open","path":"/provider-test.md",
        "content":"old\r\nkeep\r\n","disk_revision":raw_revision(&fixture.source)}))
        .unwrap();
    let permit = fixture.begin("provider-reserved");
    fixture
        .service
        .observe_provider_save(
            fixture.id(),
            "provider-reserved",
            ProviderSaveObservation::Present {
                provider_locator: LOCATOR.into(),
                identity: IDENTITY.into(),
                bytes: fixture.source.clone(),
            },
        )
        .unwrap();
    let receipt = permit
        .verify_after_coordinator(LOCATOR, &"x".repeat(MAX_IDENTITY_BYTES), &fixture.target)
        .unwrap();
    assert_eq!(
        fixture.service.finish_provider_save(receipt).unwrap()["saved"],
        true
    );
}

#[test]
fn corrupted_frozen_bytes_and_changed_review_stamp_preserve_recovery_intent() {
    let fixture = Fixture::new("utf-8");
    fixture.prepare("provider-corrupt");
    let database = Connection::open(fixture.directory.path().join("review.sqlite3")).unwrap();
    database
        .execute(
            "UPDATE review_provider_saves SET target_bytes=?1",
            [b"corrupt".as_slice()],
        )
        .unwrap();
    assert_eq!(
        fixture
            .service
            .begin_provider_publication(
                fixture.id(),
                "provider-corrupt",
                LOCATOR,
                IDENTITY,
                &raw_revision(&fixture.source)
            )
            .err(),
        Some("review_persistence_failed")
    );
    assert_eq!(fixture.read()["provider_save"]["phase"], "prepared");
    database
        .execute(
            "UPDATE review_provider_saves SET target_bytes=?1",
            [fixture.target.as_slice()],
        )
        .unwrap();
    let receipt = fixture
        .begin("provider-corrupt")
        .verify_after_coordinator(LOCATOR, "after-object", &fixture.target)
        .unwrap();
    fixture
        .service
        .store
        .run(|tx| {
            with_text_context(tx, || {
                let mut document = load(tx, fixture.id())?;
                document.review_revision += 1;
                persist(tx, &document)
            })
        })
        .unwrap();
    assert_eq!(
        fixture.service.finish_provider_save(receipt).err(),
        Some("provider_save_recovery_pending")
    );
    assert_eq!(
        fixture.read()["provider_save"]["phase"],
        "publication_unknown"
    );
    assert_eq!(fixture.read()["changes"], fixture.head["changes"]);
    fixture.assert_bytes_retained("provider-corrupt");
}

#[test]
fn failed_final_database_commit_retains_unknown_and_cannot_be_reconciled_by_hash() {
    let mut fixture = Fixture::new("utf-8-sig");
    fixture.prepare("provider-final-db-failure");
    let receipt = fixture
        .begin("provider-final-db-failure")
        .verify_after_coordinator(LOCATOR, "after-object", &fixture.target)
        .unwrap();
    fixture.service.store.byte_limit = 0;
    assert_eq!(
        fixture.service.finish_provider_save(receipt).err(),
        Some("review_budget")
    );
    fixture.service.store.byte_limit = review_store::DEFAULT_STORE_BYTES;
    let status = fixture
        .service
        .observe_provider_save(
            fixture.id(),
            "provider-final-db-failure",
            ProviderSaveObservation::Present {
                provider_locator: LOCATOR.into(),
                identity: "after-object".into(),
                bytes: fixture.target.clone(),
            },
        )
        .unwrap();
    assert_eq!(status["provider_save"]["phase"], "publication_unknown");
    assert_eq!(
        status["provider_save"]["observation"],
        "intended_bytes_present"
    );
    assert_eq!(status["saved"], false);
    let read = fixture.read();
    assert_eq!(read["disk_revision"], raw_revision(&fixture.source));
    assert_eq!(read["changes"], fixture.head["changes"]);
    assert!(!read["save_intent"].is_null());
    fixture.assert_bytes_retained("provider-final-db-failure");
}

#[test]
fn ordinary_desktop_intent_still_recovers_by_old_raw_revision_without_provider_marker() {
    let fixture = Fixture::new("utf-8");
    let mut request = fixture.request("ordinary-desktop");
    request.as_object_mut().unwrap().remove("operation_id");
    let prepared = fixture.service.handle(&request).unwrap();
    assert!(prepared.get("provider_save").is_none());
    let reopened = fixture.service.handle(&json!({"action":"open","path":"/provider-test.md",
        "content":"old\r\nkeep\r\n","disk_content":"old\r\nkeep\r\n","disk_revision":raw_revision(&fixture.source)})).unwrap();
    assert!(reopened["save_intent"].is_null());
    assert!(reopened["recovery"].is_null());
    assert!(reopened.get("provider_save").is_none());
    assert_eq!(reopened["changes"], fixture.head["changes"]);
    assert_eq!(reopened["content"], fixture.head["content"]);
}
