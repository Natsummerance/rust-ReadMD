//! Real loopback Rust-to-Rust TLS tests, not mobile-device or UI acceptance.
use readmd_kernel::{paths::AppPaths, server, App};
use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Write},
    net::{Shutdown, TcpStream},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

fn app(root: &Path, workspace: &Path) -> Arc<App> {
    fs::create_dir_all(root.join("data")).unwrap();
    fs::create_dir_all(root.join("assets")).unwrap();
    fs::create_dir_all(workspace).unwrap();
    Arc::new(
        App::bootstrap(AppPaths::with_dirs(
            &root.join("data"),
            workspace,
            &root.join("assets"),
        ))
        .unwrap(),
    )
}
fn call(app: &Arc<App>, body: Value) -> (u16, Value) {
    server::call_in_process(app, "POST", "/api/mobile-handoff", Some(&body))
}
fn ok(app: &Arc<App>, body: Value) -> Value {
    let (status, value) = call(app, body);
    assert_eq!(status, 200, "{value}");
    value
}
fn open(app: &Arc<App>, path: &Path) -> Value {
    let target = format!(
        "/api/file?p={}",
        percent_encoding::utf8_percent_encode(
            path.to_str().unwrap(),
            percent_encoding::NON_ALPHANUMERIC
        )
    );
    let (status, value) = server::call_in_process(app, "GET", &target, None);
    assert_eq!(status, 200, "{value}");
    value
}
fn folder(root: &Path, id: &str) -> PathBuf {
    root.join("data/mobile-handoff/transfers").join(id)
}
fn confirm(app: &Arc<App>, status: &Value) -> Value {
    ok(
        app,
        json!({"action":"confirm","transfer_id":status["transfer_id"],"peer_fingerprint":status["peer_fingerprint"],"verification_code":status["verification_code"]}),
    )
}
fn edit_record(root: &Path, id: &str, edit: impl FnOnce(&mut Value)) {
    let path = folder(root, id).join("record.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    edit(&mut record);
    fs::write(path, serde_json::to_vec(&record).unwrap()).unwrap();
}
fn read_record(root: &Path, id: &str) -> Value {
    serde_json::from_slice(&fs::read(folder(root, id).join("record.json")).unwrap()).unwrap()
}

#[test]
fn retained_return_retries_the_frozen_id_after_restart_and_a_lost_acknowledgement() {
    let root = tempfile::tempdir().unwrap();
    let desktop = root.path().join("desktop");
    let phone = root.path().join("phone");
    let workspace = desktop.join("workspace");
    let sender = app(&desktop, &workspace);
    let receiver = app(&phone, &phone.join("workspace"));
    assert_eq!(
        ok(&receiver, json!({"action":"info"}))["retained_return_retry"],
        true
    );
    let file = workspace.join("current.md");
    fs::write(&file, "# original\r\n").unwrap();
    let opened = open(&sender, &file);
    let created = ok(
        &sender,
        json!({"action":"create","path":file,"content":"# original\r\n","base_revision":opened["revision"],"bind_ip":"127.0.0.1"}),
    );
    let id = created["transfer_id"].as_str().unwrap();
    let joined = ok(
        &receiver,
        json!({"action":"join","invitation":created["invitation"]}),
    );
    let pending = ok(&sender, json!({"action":"status","transfer_id":id}));
    confirm(&sender, &pending);
    confirm(&receiver, &joined);
    let received = ok(&receiver, json!({"action":"receive","transfer_id":id}));
    let active = PathBuf::from(received["document"]["path"].as_str().unwrap());
    ok(&sender, json!({"action":"stop","transfer_id":id}));
    let return_id = uuid::Uuid::new_v4().to_string();
    let frozen = "\u{feff}# 冻结回传\r\n\r\n精确 UTF-8 与 CRLF。\r\n";
    assert_ne!(
        call(
            &receiver,
            json!({"action":"return","transfer_id":id,"return_id":return_id,"content":frozen})
        )
        .0,
        200
    );
    let pending_root = folder(&phone, id).join("pending-returns");
    let intent = pending_root.join(&return_id);
    let raw = fs::read(intent.join("draft.md")).unwrap();
    let document = fs::read(intent.join("document.json")).unwrap();
    assert_eq!(raw, frozen.as_bytes());
    assert!(!intent.join("receipt.json").exists());
    // A later editor state is not the retained attempt and must never supply
    // content for the explicit retry operation.
    fs::write(&active, "unrelated later editor state").unwrap();

    assert_eq!(
        call(&receiver, json!({"action":"return","transfer_id":id})).0,
        422
    );
    let unknown = uuid::Uuid::new_v4().to_string();
    assert_eq!(
        call(
            &receiver,
            json!({"action":"return","transfer_id":id,"return_id":unknown})
        )
        .0,
        404
    );
    assert!(
        !pending_root.join(&unknown).exists(),
        "retry never creates a new intent"
    );
    assert_eq!(
        call(
            &receiver,
            json!({"action":"return","transfer_id":id,"return_id":return_id,"content":null})
        )
        .0,
        422
    );
    let partial_id = uuid::Uuid::new_v4().to_string();
    let partial = pending_root.join(&partial_id);
    fs::create_dir(&partial).unwrap();
    fs::write(partial.join("draft.md"), frozen).unwrap();
    assert_eq!(
        call(
            &receiver,
            json!({"action":"return","transfer_id":id,"return_id":partial_id})
        )
        .0,
        409
    );
    assert!(
        !partial.join("document.json").exists(),
        "retry cannot recapture an incomplete intent"
    );
    let invalid_id = uuid::Uuid::new_v4().to_string();
    let invalid = pending_root.join(&invalid_id);
    fs::create_dir(&invalid).unwrap();
    fs::write(invalid.join("draft.md"), [0xff]).unwrap();
    fs::write(invalid.join("document.json"), &document).unwrap();
    let (status, bad) = call(
        &receiver,
        json!({"action":"return","transfer_id":id,"return_id":invalid_id}),
    );
    assert_eq!(status, 422);
    assert_eq!(bad["error_code"], "handoff_return_invalid_utf8");
    assert_eq!(fs::read(invalid.join("draft.md")).unwrap(), [0xff]);
    #[cfg(unix)]
    {
        let alias_id = uuid::Uuid::new_v4().to_string();
        let alias = pending_root.join(&alias_id);
        std::os::unix::fs::symlink(&intent, &alias).unwrap();
        assert_eq!(
            call(
                &receiver,
                json!({"action":"return","transfer_id":id,"return_id":alias_id})
            )
            .0,
            409,
            "retry must not follow an intent directory alias"
        );
    }
    assert_eq!(fs::read(intent.join("draft.md")).unwrap(), raw);
    assert_eq!(fs::read(intent.join("document.json")).unwrap(), document);
    assert_eq!(
        ok(&sender, json!({"action":"status","transfer_id":id}))["pending_returns"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    fs::write(&file, "# independent desktop changes\n").unwrap();
    drop(receiver);
    drop(sender);

    let sender = app(&desktop, &workspace);
    let receiver = app(&phone, &phone.join("workspace"));
    let resumed = ok(
        &sender,
        json!({"action":"resume","transfer_id":id,"bind_ip":"127.0.0.1"}),
    );
    ok(
        &receiver,
        json!({"action":"join","invitation":resumed["invitation"]}),
    );
    let status = ok(&receiver, json!({"action":"status","transfer_id":id}));
    assert!(status["pending_sends"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["return_id"] == return_id && r["acknowledged"] == false));
    assert_eq!(
        ok(&sender, json!({"action":"status","transfer_id":id}))["pending_returns"]
            .as_array()
            .unwrap()
            .len(),
        0,
        "restarting and polling never auto-send retained content"
    );
    let first = ok(
        &receiver,
        json!({"action":"return","transfer_id":id,"return_id":return_id}),
    );
    assert_eq!(first["receipt"]["return_id"], return_id);
    assert_eq!(first["receipt"]["persisted"], true);
    assert_eq!(first["receipt"]["pending_review"], true);
    let incoming = ok(&sender, json!({"action":"status","transfer_id":id}));
    assert_eq!(incoming["pending_returns"].as_array().unwrap().len(), 1);
    let review = PathBuf::from(incoming["pending_returns"][0]["path"].as_str().unwrap());
    assert_eq!(
        fs::read(&review).unwrap(),
        frozen.as_bytes(),
        "retry preserves the frozen BOM/CRLF bytes exactly"
    );
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "# independent desktop changes\n"
    );
    assert_eq!(
        fs::read_to_string(&active).unwrap(),
        "unrelated later editor state"
    );

    // Model a receipt lost after the sender durably accepted this exact ID.
    // The desktop may already be editing that review copy when retry occurs.
    fs::remove_file(intent.join("receipt.json")).unwrap();
    fs::write(&review, "desktop review edits survive lost acknowledgement").unwrap();
    drop(receiver);
    let receiver = app(&phone, &phone.join("workspace"));
    ok(
        &receiver,
        json!({"action":"join","invitation":resumed["invitation"]}),
    );
    let status = ok(&receiver, json!({"action":"status","transfer_id":id}));
    assert!(status["pending_sends"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["return_id"] == return_id && r["acknowledged"] == false));
    let second = ok(
        &receiver,
        json!({"action":"return","transfer_id":id,"return_id":return_id}),
    );
    assert_eq!(second["receipt"], first["receipt"]);
    assert_eq!(
        fs::read_to_string(&review).unwrap(),
        "desktop review edits survive lost acknowledgement"
    );
    assert_eq!(fs::read(intent.join("draft.md")).unwrap(), raw);
    assert_eq!(fs::read(intent.join("document.json")).unwrap(), document);
    assert_eq!(
        ok(&sender, json!({"action":"status","transfer_id":id}))["pending_returns"]
            .as_array()
            .unwrap()
            .len(),
        1,
        "retry cannot allocate a replacement return ID"
    );
    ok(&sender, json!({"action":"stop","transfer_id":id}));
}

#[test]
fn pairing_intent_persisted_before_unsent_request_recovers_after_restart() {
    // Materialize both the original pre-journal crash state and the new durable
    // candidate state. The sender has not received or committed either request.
    for legacy in [true, false] {
        let root = tempfile::tempdir().unwrap();
        let desktop = root.path().join("desktop");
        let phone = root.path().join("phone");
        let workspace = desktop.join("workspace");
        let sender = app(&desktop, &workspace);
        let receiver = app(&phone, &phone.join("workspace"));
        let file = workspace.join("current.md");
        let content = "# retained source\n\n![plot](plot.png)\n";
        fs::write(&file, content).unwrap();
        fs::write(workspace.join("plot.png"), b"retained pairing resource").unwrap();
        let opened = open(&sender, &file);
        let created = ok(
            &sender,
            json!({"action":"create","path":file,"content":content,"base_revision":opened["revision"],"bind_ip":"127.0.0.1"}),
        );
        let id = created["transfer_id"].as_str().unwrap();
        let invitation = created["invitation"].clone();
        // Populate an app-owned receiver record without delivering a frame.
        let mut unavailable = invitation.clone();
        unavailable["port"] = json!(0);
        assert_ne!(
            call(&receiver, json!({"action":"join","invitation":unavailable})).0,
            200
        );
        let old_code = "0123-4567-89ab-cdef-0123-4567";
        let attempt = uuid::Uuid::new_v4().to_string();
        edit_record(&phone, id, |r| {
            r["verification_code"] = json!(old_code);
            r["state"] = json!("connecting");
            r["local_confirmed"] = json!(false);
            r["peer_confirmed"] = json!(false);
            if legacy {
                r.as_object_mut().unwrap().remove("pairing_attempt_id");
                r.as_object_mut().unwrap().remove("pending_pairings");
            } else {
                r["pairing_attempt_id"] = json!("");
                r["pending_pairings"] =
                    json!([{"pairing_attempt_id":attempt,"verification_code":old_code}]);
            }
        });
        assert_eq!(read_record(&desktop, id)["peer_public_key"], "");
        let outgoing = fs::read(folder(&desktop, id).join("outgoing.json")).unwrap();
        drop(receiver);
        let receiver = app(&phone, &phone.join("workspace"));
        let recovered = ok(&receiver, json!({"action":"join","invitation":invitation}));
        let committed = ok(&sender, json!({"action":"status","transfer_id":id}));
        assert_eq!(
            recovered["verification_code"],
            committed["verification_code"]
        );
        assert_ne!(
            recovered["verification_code"], old_code,
            "uncommitted code is replaced only by a matching channel-bound receipt"
        );
        assert_eq!(recovered["local_confirmed"], false);
        assert_eq!(recovered["peer_confirmed"], false);
        assert_eq!(
            call(&receiver, json!({"action":"receive","transfer_id":id})).0,
            409
        );
        assert!(!folder(&phone, id).join("received.json").exists());
        assert_eq!(
            fs::read(folder(&desktop, id).join("outgoing.json")).unwrap(),
            outgoing
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), content);
        confirm(&sender, &committed);
        confirm(&receiver, &recovered);
        let received = ok(&receiver, json!({"action":"receive","transfer_id":id}));
        let copy = PathBuf::from(received["document"]["path"].as_str().unwrap());
        let resources = fs::read_dir(copy.parent().unwrap().join("readmd-assets"))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(resources.len(), 1);
        assert_eq!(
            fs::read(resources[0].path()).unwrap(),
            b"retained pairing resource"
        );
        assert_eq!(
            read_record(&phone, id)["pending_pairings"]
                .as_array()
                .unwrap()
                .len(),
            1,
            "receipt compacts only proven-unused candidates"
        );
        ok(&sender, json!({"action":"stop","transfer_id":id}));
    }
}

#[test]
fn pairing_committed_before_lost_response_recovers_the_original_receipt_and_confirmations() {
    for legacy in [true, false] {
        let root = tempfile::tempdir().unwrap();
        let desktop = root.path().join("desktop");
        let phone = root.path().join("phone");
        let workspace = desktop.join("workspace");
        let sender = app(&desktop, &workspace);
        let receiver = app(&phone, &phone.join("workspace"));
        let file = workspace.join("current.md");
        fs::write(&file, "# durable handoff\n").unwrap();
        let opened = open(&sender, &file);
        let created = ok(
            &sender,
            json!({"action":"create","path":file,"content":"# durable handoff\n","base_revision":opened["revision"],"bind_ip":"127.0.0.1"}),
        );
        let id = created["transfer_id"].as_str().unwrap();
        let joined = ok(
            &receiver,
            json!({"action":"join","invitation":created["invitation"]}),
        );
        let initial_code = joined["verification_code"].clone();
        let initial_attempt = read_record(&desktop, id)["pairing_attempt_id"].clone();
        let pending = ok(&sender, json!({"action":"status","transfer_id":id}));
        confirm(&sender, &pending);
        // Rewind only the receiver's post-response writes. The candidate was
        // durable before send, while the sender already committed its binding.
        edit_record(&phone, id, |r| {
            r["state"] = json!("connecting");
            r["local_confirmed"] = json!(false);
            r["peer_confirmed"] = json!(false);
            r["error_code"] = json!("handoff_network_or_identity");
            if legacy {
                r.as_object_mut().unwrap().remove("pairing_attempt_id");
                r.as_object_mut().unwrap().remove("pending_pairings");
            } else {
                r["verification_code"] = json!("");
                r["pairing_attempt_id"] = json!("");
            }
        });
        if legacy {
            edit_record(&desktop, id, |r| {
                r.as_object_mut().unwrap().remove("pairing_attempt_id");
                r.as_object_mut().unwrap().remove("pending_pairings");
            });
        }
        let outgoing = fs::read(folder(&desktop, id).join("outgoing.json")).unwrap();
        drop(receiver);
        drop(sender);
        let sender = app(&desktop, &workspace);
        let receiver = app(&phone, &phone.join("workspace"));
        let resumed = ok(
            &sender,
            json!({"action":"resume","transfer_id":id,"bind_ip":"127.0.0.1"}),
        );
        let recovered = ok(
            &receiver,
            json!({"action":"join","invitation":resumed["invitation"]}),
        );
        assert_eq!(
            recovered["verification_code"], initial_code,
            "lost response must recover the committed comparison code"
        );
        assert_eq!(
            recovered["local_confirmed"], false,
            "rejoin never approves this device automatically"
        );
        assert_eq!(
            recovered["peer_confirmed"], true,
            "the sender's explicit approval survives idempotent recovery"
        );
        let sender_record = read_record(&desktop, id);
        assert_eq!(sender_record["verification_code"], initial_code);
        assert_eq!(sender_record["local_confirmed"], true);
        assert_eq!(sender_record["peer_confirmed"], false);
        if !legacy {
            assert_eq!(sender_record["pairing_attempt_id"], initial_attempt);
            assert_eq!(
                read_record(&phone, id)["pending_pairings"]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
        }
        assert_eq!(
            fs::read(folder(&desktop, id).join("outgoing.json")).unwrap(),
            outgoing
        );
        assert_eq!(
            call(&receiver, json!({"action":"receive","transfer_id":id})).0,
            409
        );
        assert!(!folder(&phone, id).join("received.json").exists());
        confirm(&receiver, &recovered);
        ok(&receiver, json!({"action":"receive","transfer_id":id}));
        let again = ok(
            &receiver,
            json!({"action":"join","invitation":resumed["invitation"]}),
        );
        assert_eq!(again["verification_code"], initial_code);
        assert_eq!(again["local_confirmed"], true);
        assert_eq!(again["peer_confirmed"], true);
        ok(&sender, json!({"action":"stop","transfer_id":id}));
    }
}

#[test]
fn encrypted_handoff_requires_both_confirmations_and_retains_reviewable_returns_after_restart() {
    let root = tempfile::tempdir().unwrap();
    let desktop = root.path().join("desktop");
    let phone = root.path().join("phone");
    let workspace = desktop.join("workspace");
    let sender = app(&desktop, &workspace);
    let receiver = app(&phone, &phone.join("workspace"));
    let file = workspace.join("观察记录.md");
    let staged = readmd_kernel::document_assets::stage(
        &sender.paths.data_dir,
        b"staged resource fixture",
        "暂存图",
        "png",
    )
    .unwrap();
    let original = format!(
        "# 观察记录\r\n\r\n![图](plot.png)\r\n![暂存图]({})\r\n",
        staged.reference
    );
    fs::write(&file, &original).unwrap();
    fs::write(workspace.join("plot.png"), b"explicit resource fixture").unwrap();
    fs::write(
        workspace.join("unrelated-secret.txt"),
        b"never share this sibling",
    )
    .unwrap();
    let before_open = call(
        &sender,
        json!({"action":"create","path":file,"content":original,"base_revision":"0".repeat(64),"bind_ip":"127.0.0.1"}),
    );
    assert_eq!(before_open.0, 403, "opening one document is required");
    let opened = open(&sender, &file);
    let created = ok(
        &sender,
        json!({"action":"create","path":file,"content":original,"base_revision":opened["revision"],"bind_ip":"127.0.0.1"}),
    );
    let id = created["transfer_id"].as_str().unwrap();
    let invitation = created["invitation"].clone();
    assert_eq!(created["state"], "waiting_peer");
    let serialized = fs::read_to_string(folder(&desktop, id).join("outgoing.json")).unwrap();
    assert!(!serialized.contains(workspace.to_str().unwrap()));
    assert!(!serialized.contains("unrelated-secret"));
    let joined = ok(&receiver, json!({"action":"join","invitation":invitation}));
    let pending = ok(&sender, json!({"action":"status","transfer_id":id}));
    assert_eq!(joined["verification_code"], pending["verification_code"]);
    assert_eq!(joined["identity_fingerprint"], pending["peer_fingerprint"]);
    assert_eq!(joined["peer_fingerprint"], pending["identity_fingerprint"]);
    assert_eq!(
        call(&receiver, json!({"action":"receive","transfer_id":id})).0,
        409
    );
    let local_only = confirm(&receiver, &joined);
    assert_eq!(local_only["peer_confirmed"], false);
    assert_eq!(
        call(&receiver, json!({"action":"receive","transfer_id":id})).0,
        409
    );
    assert!(
        !folder(&phone, id).join("received.json").exists(),
        "no plaintext before BOTH users confirm"
    );
    let wrong = call(
        &sender,
        json!({"action":"confirm","transfer_id":id,"verification_code":pending["verification_code"],"peer_fingerprint":"wrong"}),
    );
    assert_eq!(wrong.0, 422);
    assert_eq!(
        ok(&sender, json!({"action":"status","transfer_id":id}))["local_confirmed"],
        false
    );
    confirm(&sender, &pending);
    let received = ok(&receiver, json!({"action":"receive","transfer_id":id}));
    assert_eq!(received["local_confirmed"], true);
    assert_eq!(received["peer_confirmed"], true);
    let working = PathBuf::from(received["document"]["path"].as_str().unwrap());
    let received_text = fs::read_to_string(&working).unwrap();
    assert!(received_text.contains("readmd-assets/"));
    let resources = fs::read_dir(working.parent().unwrap().join("readmd-assets"))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(resources.len(), 2);
    let resource_bytes = resources
        .iter()
        .map(|entry| fs::read(entry.path()).unwrap())
        .collect::<Vec<_>>();
    assert!(resource_bytes
        .iter()
        .any(|bytes| bytes == b"explicit resource fixture"));
    assert!(resource_bytes
        .iter()
        .any(|bytes| bytes == b"staged resource fixture"));
    assert_eq!(fs::read_to_string(&file).unwrap(), original);

    // A TLS-only socket cannot reach even a whitelisted desktop route in plaintext.
    let port = invitation["port"].as_u64().unwrap() as u16;
    let mut socket = TcpStream::connect(("127.0.0.1", port)).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap();
    socket
        .write_all(b"GET /api/list?p=/ HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .unwrap();
    let _ = socket.shutdown(Shutdown::Write);
    let mut reply = Vec::new();
    let _ = socket.take(2048).read_to_end(&mut reply);
    assert!(!String::from_utf8_lossy(&reply).contains("200 OK"));
    assert!(!String::from_utf8_lossy(&reply).contains("never share"));
    let intruder_root = root.path().join("intruder");
    let intruder = app(&intruder_root, &intruder_root.join("workspace"));
    assert_ne!(
        call(&intruder, json!({"action":"join","invitation":invitation})).0,
        200,
        "a different mutual-TLS identity cannot rejoin"
    );
    assert!(!folder(&intruder_root, id).join("received.json").exists());
    let mut wrong_invitation = invitation.clone();
    wrong_invitation["sender_public_key"] =
        ok(&intruder, json!({"action":"info"}))["identity_fingerprint"].clone();
    assert_ne!(
        call(
            &receiver,
            json!({"action":"join","invitation":wrong_invitation})
        )
        .0,
        200,
        "malformed/mismatched pinned identity rejected"
    );

    // Simulate a crash after receive intent but before its completion marker.
    let receipt = folder(&phone, id).join("received-complete.json");
    fs::remove_file(&receipt).unwrap();
    fs::remove_file(&working).unwrap();
    fs::remove_file(resources[0].path()).unwrap();
    ok(&receiver, json!({"action":"receive","transfer_id":id}));
    assert_eq!(fs::read_to_string(&working).unwrap(), received_text);
    assert!(receipt.is_file());
    assert!(resources[0].path().is_file());
    fs::remove_file(&receipt).unwrap();
    fs::write(&working, "unknown surviving local edits").unwrap();
    assert_eq!(
        call(&receiver, json!({"action":"receive","transfer_id":id})).0,
        409
    );
    assert_eq!(
        fs::read_to_string(&working).unwrap(),
        "unknown surviving local edits",
        "partial receive recovery must not overwrite edits"
    );
    fs::write(&working, &received_text).unwrap();
    ok(&receiver, json!({"action":"receive","transfer_id":id}));

    fs::write(&file, "# changed independently on computer\n").unwrap();
    let phone_draft = format!("{received_text}\n手机修订，等待电脑审阅。\n");
    let return_id = uuid::Uuid::new_v4().to_string();
    let returned = ok(
        &receiver,
        json!({"action":"return","transfer_id":id,"return_id":return_id,"content":phone_draft}),
    );
    assert_eq!(returned["receipt"]["pending_review"], true);
    assert_eq!(returned["receipt"]["persisted"], true);
    let incoming = ok(&sender, json!({"action":"status","transfer_id":id}));
    assert_eq!(incoming["pending_returns"].as_array().unwrap().len(), 1);
    let returned_path = PathBuf::from(incoming["pending_returns"][0]["path"].as_str().unwrap());
    assert!(fs::read_to_string(&returned_path)
        .unwrap()
        .contains("手机修订"));
    assert_eq!(
        incoming["pending_returns"][0]["base_revision"],
        opened["revision"]
    );
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "# changed independently on computer\n",
        "receiving a return never saves to its original path"
    );
    fs::write(
        &returned_path,
        "desktop review edits must survive retransmit",
    )
    .unwrap();
    let again = ok(
        &receiver,
        json!({"action":"return","transfer_id":id,"return_id":return_id,"content":phone_draft}),
    );
    assert_eq!(again["receipt"], returned["receipt"]);
    assert_eq!(
        fs::read_to_string(&returned_path).unwrap(),
        "desktop review edits must survive retransmit"
    );
    // A crash before the durable return receipt may be retried, but unknown
    // surviving working bytes are not authorization to replace the draft.
    let server_receipt = folder(&desktop, id)
        .join("returns")
        .join(&return_id)
        .join("receipt.json");
    let saved_receipt = fs::read(&server_receipt).unwrap();
    fs::remove_file(&server_receipt).unwrap();
    assert_eq!(
        call(
            &receiver,
            json!({"action":"return","transfer_id":id,"return_id":return_id,"content":phone_draft})
        )
        .0,
        409
    );
    assert_eq!(
        fs::read_to_string(&returned_path).unwrap(),
        "desktop review edits must survive retransmit"
    );
    fs::write(&server_receipt, saved_receipt).unwrap();
    let local_draft = folder(&phone, id)
        .join("pending-returns")
        .join(&return_id)
        .join("draft.md");
    assert_eq!(call(&receiver,json!({"action":"return","transfer_id":id,"return_id":return_id,"content":"conflicting reused ID"})).0,409);
    assert_eq!(
        fs::read_to_string(&local_draft).unwrap(),
        phone_draft,
        "ID conflict preserves the old sender draft"
    );
    assert_eq!(
        fs::read_to_string(&returned_path).unwrap(),
        "desktop review edits must survive retransmit"
    );
    let safe_document: Value = serde_json::from_slice(
        &fs::read(
            folder(&phone, id)
                .join("pending-returns")
                .join(&return_id)
                .join("document.json"),
        )
        .unwrap(),
    )
    .unwrap();
    for attack in ["path", "digest"] {
        let bad_id = uuid::Uuid::new_v4().to_string();
        let pending = folder(&phone, id).join("pending-returns").join(&bad_id);
        fs::create_dir_all(&pending).unwrap();
        fs::write(pending.join("draft.md"), &phone_draft).unwrap();
        let mut damaged = safe_document.clone();
        if attack == "path" {
            damaged["name"] = json!("../escape.md");
        } else {
            damaged["assets"][0]["sha256"] = json!("0".repeat(64));
        }
        fs::write(
            pending.join("document.json"),
            serde_json::to_vec(&damaged).unwrap(),
        )
        .unwrap();
        assert_eq!(
            call(
                &receiver,
                json!({"action":"return","transfer_id":id,"return_id":bad_id,"content":phone_draft})
            )
            .0,
            422
        );
        assert_eq!(
            fs::read_to_string(pending.join("draft.md")).unwrap(),
            phone_draft,
            "invalid transfer keeps its sender draft"
        );
        assert!(!folder(&desktop, id).join("returns").join(bad_id).exists());
    }
    ok(&sender, json!({"action":"stop","transfer_id":id}));
    let pending_id = uuid::Uuid::new_v4().to_string();
    let failed = call(
        &receiver,
        json!({"action":"return","transfer_id":id,"return_id":pending_id,"content":phone_draft}),
    );
    assert_ne!(failed.0, 200);
    let unsent = folder(&phone, id)
        .join("pending-returns")
        .join(&pending_id)
        .join("draft.md");
    assert_eq!(fs::read_to_string(&unsent).unwrap(), phone_draft);
    let identity = created["identity_fingerprint"].clone();
    drop(sender);
    drop(receiver);
    let sender = app(&desktop, &workspace);
    let receiver = app(&phone, &phone.join("workspace"));
    let resumed = ok(
        &sender,
        json!({"action":"resume","transfer_id":id,"bind_ip":"127.0.0.1"}),
    );
    assert_eq!(resumed["identity_fingerprint"], identity);
    ok(
        &receiver,
        json!({"action":"join","invitation":resumed["invitation"]}),
    );
    let restored = ok(&receiver, json!({"action":"status","transfer_id":id}));
    assert!(restored["pending_sends"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["return_id"] == pending_id));
    assert_eq!(fs::read_to_string(&unsent).unwrap(), phone_draft);
    assert_eq!(
        fs::read_to_string(&returned_path).unwrap(),
        "desktop review edits must survive retransmit"
    );
    ok(&sender, json!({"action":"stop","transfer_id":id}));
}

#[test]
fn opening_a_document_does_not_grant_sibling_resources_or_changed_source() {
    let root = tempfile::tempdir().unwrap();
    let desktop = root.path().join("desktop");
    let sender = app(&desktop, &desktop.join("workspace"));
    let outside = root.path().join("single-file-authority");
    fs::create_dir(&outside).unwrap();
    let file = outside.join("single.md");
    let content = "![not authorized](sibling.png)\n";
    fs::write(&file, content).unwrap();
    fs::write(outside.join("sibling.png"), b"private sibling").unwrap();
    let opened = open(&sender, &file);
    let (status, failure) = call(
        &sender,
        json!({"action":"create","path":file,"content":content,"base_revision":opened["revision"],"bind_ip":"127.0.0.1"}),
    );
    assert_eq!(status, 403, "{failure}");
    assert_eq!(failure["error_code"], "handoff_asset_not_authorized");
    let id = failure["transfer_id"].as_str().unwrap();
    assert_eq!(
        fs::read_to_string(folder(&desktop, id).join("draft.md")).unwrap(),
        content
    );
    assert!(!folder(&desktop, id).join("outgoing.json").exists());
    fs::write(&file, "changed after opening").unwrap();
    assert_eq!(call(&sender,json!({"action":"create","path":file,"content":"draft preserved in UI","base_revision":opened["revision"],"bind_ip":"127.0.0.1"})).0,409);
    let (status, _) = call(
        &sender,
        json!({"action":"create","path":file,"content":"x".repeat(8*1024*1024+1),"base_revision":opened["revision"],"bind_ip":"127.0.0.1"}),
    );
    assert_eq!(status, 422);
    assert_eq!(fs::read_to_string(&file).unwrap(), "changed after opening");
}

#[test]
fn local_controls_require_app_token_and_do_not_return_private_identity() {
    let root = tempfile::tempdir().unwrap();
    let host = app(root.path(), &root.path().join("workspace"));
    let server = server::start_embedded(host.clone()).unwrap();
    let origin = format!("http://127.0.0.1:{}", server.port);
    let response = ureq::post(&format!("{origin}/api/mobile-handoff"))
        .set("Origin", &origin)
        .send_json(json!({"action":"info"}));
    assert!(matches!(response, Err(ureq::Error::Status(403, _))));
    let info = ok(&host, json!({"action":"info"}));
    assert!(info["identity_fingerprint"].is_string());
    let serialized = serde_json::to_string(&info).unwrap();
    assert!(!serialized.contains("PRIVATE"));
    assert!(!serialized.contains("seed"));
    assert!(!serialized.contains("pk8"));
    drop(server);
}

#[test]
fn valid_but_wrong_pinned_server_public_key_fails_the_actual_tls_handshake() {
    use base64::Engine as _;
    use sha2::Digest as _;
    use ureq::rustls::{
        self,
        pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer},
    };
    let root = tempfile::tempdir().unwrap();
    let desktop = root.path().join("desktop");
    let sender = app(&desktop, &desktop.join("workspace"));
    let phone = root.path().join("phone");
    let receiver = app(&phone, &phone.join("workspace"));
    let wrong = root.path().join("wrong");
    let other = app(&wrong, &wrong.join("workspace"));
    let source = desktop.join("workspace/current.md");
    fs::write(&source, "# intended document\n").unwrap();
    let opened = open(&sender, &source);
    let created = ok(
        &sender,
        json!({"action":"create","path":source,"content":"# intended document\n","base_revision":opened["revision"],"bind_ip":"127.0.0.1"}),
    );
    ok(&other, json!({"action":"info"}));
    let private = fs::read(wrong.join("data/mobile-handoff/identity.pk8")).unwrap();
    let key = rustls::crypto::ring::sign::any_supported_type(&PrivateKeyDer::Pkcs8(
        PrivatePkcs8KeyDer::from(private),
    ))
    .unwrap();
    let public = key.public_key().unwrap();
    let mut invitation = created["invitation"].clone();
    invitation["sender_public_key"] =
        json!(base64::engine::general_purpose::STANDARD.encode(public.as_ref()));
    invitation["sender_fingerprint"] =
        json!(format!("{:x}", sha2::Sha256::digest(public.as_ref())));
    let (status, failure) = call(&receiver, json!({"action":"join","invitation":invitation}));
    assert_eq!(status, 503, "{failure}");
    assert_eq!(failure["error_code"], "handoff_network_or_identity");
    let id = created["transfer_id"].as_str().unwrap();
    assert!(!folder(&phone, id).join("received.json").exists());
    assert_eq!(
        ok(&sender, json!({"action":"status","transfer_id":id}))["state"],
        "waiting_peer"
    );
    ok(&sender, json!({"action":"stop","transfer_id":id}));
}
