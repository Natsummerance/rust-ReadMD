#![cfg(feature = "mobile-ffi")]

use readmd_kernel::mobile_ffi::{readmd_kernel_free, readmd_kernel_start_private, readmd_kernel_stop};
use serde_json::{json, Value};
use std::ffi::{CStr, CString};
use std::fs;
use std::io::Read;
use std::path::Path;

struct MobileKernel {
    origin: String,
    token: String,
    authorization: String,
}

impl MobileKernel {
    fn start(data: &Path, assets: &Path) -> Self {
        let data = CString::new(data.to_str().unwrap()).unwrap();
        let assets = CString::new(assets.to_str().unwrap()).unwrap();
        let ptr = unsafe { readmd_kernel_start_private(data.as_ptr(), assets.as_ptr()) };
        assert!(!ptr.is_null());
        let started = unsafe { serde_json::from_slice::<Value>(CStr::from_ptr(ptr).to_bytes()) };
        unsafe { readmd_kernel_free(ptr) };
        let started = started.unwrap();
        assert_eq!(started["ok"], true, "mobile kernel failed to start");
        let origin = started["url"]
            .as_str()
            .unwrap()
            .trim_end_matches('/')
            .to_string();
        let password = started["password"].as_str().unwrap();
        use base64::Engine as _;
        let authorization = format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("readmd:{password}")));
        assert!(matches!(ureq::get(&origin).call(), Err(ureq::Error::Status(401, _))));
        let index = ureq::get(&origin).set("Authorization", &authorization).call().unwrap().into_string().unwrap();
        assert!(index.contains("<meta name=\"readmd-mobile-host\" content=\"1\">"));
        let (_, tail) = index
            .split_once("<meta name=\"readmd-app-token\" content=\"")
            .unwrap();
        let (token, _) = tail.split_once('"').unwrap();
        assert!(!token.is_empty());
        Self {
            origin,
            token: token.to_string(),
            authorization,
        }
    }

    fn open(&self, file: &Path) -> Value {
        ureq::get(&format!("{}/api/file", self.origin))
            .set("Authorization", &self.authorization)
            .query("p", file.to_str().unwrap())
            .call()
            .unwrap()
            .into_json()
            .unwrap()
    }

    fn history(&self, state: &Value, action: &str, edits: Value) -> Value {
        let (status, snapshot) = self.post(
            "/api/review",
            json!({
                "document_id":state["document_id"], "generation":state["generation"],
                "review_revision":state["review_revision"], "call_id":action, "action":action,
                "origin":"editor", "edits":edits
            }),
        );
        assert_eq!(status, 200, "{action}: {snapshot}");
        snapshot
    }

    fn post(&self, route: &str, data: Value) -> (u16, Value) {
        let response = ureq::post(&format!("{}{route}", self.origin))
            .set("Authorization", &self.authorization)
            .set("Origin", &self.origin)
            .set("X-ReadMD-App-Token", &self.token)
            .send_json(data);
        let response = match response {
            Ok(r) | Err(ureq::Error::Status(_, r)) => r,
            Err(e) => panic!("mobile HTTP request failed: {e}"),
        };
        (response.status(), response.into_json().unwrap())
    }
}

impl Drop for MobileKernel {
    fn drop(&mut self) {
        readmd_kernel_stop();
    }
}

#[test]
fn mobile_host_opens_saves_reopens_exports_and_protects_external_changes() {
    let root = tempfile::tempdir().unwrap();
    let assets = root.path().join("assets");
    fs::create_dir(&assets).unwrap();
    // Use the exact index served to the desktop reader, including its token bootstrap.
    fs::write(
        assets.join("index.html"),
        include_bytes!("../../../assets/index.html"),
    )
    .unwrap();
    fs::create_dir_all(assets.join("vendor/mathjax")).unwrap();
    fs::write(
        assets.join("vendor/marked.min.js"),
        include_bytes!("../../../assets/vendor/marked.min.js"),
    )
    .unwrap();
    fs::write(
        assets.join("vendor/mathjax/tex-svg.js"),
        include_bytes!("../../../assets/vendor/mathjax/tex-svg.js"),
    )
    .unwrap();
    let data = root.path().join("user");
    let docs = root.path().join("external");
    fs::create_dir_all(&docs).unwrap();
    let file = docs.join("实验记录😀.md");
    let old = "# 北窗记录\r\n\r\n第一段。\r\n";
    let edited = "# 北窗记录\r\n\r\n**桌面观察**与手机编辑。\r\n";
    let encoded = |body: &str| [b"\xef\xbb\xbf".as_slice(), body.as_bytes()].concat();
    fs::write(&file, encoded(old)).unwrap();
    let app = MobileKernel::start(&data, &assets);
    // Read after the kernel has filled the socket send buffer. A nonblocking
    // accepted socket used to truncate the UI bundle while still returning 200.
    let asset = vec![0x5a; 4 * 1024 * 1024];
    fs::write(assets.join("large.bin"), &asset).unwrap();
    let response = ureq::get(&format!("{}/assets/large.bin", app.origin)).set("Authorization", &app.authorization).call().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(80));
    let mut received = Vec::new();
    response.into_reader().read_to_end(&mut received).unwrap();
    assert_eq!(received.len(), asset.len());
    assert!(received == asset);
    let opened = app.open(&file);
    assert_eq!(fs::read(&file).unwrap(), encoded(old));
    assert!(opened["revision"].is_string() && opened["encoding"].is_string());
    let (status, saved) = app.post("/api/save", json!({
        "path":file, "content":edited, "encoding":opened["encoding"], "expected_revision":opened["revision"]
    }));
    assert_eq!((status, &saved["ok"]), (200, &Value::Bool(true)), "{saved}");
    assert_eq!(fs::read(&file).unwrap(), encoded(edited));
    let initial: Value = ureq::get(&format!("{}/api/session", app.origin))
        .set("Authorization", &app.authorization)
        .set("X-ReadMD-App-Token", &app.token)
        .call().unwrap().into_json().unwrap();
    let session = json!({"version":1,"tabs":[{"path":file,"name":"实验记录😀.md"}],"active":"实验记录😀.md"});
    let (status, stored) = app.post("/api/session", json!({"session":session,
        "expected_session_version":initial["session_version"],"call_id":"mobile-session-test"}));
    assert_eq!(status, 200, "{stored}");
    assert_eq!(stored["persisted"], true);
    drop(app);
    let app = MobileKernel::start(&data, &assets);
    let restored: Value = ureq::get(&format!("{}/api/session", app.origin))
        .set("Authorization", &app.authorization)
        .set("X-ReadMD-App-Token", &app.token)
        .call().unwrap().into_json().unwrap();
    assert_eq!(restored["session"], session);
    let reopened = app.open(&file);
    assert_eq!(reopened["revision"], saved["revision"]);
    assert!(reopened["content"]
        .as_str()
        .unwrap()
        .contains("**桌面观察**"));
    let (status, initial) = app.post("/api/review", json!({"action":"open", "path":file}));
    assert_eq!(status, 200);
    let changed = app.history(
        &initial,
        "edit",
        json!([{"from":0, "to":0, "insert":"新增段落。\n"}]),
    );
    assert!(changed["content"]
        .as_str()
        .unwrap()
        .starts_with("新增段落。"));
    let undone = app.history(&changed, "undo", Value::Null);
    assert_eq!(undone["content"], initial["content"]);
    let redone = app.history(&undone, "redo", Value::Null);
    assert_eq!(redone["content"], changed["content"]);
    assert_eq!(fs::read(&file).unwrap(), encoded(edited));

    let html = docs.join("读本.html");
    let (status, result) = app.post(
        "/api/export",
        json!({
            "format":"html", "content":reopened["content"], "out_path":html
        }),
    );
    assert_eq!((status, &result["ok"]), (200, &Value::Bool(true)));
    let artifact = fs::read_to_string(&html).unwrap();
    let markdown = artifact
        .split_once("id=\"md-source\">")
        .unwrap()
        .1
        .split_once("</script>")
        .unwrap()
        .0;
    assert_eq!(
        serde_json::from_str::<String>(markdown).unwrap(),
        reopened["content"]
    );
    assert!(artifact.contains(include_str!("../../../assets/vendor/marked.min.js").trim()));
    // A native/WebView runner can retain the actual export in its own fresh QA directory.
    if let Some(dir) = std::env::var_os("READMD_QA_ARTIFACT_DIR") {
        use std::io::Write;
        let mut out = fs::File::create_new(Path::new(&dir).join("article.html")).unwrap();
        out.write_all(artifact.as_bytes()).unwrap();
    }
    let incoming = docs.join("课堂资料.html");
    fs::write(
        &incoming,
        "<html><body><h1>课堂记录</h1><p>温度与湿度</p></body></html>",
    )
    .unwrap();
    let converted: Value = ureq::get(&format!("{}/api/convert", app.origin))
        .set("Authorization", &app.authorization)
        .query("p", incoming.to_str().unwrap())
        .call()
        .unwrap()
        .into_json()
        .unwrap();
    assert_eq!(converted["saved"], true, "{converted}");
    let converted_path = docs.join("课堂资料.md");
    let converted_text = fs::read_to_string(&converted_path).unwrap();
    assert!(converted_text.contains("# 课堂记录") && converted_text.contains("温度与湿度"));
    assert!(app.open(&converted_path)["content"]
        .as_str()
        .unwrap()
        .contains("温度与湿度"));

    let external = encoded("# 另一台设备改过的原件\r\n");
    fs::write(&file, &external).unwrap();
    let (status, rejected) = app.post("/api/save", json!({
        "path":file, "content":"过期草稿", "encoding":reopened["encoding"], "expected_revision":reopened["revision"]
    }));
    assert_eq!(status, 409, "conflicting save must stop: {rejected}");
    assert_eq!(fs::read(&file).unwrap(), external);
}
