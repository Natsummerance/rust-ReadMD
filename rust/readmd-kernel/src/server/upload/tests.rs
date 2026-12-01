use super::*;
use crate::{
    paths::AppPaths,
    server::{self, EmbeddedServer},
    App,
};
use serde_json::Value;
use std::{collections::HashSet, fs, sync::Arc};

struct Fixture {
    server: Option<EmbeddedServer>,
    app: Arc<App>,
    _root: tempfile::TempDir,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let base = fs::canonicalize(root.path()).unwrap();
        fs::create_dir(base.join("assets")).unwrap();
        let paths = AppPaths::with_dirs(
            &base.join("data"),
            &base.join("workspace"),
            &base.join("assets"),
        );
        let app = Arc::new(App::bootstrap(paths).unwrap());
        Self {
            server: None,
            app,
            _root: root,
        }
    }
    fn http() -> Self {
        let mut fixture = Self::new();
        fixture.server = Some(server::start_embedded(fixture.app.clone()).unwrap());
        fixture
    }
    fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.server.as_ref().unwrap().port)
    }
    fn upload(&self, query: &str, body: &[u8]) -> (u16, Value) {
        let response = ureq::post(&format!("{}/api/upload?{query}", self.origin()))
            .set("X-ReadMD-Token", &self.app.app_token)
            .set("Origin", &self.origin())
            .set("Connection", "close")
            .send_bytes(body);
        let response = match response {
            Ok(value) | Err(ureq::Error::Status(_, value)) => value,
            Err(error) => panic!("HTTP upload failed: {error}"),
        };
        (response.status(), response.into_json().unwrap())
    }
    fn uploaded(&self, name: &str, body: &[u8]) -> PathBuf {
        let query = format!(
            "name={}&ext=.{}",
            query(name),
            name.rsplit('.').next().unwrap()
        );
        let (status, value) = self.upload(&query, body);
        assert_eq!(status, 200, "{value}");
        assert_eq!(value.as_object().unwrap().len(), 1, "legacy response shape");
        let path = PathBuf::from(value["path"].as_str().unwrap());
        assert_eq!(path.file_name().unwrap(), name);
        assert_eq!(fs::read(&path).unwrap(), body);
        path
    }
}
fn query(value: &str) -> String {
    percent_encoding::utf8_percent_encode(value, percent_encoding::NON_ALPHANUMERIC).to_string()
}
fn entries(root: &Path) -> Vec<PathBuf> {
    if !root.exists() {
        return Vec::new();
    }
    let mut result = fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    result.sort();
    result
}

#[test]
fn same_name_http_uploads_keep_previous_markdown_and_convert_their_own_bytes() {
    let fixture = Fixture::http();
    let uploads = fixture.app.paths.uploads_dir();
    fs::create_dir_all(&uploads).unwrap();
    let old_source = uploads.join("同名表格.csv");
    let old_markdown = uploads.join("同名表格.md");
    fs::write(&old_source, b"legacy source").unwrap();
    fs::write(&old_markdown, b"edited prior Markdown").unwrap();
    let first = fixture.uploaded("同名表格.csv", "主题,分钟\r\n第一份,35\r\n".as_bytes());
    let second = fixture.uploaded("同名表格.csv", "主题,分钟\r\n第二份,28\r\n".as_bytes());
    assert_ne!(first, second);
    assert_ne!(first.parent(), second.parent());
    assert_eq!(fs::read(&old_source).unwrap(), b"legacy source");
    assert_eq!(fs::read(&old_markdown).unwrap(), b"edited prior Markdown");
    for (path, present, absent) in [(&first, "第一份", "第二份"), (&second, "第二份", "第一份")]
    {
        assert!(crate::convert::is_upload_path(
            path.to_str().unwrap(),
            &fixture.app.paths.data_dir
        ));
        let response = ureq::get(&format!(
            "{}/api/convert?p={}&preview=1",
            fixture.origin(),
            query(path.to_str().unwrap())
        ))
        .set("X-ReadMD-Token", &fixture.app.app_token)
        .set("Origin", &fixture.origin())
        .set("Connection", "close")
        .call()
        .unwrap();
        let value: Value = response.into_json().unwrap();
        assert_eq!(value["name"], "同名表格.csv");
        assert_eq!(value["engine"], "csv");
        let content = value["content"].as_str().unwrap();
        assert!(content.contains(present));
        assert!(!content.contains(absent));
        assert_eq!(value["saved"], false);
        assert!(!path.with_extension("md").exists());
    }
    assert_eq!(
        fs::read(&first).unwrap(),
        "主题,分钟\r\n第一份,35\r\n".as_bytes()
    );
    assert_eq!(fs::read(&old_markdown).unwrap(), b"edited prior Markdown");
}

#[test]
fn parallel_http_markdown_uploads_never_replace_each_other_or_existing_files() {
    let fixture = Fixture::http();
    let old = fixture.app.paths.uploads_dir().join("note.md");
    fs::create_dir_all(old.parent().unwrap()).unwrap();
    fs::write(&old, b"existing edited Markdown").unwrap();
    let paths = std::thread::scope(|scope| {
        let tasks = (0..8)
            .map(|number| {
                let fixture = &fixture;
                scope.spawn(move || {
                    let body = format!("# independent {number}\n中文正文\n");
                    (fixture.uploaded("note.md", body.as_bytes()), body)
                })
            })
            .collect::<Vec<_>>();
        tasks
            .into_iter()
            .map(|task| task.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(
        paths
            .iter()
            .map(|(path, _)| path)
            .collect::<HashSet<_>>()
            .len(),
        8
    );
    for (path, body) in paths {
        assert_eq!(fs::read_to_string(path).unwrap(), body);
    }
    assert_eq!(fs::read(&old).unwrap(), b"existing edited Markdown");
}

#[test]
fn http_upload_name_validation_and_sanitizing_cannot_escape_or_delete_existing_paths() {
    let fixture = Fixture::http();
    let uploads = fixture.app.paths.uploads_dir();
    fs::create_dir_all(&uploads).unwrap();
    let old = fixture.app.paths.data_dir.join("outside.md");
    fs::write(&old, b"outside remains").unwrap();
    let before = entries(&uploads);
    for query in [
        "name=..&ext=.md",
        "name=.%00.md&ext=.md",
        "name=bad%0A.md&ext=.md",
        "name=AUX.txt&ext=.txt",
        "name=ok.md&ext=..%2F..%2Fescape",
        "name=ok.md&ext=.md%00",
    ] {
        let (status, _) = fixture.upload(query, b"refused");
        assert_eq!(status, 400, "{query}");
        assert_eq!(entries(&uploads), before);
    }
    let (status, _) = fixture.upload("name=note.md&ext=.md", b"");
    assert_eq!(status, 400);
    assert_eq!(entries(&uploads), before);
    let (status, value) = fixture.upload("name=..%2Foutside.md&ext=.md", b"safe imported copy");
    assert_eq!(status, 200);
    let path = PathBuf::from(value["path"].as_str().unwrap());
    assert!(path.starts_with(&uploads));
    assert_eq!(path.file_name().unwrap(), ".._outside.md");
    assert_eq!(fs::read(path).unwrap(), b"safe imported copy");
    assert_eq!(fs::read(&old).unwrap(), b"outside remains");
    let (status, value) = fixture.upload("ext=.txt", b"unnamed data");
    assert_eq!(status, 200);
    let path = PathBuf::from(value["path"].as_str().unwrap());
    assert_eq!(path.file_name().unwrap(), "document.txt");
    assert_eq!(fs::read(path).unwrap(), b"unnamed data");
}

#[test]
fn failed_partial_write_retains_its_stage_and_preserves_previous_uploads() {
    let fixture = Fixture::new();
    let uploads = fixture.app.paths.uploads_dir();
    fs::create_dir_all(&uploads).unwrap();
    let previous = uploads.join("note.md");
    fs::write(&previous, b"previous upload").unwrap();
    let body = b"first part and remaining data";
    let failed = store_with(
        &fixture.app.paths.data_dir,
        "note.md",
        body,
        |_, file, written| {
            write_body(file, &body[..10], written)?;
            file.sync_all()?;
            Err(io::Error::other("injected storage failure"))
        },
    )
    .unwrap_err();
    assert_eq!(fs::read(&previous).unwrap(), b"previous upload");
    let retained = failed
        .retained
        .expect("partial-file failures must report retention");
    assert_eq!(fs::read(retained.join("note.md")).unwrap(), &body[..10]);
}

#[test]
fn failed_upload_retains_a_replacement_file_and_the_moved_original() {
    let fixture = Fixture::new();
    let body = b"this upload";
    let mut replacement = None;
    let failed = store_with(
        &fixture.app.paths.data_dir,
        "note.md",
        body,
        |path, file, written| {
            write_body(file, body, written)?;
            file.sync_all()?;
            let moved = path.with_file_name("original-upload.md");
            fs::rename(path, &moved)?;
            fs::write(path, b"foreign replacement")?;
            replacement = Some((path.to_path_buf(), moved));
            Err(io::Error::other("failure after replacement"))
        },
    )
    .unwrap_err();
    assert!(failed.retained.is_some());
    let (foreign, original) = replacement.unwrap();
    assert_eq!(fs::read(foreign).unwrap(), b"foreign replacement");
    assert_eq!(fs::read(original).unwrap(), body);
}

#[test]
fn failed_upload_retains_foreign_changes_to_the_same_file_identity() {
    let fixture = Fixture::new();
    let mut changed = None;
    let failed = store_with(
        &fixture.app.paths.data_dir,
        "note.md",
        b"original upload",
        |path, file, written| {
            write_body(file, b"original upload", written)?;
            file.write_all(b" foreign edit")?;
            file.sync_all()?;
            changed = Some(path.to_path_buf());
            Err(io::Error::other("failure after foreign modification"))
        },
    )
    .unwrap_err();
    assert!(failed.retained.is_some());
    assert_eq!(
        fs::read(changed.unwrap()).unwrap(),
        b"original upload foreign edit"
    );
}

#[cfg(unix)]
#[test]
fn symlinked_upload_roots_are_rejected_without_touching_either_target() {
    use std::os::unix::fs::symlink;
    let fixture = Fixture::http();
    let uploads = fixture.app.paths.uploads_dir();
    if uploads.exists() {
        fs::remove_dir(&uploads).unwrap();
    }
    for target in [
        fixture.app.paths.data_dir.join("other-private"),
        fixture._root.path().join("outside-data"),
    ] {
        fs::create_dir(&target).unwrap();
        let existing = target.join("note.md");
        fs::write(&existing, b"other files remain").unwrap();
        symlink(&target, &uploads).unwrap();
        let (status, _) = fixture.upload("name=note.md&ext=.md", b"must not write here");
        assert_eq!(status, 500);
        assert_eq!(fs::read(&existing).unwrap(), b"other files remain");
        assert_eq!(entries(&target), vec![existing]);
        fs::remove_file(&uploads).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn directory_replacement_cannot_redirect_an_anchored_create_or_failure_cleanup() {
    use std::os::unix::fs::symlink;
    let fixture = Fixture::new();
    let outside = fixture._root.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let sentinel = outside.join("note.md");
    fs::write(&sentinel, b"foreign bytes").unwrap();
    let root = Directory::open(&fixture.app.paths.data_dir).unwrap();
    let uploads = root.child("uploads", false).unwrap();
    let stage = uploads.child("owned-test-stage", true).unwrap();
    let moved = uploads.path().join("retained-owned-stage");
    fs::rename(stage.path(), &moved).unwrap();
    symlink(&outside, stage.path()).unwrap();
    let mut file = stage.create_file("other.md").unwrap();
    file.write_all(b"only in owned directory").unwrap();
    file.sync_all().unwrap();
    assert!(!stage.still_named());
    assert_eq!(
        fs::read(moved.join("other.md")).unwrap(),
        b"only in owned directory"
    );
    assert!(!outside.join("other.md").exists());
    assert_eq!(fs::read(&sentinel).unwrap(), b"foreign bytes");
    let mut paths = None;
    let failed = store_with(
        &fixture.app.paths.data_dir,
        "note.md",
        b"owned bytes",
        |path, file, written| {
            write_body(file, b"owned bytes", written)?;
            let dir = path.parent().unwrap();
            let renamed = dir.with_extension("retained");
            fs::rename(dir, &renamed)?;
            symlink(&outside, dir)?;
            paths = Some((dir.to_path_buf(), renamed));
            Err(io::Error::other("failure after directory replacement"))
        },
    )
    .unwrap_err();
    assert!(failed.retained.is_some());
    let (foreign, owned) = paths.unwrap();
    assert!(foreign.is_symlink());
    assert_eq!(fs::read(owned.join("note.md")).unwrap(), b"owned bytes");
    assert_eq!(fs::read(&sentinel).unwrap(), b"foreign bytes");
}

#[cfg(unix)]
#[test]
fn empty_directory_rollback_does_not_adopt_a_replacement_parent() {
    let fixture = Fixture::new();
    let root = Directory::open(&fixture.app.paths.data_dir).unwrap();
    let uploads = root.child("uploads", false).unwrap();
    let parent = uploads.child("owned-parent", true).unwrap();
    let stage = parent.child("empty-stage", true).unwrap();
    let witness = stage.witness().unwrap();
    let parent_witness = parent.witness().unwrap();
    let moved = uploads.path().join("moved-parent");
    fs::rename(parent.path(), &moved).unwrap();
    fs::create_dir(parent.path()).unwrap();
    let foreign_entry = parent.path().join("empty-stage");
    fs::rename(moved.join("empty-stage"), &foreign_entry).unwrap();
    assert!(!crate::task_workspace::remove_empty_upload_directory(
        &foreign_entry,
        &witness,
        &parent_witness,
    )
    .unwrap());
    assert!(foreign_entry.is_dir());
    assert!(stage.path().is_dir());
    assert!(!stage.still_named());
}

#[cfg(unix)]
#[test]
fn failure_never_unlinks_same_inode_bytes_changed_after_the_write_handle_closes() {
    use std::os::unix::fs::MetadataExt;
    let fixture = Fixture::new();
    let mut changed = None;
    let failed = store_with_failure_hook(
        &fixture.app.paths.data_dir,
        "note.md",
        b"upload prefix",
        |_, file, written| {
            write_body(file, b"upload prefix", written)?;
            file.sync_all()?;
            Err(io::Error::other("injected post-write failure"))
        },
        |path| {
            let before = fs::metadata(path).unwrap();
            // This opens only after the request's writable handle has closed, at
            // the former content-check-to-unlink window. Keep the same inode.
            fs::OpenOptions::new()
                .write(true)
                .truncate(true)
                .open(path)
                .unwrap()
                .write_all(b"new external bytes")
                .unwrap();
            let after = fs::metadata(path).unwrap();
            assert_eq!((before.dev(), before.ino()), (after.dev(), after.ino()));
            changed = Some(path.to_path_buf());
        },
    )
    .unwrap_err();
    assert!(failed.retained.is_some());
    assert_eq!(fs::read(changed.unwrap()).unwrap(), b"new external bytes");
}

#[cfg(unix)]
#[test]
fn trusted_host_data_aliases_keep_working_without_allowing_upload_root_links() {
    use std::os::unix::fs::symlink;
    let fixture = Fixture::new();
    let alias = fixture._root.path().join("host-data-alias");
    symlink(&fixture.app.paths.data_dir, &alias).unwrap();
    let path = store(&alias, "中文表格.csv", "标题,数值\n正常,1\n".as_bytes()).unwrap();
    assert_eq!(path.file_name().unwrap(), "中文表格.csv");
    assert!(path.starts_with(&fixture.app.paths.uploads_dir()));
    assert_eq!(fs::read(path).unwrap(), "标题,数值\n正常,1\n".as_bytes());
}
