use super::*;

fn request(source:&str,encoding:&str)->Value{
    json!({"content":source,"encoding":encoding,"revision":crate::document_transaction::revision(source),
        "line_ending":line_ending(source),"format":"markdown"})
}
fn encode(body:&Value,checked:&dyn Fn()->ApiResult<()>)->ApiResult<Value>{
    let get=|key:&str|body[key].as_str().ok_or_else(||error("copy_snapshot_invalid"));
    encode_text(get("content")?,get("encoding")?,get("revision")?,get("line_ending")?,get("format")?,checked)
}
fn raw_request(body:&Value)->Request{
    Request{method:"POST".into(),path:"/api/document/encode-copy".into(),query:Default::default(),
        headers:std::collections::HashMap::from([("content-type".into(),"application/octet-stream".into()),
            ("x-readmd-copy-encoding".into(),body["encoding"].as_str().unwrap().into()),
            ("x-readmd-copy-revision".into(),body["revision"].as_str().unwrap().into()),
            ("x-readmd-copy-line-ending".into(),body["line_ending"].as_str().unwrap().into()),
            ("x-readmd-copy-format".into(),body["format"].as_str().unwrap().into())]),
        body:body["content"].as_str().unwrap().as_bytes().to_vec()}
}
fn bytes(result:&Value)->Vec<u8>{STANDARD.decode(result["bytes_base64"].as_str().unwrap()).unwrap()}
#[test]
fn bom_legacy_encodings_and_every_line_ending_keep_the_frozen_text(){
    for encoding in ["utf-8","utf-8-sig","utf-16-le","utf-16-be","gb18030","gbk","big5","cp1252","latin-1","ascii"]{
        for source in ["no newline","a\nb\n","a\r\nb\r\n","a\rb\r","a\r\nb\nc\r"]{
            let result=encode(&request(source,encoding),&||Ok(())).unwrap();let actual=bytes(&result);
            assert_eq!(actual,crate::text_encoding::encode(source,encoding).unwrap());
            assert_eq!(result["size"],actual.len());assert_eq!(result["sha256"],digest(&actual));
            assert_eq!(result["revision"],crate::document_transaction::revision(source));
            assert!(round_trips(&actual,source,encoding));
        }
    }
    for (encoding,source) in [("utf-8-sig","中文😀\r\n"),("utf-16-le","中文😀\r"),("utf-16-be","中文😀\n"),
        ("gb18030","中文😀\r\n"),("gbk","中文\r\n"),("big5","繁體\n"),("cp1252","café €\r"),("latin-1","café\n")]{
        let result=encode(&request(source,encoding),&||Ok(())).unwrap();assert!(round_trips(&bytes(&result),source,encoding));
    }
    let result=encode(&request("\u{feff}body","utf-8-sig"),&||Ok(())).unwrap();
    assert_eq!(bytes(&result),b"\xef\xbb\xbf\xef\xbb\xbfbody"); // A real leading character is not stripped.
}
#[test]
fn aliases_are_canonical_and_mime_describes_the_actual_encoding(){
    for(label,canonical,charset)in[("UTF8-SIG","utf-8-sig","utf-8"),("utf_16","utf-16-le","utf-16le"),
        ("cp936","gbk","gbk"),("windows-1252","cp1252","windows-1252"),("ISO-8859-1","latin-1","iso-8859-1")]{
        let mut body=request("text\r\n",label);body["format"]=json!("text");
        let result=encode(&body,&||Ok(())).unwrap();assert_eq!(result["encoding"],canonical);
        assert_eq!(result["mime"],format!("text/plain;charset={charset}"));
    }
}
#[test]
fn encoding_failures_and_stale_revision_or_line_ending_return_no_artifact(){
    assert_eq!(encode(&request("😀","gbk"),&||Ok(())).unwrap_err().code,"encoding_unrepresentable");
    assert_eq!(encode(&request("text","unknown"),&||Ok(())).unwrap_err().code,"unsupported_encoding");
    let mut body=request("a\r\n","utf-8-sig");body["content"]=json!("new text");
    assert_eq!(encode(&body,&||Ok(())).unwrap_err().code,"copy_snapshot_changed");
    let mut body=request("a\r\n","utf-16-le");body["line_ending"]=json!("lf");
    assert_eq!(encode(&body,&||Ok(())).unwrap_err().code,"copy_snapshot_changed");
}
#[test]
fn input_and_encoded_output_are_both_bounded_including_bom(){
    {let text="a".repeat(MAX_BYTES+1);assert_eq!(encode(&request(&text,"utf-8"),&||Ok(())).unwrap_err().code,"copy_snapshot_budget");}
    // The UTF-16 body fits exactly; its mandatory BOM puts the artifact over.
    let text="a".repeat(MAX_BYTES/2);
    assert_eq!(encode(&request(&text,"utf-16-le"),&||Ok(())).unwrap_err().code,"copy_snapshot_budget");
}
#[test]
fn cancellation_before_and_after_encoding_cannot_return_bytes(){
    use std::sync::atomic::{AtomicUsize,Ordering};
    for stop in [0,1,2,3]{
        let calls=AtomicUsize::new(0);
        let result=encode(&request("中文\r\n","utf-16-be"),&||if calls.fetch_add(1,Ordering::SeqCst)>=stop{Err(error("cancelled"))}else{Ok(())});
        assert_eq!(result.unwrap_err().code,"cancelled");
    }
}
#[cfg(feature="mobile-ffi")]
#[test]
fn encoded_copies_reach_the_real_mobile_c_abi_reference_gate_without_utf8_reencoding(){
    for encoding in ["utf-8-sig","utf-16-le","utf-16-be","gb18030"]{
        let result=encode(&request("中文\r\n![图](images/p.png)\r\n",encoding),&||Ok(())).unwrap();let actual=bytes(&result);
        let pointer=unsafe{crate::mobile_ffi::readmd_kernel_import_references(actual.as_ptr(),actual.len(),None,std::ptr::null_mut())};
        assert!(!pointer.is_null());
        let parsed:Value=serde_json::from_slice(unsafe{std::ffi::CStr::from_ptr(pointer)}.to_bytes()).unwrap();
        unsafe{crate::mobile_ffi::readmd_kernel_free(pointer)};
        assert_eq!(parsed["ok"],true,"{encoding}: {parsed}");assert_eq!(parsed["relative_images"],json!([["images","p.png"]]));
    }
}
#[test]
fn real_api_encodes_a_draft_with_pending_review_without_accepting_or_touching_files(){
    let root=tempfile::tempdir().unwrap();let original=root.path().join("original.md");std::fs::write(&original,b"keep original\r\n").unwrap();
    let app=Arc::new(App::bootstrap(crate::paths::AppPaths::with_dirs(&root.path().join("data"),root.path(),root.path())).unwrap());
    let call=|path:&str,body:&Value|crate::server::call_in_process(&app,"POST",path,Some(body));
    let(_,opened)=call("/api/review",&json!({"action":"open","path":"draft:encoding-copy","content":"before\n"}));
    let(_,proposed)=call("/api/review",&json!({"action":"propose","document_id":opened["document_id"],"generation":opened["generation"],
        "revision":opened["revision"],"review_revision":opened["review_revision"],"call_id":"encoding-copy-propose","origin":"ai",
        "edits":[{"from":0,"to":6,"insert":"AI text"}]}));
    assert_eq!(proposed["changes"][0]["decision"],"pending","{proposed}");
    let(_,before)=call("/api/review",&json!({"action":"read","document_id":opened["document_id"]}));
    let source="AI text plus unsynced typing\r\n";let result=handle(&app,&raw_request(&request(source,"utf-16-le"))).unwrap();
    let result:Value=serde_json::from_slice(&result.body).unwrap();assert_eq!(bytes(&result),crate::text_encoding::encode(source,"utf-16-le").unwrap());
    let(_,after)=call("/api/review",&json!({"action":"read","document_id":opened["document_id"]}));
    assert_eq!(after,before);assert_eq!(std::fs::read(original).unwrap(),b"keep original\r\n");
}
#[test]
fn raw_transport_rejects_invalid_utf8_json_envelopes_and_unbounded_or_unknown_metadata(){
    let root=tempfile::tempdir().unwrap();let app=Arc::new(App::bootstrap(crate::paths::AppPaths::with_dirs(&root.path().join("data"),root.path(),root.path())).unwrap());
    for case in ["utf8","json","missing","long","path","review_session","accept_pending"]{
        let mut raw=raw_request(&request("text","utf-8"));
        match case{
            "utf8"=>raw.body=vec![0xff],
            "json"=>{raw.headers.insert("content-type".into(),"application/json".into());},
            "missing"=>{raw.headers.remove("x-readmd-copy-encoding");},
            "long"=>{raw.headers.insert("x-readmd-copy-encoding".into(),"a".repeat(65));},
            key=>{raw.headers.insert(format!("x-readmd-copy-{key}"),"true".into());},
        }
        assert_eq!(handle(&app,&raw).err().unwrap().code,"copy_snapshot_invalid","{case}");
    }
}
#[test]
fn raw_handler_accepts_near_exact_and_lf_dense_transport_limits_without_json_expansion(){
    let root=tempfile::tempdir().unwrap();let app=Arc::new(App::bootstrap(crate::paths::AppPaths::with_dirs(&root.path().join("data"),root.path(),root.path())).unwrap());
    for (source,encoding) in [("a".repeat(MAX_BYTES-3),"utf-8-sig"),("a".repeat(MAX_BYTES),"utf-8"),("\n".repeat(MAX_BYTES/2+1),"utf-8")]{
        let raw=raw_request(&request(&source,encoding));assert!(raw.body.len()<=MAX_BYTES);
        let response=handle(&app,&raw).unwrap();let result:Value=serde_json::from_slice(&response.body).unwrap();
        assert_eq!(result["size"],source.len()+usize::from(encoding=="utf-8-sig")*3);
        assert_eq!(result["sha256"],digest(&crate::text_encoding::encode(&source,encoding).unwrap()));
    }
}
#[test]
#[ignore="Requires loopback permission; run explicitly and preserve sandbox failures"]
fn real_http_raw_body_reaches_near_exact_and_lf_dense_32_mib_limits(){
    use std::{io::{Read,Write},net::TcpStream,time::Duration};
    let root=tempfile::tempdir().unwrap();let app=Arc::new(App::bootstrap(crate::paths::AppPaths::with_dirs(&root.path().join("data"),root.path(),root.path())).unwrap());
    let server=crate::server::start_embedded(app.clone()).expect("real HTTP loopback bind must be available");
    for (source,encoding) in [("a".repeat(MAX_BYTES-3),"utf-8-sig"),("a".repeat(MAX_BYTES),"utf-8"),("\n".repeat(MAX_BYTES/2+1),"utf-8")]{
        let mut stream=TcpStream::connect(("127.0.0.1",server.port)).unwrap();stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
        write!(stream,"POST /api/document/encode-copy HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: http://127.0.0.1:{}\r\nX-ReadMD-App-Token: {}\r\nContent-Type: application/octet-stream\r\nX-ReadMD-Copy-Encoding: {}\r\nX-ReadMD-Copy-Revision: {}\r\nX-ReadMD-Copy-Line-Ending: {}\r\nX-ReadMD-Copy-Format: markdown\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",server.port,server.port,app.app_token,encoding,crate::document_transaction::revision(&source),line_ending(&source),source.len()).unwrap();
        stream.write_all(source.as_bytes()).unwrap();let mut received=Vec::new();stream.read_to_end(&mut received).unwrap();
        let boundary=received.windows(4).position(|bytes|bytes==b"\r\n\r\n").unwrap();
        assert!(received.starts_with(b"HTTP/1.1 200"),"{}",String::from_utf8_lossy(&received[..boundary]));
        let result:Value=serde_json::from_slice(&received[boundary+4..]).unwrap();assert_eq!(result["ok"],true);
        assert_eq!(result["sha256"],digest(&crate::text_encoding::encode(&source,encoding).unwrap()));
    }
}
