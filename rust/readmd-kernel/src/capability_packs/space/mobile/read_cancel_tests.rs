use super::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

#[test]
fn cancellation_during_finish_stops_before_reading_the_whole_payload_and_retains_it() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().canonicalize().unwrap();
    let managed = data
        .join("capabilities")
        .join(crate::capability_store::PROTOCOL)
        .join("fonts");
    let staging = managed.join(format!("install-{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(staging.join("fonts")).unwrap();
    let body = vec![b'F'; 1024 * 1024];
    let lock = json!({"schema":1,"id":"fonts","version":crate::publication_fonts::VERSION,"platform":"universal","files":[
        {"path":"fonts/cancel.ttf","size":body.len(),"sha256":hash(&body)},
        {"path":"LICENSE","size":0,"sha256":hash(b"")},
        {"path":"NOTICE","size":0,"sha256":hash(b"")}
    ]});
    let original = data.join("original.md");
    let review = data.join("pending-review.md");
    fs::write(&original, b"original document").unwrap();
    fs::write(&review, b"pending review").unwrap();
    let mut admission = Admission::read(&data, &lock).unwrap();
    let mut output = admission
        .reserve_file(&staging, "fonts/cancel.ttf")
        .unwrap();
    output.write_all(&body).unwrap();
    let path = staging.join("fonts/cancel.ttf");
    let before = fs::metadata(&path).unwrap();

    // A cloned descriptor shares the production file's offset. Query it with
    // SEEK_CUR without moving it: this observes actual readback progress and
    // needs neither timing assumptions nor a production-only test hook.
    let observer = output.file.try_clone().unwrap();
    let first_check = AtomicBool::new(true);
    let read_at_cancellation = Arc::new(AtomicU64::new(0));
    let observed = read_at_cancellation.clone();
    let error = crate::speech::with_cancel(
        Arc::new(move || {
            if first_check.swap(false, Ordering::SeqCst) {
                return false;
            }
            let position = unsafe { libc::lseek(observer.as_raw_fd(), 0, libc::SEEK_CUR) };
            assert!(position >= 0);
            if position > 0 {
                observed.store(position as u64, Ordering::SeqCst);
                return true;
            }
            false
        }),
        || output.finish().unwrap_err(),
    );

    assert_eq!(error.code, "cancelled");
    assert_eq!(error.payload()["retained"], true);
    let read = read_at_cancellation.load(Ordering::SeqCst);
    assert!(read > 0, "cancellation must occur after readback starts");
    assert!(
        read < body.len() as u64,
        "cancelled readback consumed the entire payload"
    );
    let after = fs::metadata(&path).unwrap();
    assert_eq!((after.dev(), after.ino()), (before.dev(), before.ino()));
    assert_eq!(after.len(), body.len() as u64);
    assert_eq!(fs::read(&path).unwrap(), body);
    assert_eq!(fs::read(original).unwrap(), b"original document");
    assert_eq!(fs::read(review).unwrap(), b"pending review");
    assert!(Admission::read(&data, &lock)
        .unwrap()
        .reserve_file(&staging, "fonts/cancel.ttf")
        .is_err());
}
