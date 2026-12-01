use super::*;
use base64::Engine;

fn app(root:&Path)->Arc<App>{
    // Use real bundled offline runtimes, copied into this test's private root.
    // Fault injection must never change application assets used by other tests.
    let shipped=Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/vendor");
    let assets=root.join("assets");
    for relative in ["marked.min.js","mathjax/tex-svg.js"]{
        let destination=assets.join(relative);fs::create_dir_all(destination.parent().unwrap()).unwrap();
        fs::copy(shipped.join(relative),destination).unwrap();
    }
    Arc::new(App::bootstrap(crate::paths::AppPaths::with_dirs(&root.join("data"),root,&assets)).unwrap())
}
fn api(app:&Arc<App>,body:&Value)->(u16,Value){
    crate::server::call_in_process(app,"POST","/api/export/snapshot",Some(body))
}
fn open(app:&Arc<App>,source:&Path)->Value{
    let route=format!("/api/file?p={}",percent_encoding::utf8_percent_encode(&source.to_string_lossy(),percent_encoding::NON_ALPHANUMERIC));
    assert_eq!(crate::server::call_in_process(app,"GET",&route,None).0,200);
    let(status,review)=crate::server::call_in_process(app,"POST","/api/review",Some(&json!({"action":"open","path":source})));
    assert_eq!(status,200,"{review}");review
}
fn prepare(app:&Arc<App>,review:&Value,format:&str)->Value{
    let(status,result)=api(app,&json!({"action":"prepare","document_id":review["document_id"],
        "generation":review["generation"],"review_revision":review["review_revision"],
        "format":format,"options":{},"suggested_name":"Article.md","call_id":uuid::Uuid::new_v4().to_string()}));
    assert_eq!(status,200,"{result}");result
}
fn propose(app:&Arc<App>,review:&Value)->Value{
    app.review.handle(&json!({"action":"propose","document_id":review["document_id"],
        "generation":review["generation"],"review_revision":review["review_revision"],
        "origin":"ai","call_id":uuid::Uuid::new_v4().to_string(),
        "edits":[{"from":0,"to":0,"insert":"Later pending proposal.\n\n"}]})).unwrap();
    read_review(app,review)
}
fn read_review(app:&Arc<App>,review:&Value)->Value{
    app.review.handle(&json!({"action":"read","document_id":review["document_id"]})).unwrap()
}
fn request(snapshot:&Value)->Value{
    json!({"action":"artifact","snapshot_id":snapshot["snapshot_id"],"task_id":uuid::Uuid::new_v4().to_string()})
}
fn no_temporary_artifacts(app:&App){
    assert!(!fs::read_dir(&app.paths.data_dir).unwrap().any(|entry|
        entry.unwrap().file_name().to_string_lossy().starts_with("export-artifact-")));
}
fn scenario()->(tempfile::TempDir,Arc<App>,PathBuf,Value,Value){
    let dir=tempfile::tempdir().unwrap();let runtime=app(dir.path());let source=dir.path().join("Article.md");
    fs::write(&source,"# Frozen title\n\nFrozen body with $x^2$.\n").unwrap();
    let review=open(&runtime,&source);let snapshot=prepare(&runtime,&review,"html");
    (dir,runtime,source,review,snapshot)
}

#[test]
fn html_copy_noscript_uses_the_actual_embedded_relative_png_projection(){
    let dir=tempfile::tempdir().unwrap();let runtime=app(dir.path());let source=dir.path().join("Chinese-English.md");
    let original="# 中文首屏 English\n\n安全正文 with $x^2$.\n\n![相对图片](relative.png)\n";
    let image=base64::engine::general_purpose::STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aXioAAAAASUVORK5CYII=").unwrap();
    fs::write(&source,original).unwrap();fs::write(dir.path().join("relative.png"),&image).unwrap();
    let review=open(&runtime,&source);let snapshot=prepare(&runtime,&review,"html");
    let frozen_before=service(&runtime).get(snapshot["snapshot_id"].as_str().unwrap()).unwrap();
    // A later live-resource change must not affect either rendering branch.
    fs::write(dir.path().join("relative.png"),b"changed after freeze").unwrap();
    let(status,result)=api(&runtime,&request(&snapshot));assert_eq!(status,200,"{result}");
    let bytes=base64::engine::general_purpose::STANDARD.decode(result["bytes_base64"].as_str().unwrap()).unwrap();
    let html=String::from_utf8(bytes).unwrap();
    let start=html.find("<noscript data-readmd-mobile-fallback=\"1\">").unwrap();
    let end=start+html[start..].find("</noscript>").unwrap();let fallback=&html[start..end];
    let expected=format!("data:image/png;base64,{}",base64::engine::general_purpose::STANDARD.encode(&image));
    assert!(fallback.contains("<h1>中文首屏 English</h1>"));assert!(fallback.contains("安全正文"));
    assert!(fallback.contains(&format!("src=\"{expected}\"")),"relative PNG must be an embedded static img, not a placeholder");
    assert!(fallback.contains("<code>$x^2$</code>"));assert!(fallback.contains("untypeset source"));
    assert!(!fallback.contains("<script"));assert!(!fallback.contains("changed after freeze"));
    assert!(html.contains("marked.parse(md, { gfm: true, breaks: true })"));assert!(html.contains("MathJax.typesetPromise"));
    assert_eq!(service(&runtime).get(snapshot["snapshot_id"].as_str().unwrap()).unwrap(),frozen_before);
    assert_eq!(fs::read_to_string(&source).unwrap(),original);assert_eq!(read_review(&runtime,&review),review);
    no_temporary_artifacts(&runtime);
}

#[test]
fn html_copy_is_the_real_offline_artifact_and_never_accepts_newer_pending_changes(){
    let dir=tempfile::tempdir().unwrap();let runtime=app(dir.path());let source=dir.path().join("Article.md");
    let original="# Frozen article\n\nOriginal prose.\n\n![Figure][picture]\n\n[picture]: figure.svg \"Owned picture\"\n\n<img src=\"figure.svg\" alt=\"HTML picture\">\n\n<div style=\"background-image:url(figure.svg)\">CSS picture</div>\n";
    let image=b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"20\" height=\"20\"><path d=\"M0 0h20v20H0z\" fill=\"red\"/></svg>";
    fs::write(&source,original).unwrap();fs::write(dir.path().join("figure.svg"),image).unwrap();
    let review=open(&runtime,&source);let snapshot=prepare(&runtime,&review,"html");
    let before=service(&runtime).get(snapshot["snapshot_id"].as_str().unwrap()).unwrap();
    let later=propose(&runtime,&review);
    fs::write(&source,"External disk content stays untouched.").unwrap();
    fs::write(dir.path().join("figure.svg"),b"later invalid image").unwrap();
    let(status,result)=api(&runtime,&request(&snapshot));assert_eq!(status,200,"{result}");
    assert_eq!(result["ok"],true);assert_eq!(result["artifact_only"],true);assert_eq!(result["exported_copy"],true);
    assert_eq!(result["snapshot_id"],snapshot["snapshot_id"]);assert_eq!(result["format"],"html");
    assert_eq!(result["mime"],"text/html;charset=utf-8");assert_eq!(result["encoding"],"base64");
    let bytes=base64::engine::general_purpose::STANDARD.decode(result["bytes_base64"].as_str().unwrap()).unwrap();
    assert_eq!(result["size"].as_u64(),Some(bytes.len()as u64));assert_eq!(result["sha256"],hash(&bytes));
    assert!(bytes.len()<=32*1024*1024);
    let html=String::from_utf8(bytes.clone()).unwrap();assert!(html.starts_with("<!DOCTYPE html>"));
    assert!(html.contains("Frozen article"));assert!(html.contains("Original prose."));
    assert!(!html.contains("Later pending proposal"));assert!(!html.contains("External disk content"));
    let image_uri=format!("data:image/svg+xml;base64,{}",base64::engine::general_purpose::STANDARD.encode(image));
    assert!(html.matches(&image_uri).count()>=3,"Markdown, raw HTML and CSS each retain the frozen image");
    assert!(html.contains("marked"));assert!(html.contains("MathJax"));assert!(!html.contains("<script src="));
    assert!(!html.contains(&dir.path().to_string_lossy().to_string()));
    for key in ["path","output","review","review_receipt","target","app_token"]{assert!(result.get(key).is_none(),"{key}");}
    let frozen=service(&runtime).load(snapshot["snapshot_id"].as_str().unwrap()).unwrap();
    let comparison=dir.path().join("expected.html");render_html_artifact(&runtime,&frozen,&comparison).unwrap();
    assert_eq!(fs::read(comparison).unwrap(),bytes,"Copy action uses the existing complete HTML writer");
    assert_eq!(read_review(&runtime,&review),later);assert_eq!(later["changes"][0]["decision"],"pending");
    assert_eq!(service(&runtime).get(snapshot["snapshot_id"].as_str().unwrap()).unwrap(),before);
    assert_eq!(fs::read_to_string(source).unwrap(),"External disk content stays untouched.");
    no_temporary_artifacts(&runtime);
}

#[test]
fn html_copy_rejects_frozen_pending_changes_and_client_override_fields(){
    let(_dir,runtime,source,review,clean)=scenario();let pending=propose(&runtime,&review);
    let snapshot=prepare(&runtime,&pending,"html");let(status,result)=api(&runtime,&request(&snapshot));
    assert_eq!(status,409);assert_eq!(result["error_code"],"export_snapshot_consent_required");
    assert_eq!(read_review(&runtime,&review),pending);
    for(key,value)in [("accept_pending",json!(true)),("out_path",json!(source)),("content",json!("spoofed")),("format",json!("html"))]{
        let mut body=request(&clean);body[key]=value;let(status,result)=api(&runtime,&body);
        assert_eq!(status,422,"{key}: {result}");assert_eq!(result["error_code"],"export_snapshot_invalid_request");
    }
    no_temporary_artifacts(&runtime);
}

#[test]
fn html_copy_cap_rejects_a_32_mib_plus_one_artifact_without_changing_review(){
    let(_dir,runtime,source,review,snapshot)=scenario();let original=fs::read(&source).unwrap();let later=propose(&runtime,&review);
    assert_eq!(MAX_COPY_ARTIFACT_BYTES,32*1024*1024);
    let error=artifact_with_renderer(&runtime,&request(&snapshot),|app,frozen,output|{
        let rendered=render_html_artifact(app,frozen,output)?;
        fs::OpenOptions::new().write(true).open(output).unwrap().set_len((32*1024*1024+1)as u64).unwrap();Ok(rendered)
    }).unwrap_err();
    assert_eq!(error.status,413);assert_eq!(error.code,"export_snapshot_budget");
    assert_eq!(read_review(&runtime,&review),later);assert_eq!(fs::read(source).unwrap(),original);
    assert_eq!(service(&runtime).get(snapshot["snapshot_id"].as_str().unwrap()).unwrap()["state"],"prepared");
    no_temporary_artifacts(&runtime);
}

#[test]
fn html_copy_cancel_after_real_render_keeps_snapshot_and_all_pending_drafts(){
    let(_dir,runtime,source,review,snapshot)=scenario();let original=fs::read(&source).unwrap();let later=propose(&runtime,&review);
    let body=request(&snapshot);let task=body["task_id"].as_str().unwrap().to_string();
    let result=artifact_with_renderer(&runtime,&body,|app,frozen,output|{
        let rendered=render_html_artifact(app,frozen,output)?;
        assert_eq!(crate::cancel::cancel(&task),crate::cancel::CancelState::Cancelling);Ok(rendered)
    }).unwrap();
    assert_eq!(result,json!({"ok":false,"canceled":true,"error_code":"cancelled"}));
    assert_eq!(read_review(&runtime,&review),later);assert_eq!(fs::read(source).unwrap(),original);
    assert_eq!(service(&runtime).get(snapshot["snapshot_id"].as_str().unwrap()).unwrap()["state"],"prepared");
    assert_eq!(crate::cancel::cancel(&task),crate::cancel::CancelState::Unknown);
    no_temporary_artifacts(&runtime);
}

#[test]
fn html_copy_preserves_explicit_renderer_cancellation_without_a_guard_cancel(){
    for outcome in ["ok-canceled","failed-canceled","cancelled-error"]{
        let(_dir,runtime,source,review,snapshot)=scenario();let original=fs::read(&source).unwrap();let later=propose(&runtime,&review);
        let result=artifact_with_renderer(&runtime,&request(&snapshot),|app,frozen,output|{
            let mut rendered=render_html_artifact(app,frozen,output)?;
            if outcome=="cancelled-error"{return Err("cancelled".into());}
            rendered.ok=outcome=="ok-canceled";rendered.canceled=Some(true);Ok(rendered)
        }).unwrap();
        assert_eq!(result,json!({"ok":false,"canceled":true,"error_code":"cancelled"}),"{outcome}");
        assert_eq!(read_review(&runtime,&review),later);assert_eq!(fs::read(source).unwrap(),original);
        let meta=service(&runtime).get(snapshot["snapshot_id"].as_str().unwrap()).unwrap();
        assert_eq!(meta["state"],"prepared");assert!(meta.get("output").is_none());assert!(meta.get("receipt").is_none());
        no_temporary_artifacts(&runtime);
    }
}

#[test]
fn html_copy_render_failure_does_not_expose_diagnostics_or_clear_pending_drafts(){
    let(_dir,runtime,_source,review,snapshot)=scenario();let later=propose(&runtime,&review);
    let error=artifact_with_renderer(&runtime,&request(&snapshot),|_,_,_|Err("Private render failure at /secret/draft; token=private".into())).unwrap_err();
    assert_eq!(error.code,"export_snapshot_render_failed");assert!(error.detail.is_none());
    assert_eq!(read_review(&runtime,&review),later);
    assert_eq!(service(&runtime).get(snapshot["snapshot_id"].as_str().unwrap()).unwrap()["state"],"prepared");
    no_temporary_artifacts(&runtime);
}

#[test]
fn html_copy_checks_frozen_runtime_resource_hashes_before_and_after_render(){
    for during_render in [false,true]{
        let(_dir,runtime,_source,review,snapshot)=scenario();let later=propose(&runtime,&review);
        let frozen=service(&runtime).load(snapshot["snapshot_id"].as_str().unwrap()).unwrap();
        let asset=frozen.assets_dir.join("marked.min.js");
        if !during_render{fs::write(&asset,b"tampered offline renderer").unwrap();}
        let error=artifact_with_renderer(&runtime,&request(&snapshot),|app,frozen,output|{
            let rendered=render_html_artifact(app,frozen,output)?;
            fs::write(&asset,b"tampered after render").unwrap();Ok(rendered)
        }).unwrap_err();
        assert_eq!(error.code,"export_snapshot_resource_changed");
        assert_eq!(read_review(&runtime,&review),later);no_temporary_artifacts(&runtime);
    }
}

#[test]
fn html_copy_validates_application_runtime_identity_after_the_real_renderer(){
    let(_dir,runtime,_source,review,snapshot)=scenario();let later=propose(&runtime,&review);
    let error=artifact_with_renderer(&runtime,&request(&snapshot),|app,frozen,output|{
        let rendered=render_html_artifact(app,frozen,output)?;
        let root=app.paths.assets_dir.join("engines/resvg").join(crate::capability_packs::platform());fs::create_dir_all(&root).unwrap();
        fs::write(root.join(if cfg!(windows){"resvg.exe"}else{"resvg"}),b"changed application runtime").unwrap();
        fs::write(root.join("lock.json"),b"{}").unwrap();Ok(rendered)
    }).unwrap_err();
    assert_eq!(error.code,"export_snapshot_runtime_changed");assert_eq!(read_review(&runtime,&review),later);
    no_temporary_artifacts(&runtime);
}

#[test]
fn html_copy_refuses_other_formats_discarded_snapshots_and_incomplete_figures(){
    let(_dir,runtime,_source,review,snapshot)=scenario();
    let pdf=prepare(&runtime,&review,"pdf");let(status,result)=api(&runtime,&request(&pdf));
    assert_eq!(status,422);assert_eq!(result["error_code"],"unsupported_format");
    let(status,_)=api(&runtime,&json!({"action":"discard","snapshot_id":snapshot["snapshot_id"]}));assert_eq!(status,200);
    let(status,result)=api(&runtime,&request(&snapshot));assert_eq!(status,409);assert_eq!(result["error_code"],"export_snapshot_unavailable");
    let source=runtime.paths.workspace.join("Figure.md");fs::write(&source,"```mermaid\ngraph TD\n A-->B\n```\n").unwrap();
    let figure_review=open(&runtime,&source);let figure=prepare(&runtime,&figure_review,"html");assert_eq!(figure["figures_complete"],false);
    let(status,result)=api(&runtime,&request(&figure));assert_eq!(status,409);assert_eq!(result["error_code"],"diagram_client_renderer_required");
    no_temporary_artifacts(&runtime);
}

#[test]
fn html_copy_is_repeatable_after_restart_and_does_not_mint_a_save_receipt(){
    let(dir,runtime,_source,review,snapshot)=scenario();
    let(status,first)=api(&runtime,&request(&snapshot));assert_eq!(status,200,"{first}");
    let current=read_review(&runtime,&review);drop(runtime);let restarted=app(dir.path());
    let(status,second)=api(&restarted,&request(&snapshot));assert_eq!(status,200,"{second}");assert_eq!(first,second);
    assert_eq!(read_review(&restarted,&review),current);
    let meta=service(&restarted).get(snapshot["snapshot_id"].as_str().unwrap()).unwrap();
    assert_eq!(meta["state"],"prepared");assert!(meta.get("output").is_none());assert!(meta.get("receipt").is_none());
    no_temporary_artifacts(&restarted);
}

#[test]
fn html_copy_handler_requires_the_running_app_token_before_parsing_or_reading(){
    let dir=tempfile::tempdir().unwrap();let runtime=app(dir.path());
    for token in [None,Some("wrong-token")]{
        let mut request=Request{method:"POST".into(),path:"/api/export/snapshot".into(),query:Default::default(),headers:Default::default(),body:b"invalid JSON containing private text".to_vec()};
        if let Some(token)=token{request.headers.insert("x-readmd-app-token".into(),token.into());}
        let error=handle(&runtime,&request).err().expect("Unauthenticated snapshot request must be rejected");
        assert_eq!(error.status,403);assert_eq!(error.code,"review_not_authorized");
    }
    assert!(!runtime.paths.data_dir.join("export-snapshots").exists());assert!(!runtime.paths.data_dir.join("review.sqlite3").exists());
}

#[test]
fn html_copy_rejects_missing_images_and_remote_resources_before_producing_any_artifact(){
    for reference in ["missing.png","https://example.invalid/private.png"]{
        let dir=tempfile::tempdir().unwrap();let runtime=app(dir.path());let source=dir.path().join("Article.md");
        fs::write(&source,format!("# Body\n\n![Required image]({reference})\n")).unwrap();let review=open(&runtime,&source);
        let(status,result)=api(&runtime,&json!({"action":"prepare","document_id":review["document_id"],
            "generation":review["generation"],"review_revision":review["review_revision"],"format":"html", "options":{},"suggested_name":"Article.md","call_id":"missing-resource"}));
        assert_ne!(status,200,"{result}");assert!(result.get("bytes_base64").is_none());assert_eq!(read_review(&runtime,&review),review);
        no_temporary_artifacts(&runtime);
    }
}
