use super::*;
use base64::Engine;
use lopdf::{dictionary,Object};
#[path="export_snapshot_api_epub_tests.rs"]
mod epub_tests;
#[path="export_snapshot_api_docx_tests.rs"]
mod docx_tests;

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
    let error=artifact_with_renderer(&runtime,&request(&snapshot),|app,frozen,output,_pdf|{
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
    let result=artifact_with_renderer(&runtime,&body,|app,frozen,output,_pdf|{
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
        let result=artifact_with_renderer(&runtime,&request(&snapshot),|app,frozen,output,_pdf|{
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
    let error=artifact_with_renderer(&runtime,&request(&snapshot),|_,_,_,_|Err("Private render failure at /secret/draft; token=private".into())).unwrap_err();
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
        let error=artifact_with_renderer(&runtime,&request(&snapshot),|app,frozen,output,_pdf|{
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
    let error=artifact_with_renderer(&runtime,&request(&snapshot),|app,frozen,output,_pdf|{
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
    let unsupported=prepare(&runtime,&review,"tex");let(status,result)=api(&runtime,&request(&unsupported));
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
    for (format,reference) in ["html","pdf","epub","docx"].into_iter().flat_map(|format|
        ["missing.png","https://example.invalid/private.png"].into_iter().map(move|reference|(format,reference))){
        let dir=tempfile::tempdir().unwrap();let runtime=app(dir.path());let source=dir.path().join("Article.md");
        fs::write(&source,format!("# Body\n\n![Required image]({reference})\n")).unwrap();let review=open(&runtime,&source);
        let(status,result)=api(&runtime,&json!({"action":"prepare","document_id":review["document_id"],
            "generation":review["generation"],"review_revision":review["review_revision"],"format":format, "options":{},"suggested_name":"Article.md","call_id":"missing-resource"}));
        assert_ne!(status,200,"{result}");assert!(result.get("bytes_base64").is_none());assert_eq!(read_review(&runtime,&review),review);
        no_temporary_artifacts(&runtime);
    }
}

fn pdf_scenario()->(tempfile::TempDir,Arc<App>,PathBuf,Value,Value){
    let dir=tempfile::tempdir().unwrap();let runtime=app(dir.path());let source=dir.path().join("PDF source.md");
    fs::write(&source,"# Frozen PDF\n\nFrozen body.\n\n![Owned image](figure.png)\n").unwrap();
    image::DynamicImage::new_rgb8(2,2).save_with_format(dir.path().join("figure.png"),image::ImageFormat::Png).unwrap();
    let review=open(&runtime,&source);let snapshot=prepare(&runtime,&review,"pdf");
    (dir,runtime,source,review,snapshot)
}
fn assert_copy_inputs_unchanged(runtime:&Arc<App>,source:&Path,original:&[u8],review:&Value,current:&Value,snapshot:&Value){
    assert_eq!(fs::read(source).unwrap(),original);assert_eq!(read_review(runtime,review),*current);
    let meta=service(runtime).get(snapshot["snapshot_id"].as_str().unwrap()).unwrap();
    assert_eq!(meta["state"],"prepared");assert!(meta.get("output").is_none());assert!(meta.get("receipt").is_none());
    no_temporary_artifacts(runtime);
}

#[test]
fn pdf_copy_returns_the_exact_frozen_preview_artifact_with_verified_metadata_and_no_native_renderer(){
    let(_dir,runtime,source,review,snapshot)=pdf_scenario();
    let frozen=service(&runtime).load(snapshot["snapshot_id"].as_str().unwrap()).unwrap();
    let cached=crate::export_preview::prepare_snapshot(&frozen,&runtime.paths.data_dir).unwrap();
    let expected=fs::read(&cached.file).unwrap();let expected_pages=lopdf::Document::load_mem(&expected).unwrap().get_pages().len();
    assert!(expected_pages>0);
    let before=service(&runtime).get(snapshot["snapshot_id"].as_str().unwrap()).unwrap();
    let later=propose(&runtime,&review);
    fs::write(&source,"External disk bytes remain intact.\n").unwrap();
    fs::write(source.parent().unwrap().join("figure.png"),b"new live image, not frozen").unwrap();
    let(status,result)=api(&runtime,&request(&snapshot));assert_eq!(status,200,"{result}");
    assert_eq!(result["ok"],true);assert_eq!(result["format"],"pdf");assert_eq!(result["mode"],"artifact");
    assert_eq!(result["snapshot_id"],snapshot["snapshot_id"]);assert_eq!(result["mime"],"application/pdf");
    assert_eq!(result["encoding"],"base64");assert_eq!(result["artifact_only"],true);assert_eq!(result["exported_copy"],true);
    let bytes=base64::engine::general_purpose::STANDARD.decode(result["bytes_base64"].as_str().unwrap()).unwrap();
    assert_eq!(bytes,expected);assert_eq!(result["size"].as_u64(),Some(bytes.len()as u64));assert_eq!(result["sha256"],hash(&bytes));
    assert_eq!(result["pages"].as_u64(),Some(expected_pages as u64));
    let text=lopdf::Document::load_mem(&bytes).unwrap().extract_text(&[1]).unwrap();
    assert!(text.contains("Frozen body"),"{text}");assert!(!text.contains("Later pending")&&!text.contains("External disk"));
    for key in ["path","output","review","review_receipt","target","app_token","firstPage","sourceMap","text","pdf"]{
        assert!(result.get(key).is_none(),"{key}");
    }
    assert!(!result.to_string().contains(source.parent().unwrap().to_str().unwrap()));
    assert_eq!(service(&runtime).get(snapshot["snapshot_id"].as_str().unwrap()).unwrap(),before);
    assert_copy_inputs_unchanged(&runtime,&source,b"External disk bytes remain intact.\n",&review,&later,&snapshot);
}

#[test]
fn pdf_copy_binds_each_source_to_its_snapshot_and_refuses_client_source_or_destination_overrides(){
    let(_dir,runtime,source,review,snapshot)=pdf_scenario();let original=fs::read(&source).unwrap();
    let other=source.with_file_name("Other.md");fs::write(&other,"# Another source\n\nOther independent body.\n").unwrap();
    let other_review=open(&runtime,&other);let other_snapshot=prepare(&runtime,&other_review,"pdf");
    let(status,first)=api(&runtime,&request(&snapshot));assert_eq!(status,200,"{first}");
    let(status,second)=api(&runtime,&request(&other_snapshot));assert_eq!(status,200,"{second}");
    assert_eq!(first["snapshot_id"],snapshot["snapshot_id"]);assert_eq!(second["snapshot_id"],other_snapshot["snapshot_id"]);
    assert_ne!(first["sha256"],second["sha256"]);
    let bytes=base64::engine::general_purpose::STANDARD.decode(second["bytes_base64"].as_str().unwrap()).unwrap();
    let text=lopdf::Document::load_mem(&bytes).unwrap().extract_text(&[1]).unwrap();
    assert!(text.contains("Other independent body"));assert!(!text.contains("Frozen body"));
    for(key,value)in [("content",json!("wrong source")),("format",json!("pdf")),("accept_pending",json!(true)),
        ("out_path",json!(source)),("path",json!(other)),("options",json!({}))]{
        let mut body=request(&snapshot);body[key]=value;let(status,result)=api(&runtime,&body);
        assert_eq!(status,422,"{key}: {result}");assert_eq!(result["error_code"],"export_snapshot_invalid_request");
        assert!(result.get("bytes_base64").is_none());
    }
    let mut missing=request(&snapshot);missing["snapshot_id"]=json!(uuid::Uuid::new_v4().to_string());
    let(status,result)=api(&runtime,&missing);assert_ne!(status,200);assert!(result.get("bytes_base64").is_none());
    assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&review,&snapshot);
}

#[test]
fn pdf_copy_rejects_frozen_pending_but_leaves_the_existing_pending_preview_contract_available(){
    let(_dir,runtime,source,review,_snapshot)=pdf_scenario();let original=fs::read(&source).unwrap();let pending=propose(&runtime,&review);
    let snapshot=prepare(&runtime,&pending,"pdf");let(status,result)=api(&runtime,&request(&snapshot));
    assert_eq!(status,409);assert_eq!(result["error_code"],"export_snapshot_consent_required");assert!(result.get("bytes_base64").is_none());
    let old_preview=preview(&runtime,&json!({"snapshot_id":snapshot["snapshot_id"]})).unwrap();
    assert_eq!(old_preview["ok"],true);assert_eq!(old_preview["mode"],"artifact");assert!(old_preview["pdf"].is_string());
    assert!(old_preview.get("bytes_base64").is_none());
    assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&pending,&snapshot);
}

#[test]
fn pdf_copy_rechecks_frozen_image_bytes_before_and_after_the_real_renderer(){
    for (during_render,missing) in [(false,false),(true,false),(false,true),(true,true)]{
        let(_dir,runtime,source,review,snapshot)=pdf_scenario();let original=fs::read(&source).unwrap();let later=propose(&runtime,&review);
        let frozen=service(&runtime).load(snapshot["snapshot_id"].as_str().unwrap()).unwrap();
        let image=frozen.base_dir.join("figure.png");
        if !during_render{if missing{fs::remove_file(&image).unwrap();}else{fs::write(&image,b"tampered before render").unwrap();}}
        let result=artifact_with_renderer(&runtime,&request(&snapshot),|app,frozen,output,pdf|{
            let rendered=render_copy_artifact(app,frozen,output,pdf)?;
            if missing{fs::remove_file(&image).unwrap();}else{fs::write(&image,b"tampered after render").unwrap();}
            Ok(rendered)
        }).unwrap_err();
        assert_eq!(result.code,if missing{"export_snapshot_resource_missing"}else{"export_snapshot_resource_changed"});
        assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&later,&snapshot);
    }
}

#[test]
fn pdf_copy_rejects_discarded_snapshots_including_discard_during_real_render(){
    for during_render in [false,true]{
        let(_dir,runtime,source,review,snapshot)=pdf_scenario();let original=fs::read(&source).unwrap();let later=propose(&runtime,&review);
        let id=snapshot["snapshot_id"].as_str().unwrap();
        if !during_render{service(&runtime).discard(id).unwrap();}
        let error=artifact_with_renderer(&runtime,&request(&snapshot),|app,frozen,output,pdf|{
            let rendered=render_copy_artifact(app,frozen,output,pdf)?;service(app).discard(id).map_err(str::to_string)?;Ok(rendered)
        }).unwrap_err();
        assert_eq!(error.code,"export_snapshot_unavailable");assert_eq!(fs::read(&source).unwrap(),original);
        assert_eq!(read_review(&runtime,&review),later);assert_eq!(service(&runtime).get(id).unwrap()["discarded"],true);
        no_temporary_artifacts(&runtime);
    }
}

#[test]
fn pdf_copy_cancellation_after_real_render_retains_the_draft_pending_changes_and_snapshot(){
    for explicit in [false,true]{
        let(_dir,runtime,source,review,snapshot)=pdf_scenario();let original=fs::read(&source).unwrap();let later=propose(&runtime,&review);
        let body=request(&snapshot);let task=body["task_id"].as_str().unwrap().to_string();
        let canceled=artifact_with_renderer(&runtime,&body,|app,frozen,output,pdf|{
            let mut rendered=render_copy_artifact(app,frozen,output,pdf)?;
            if explicit{rendered.canceled=Some(true);}else{assert_eq!(crate::cancel::cancel(&task),crate::cancel::CancelState::Cancelling);}
            Ok(rendered)
        }).unwrap();
        assert_eq!(canceled,json!({"ok":false,"canceled":true,"error_code":"cancelled"}));
        assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&later,&snapshot);
    }
}

#[test]
fn pdf_copy_rejects_invalid_zero_page_and_oversized_rendered_artifacts_without_exposing_paths(){
    for broken in ["invalid","zero-pages","oversized","private-error"]{
        let(_dir,runtime,source,review,snapshot)=pdf_scenario();let original=fs::read(&source).unwrap();let later=propose(&runtime,&review);
        let error=artifact_with_renderer(&runtime,&request(&snapshot),|app,frozen,output,pdf|{
            let rendered=render_copy_artifact(app,frozen,output,pdf)?;
            match broken{
                "invalid"=>fs::write(output,b"%PDF-1.7\nnot a complete PDF").unwrap(),
                "zero-pages"=>{lopdf::Document::new().save(output).unwrap();},
                "oversized"=>fs::OpenOptions::new().write(true).open(output).unwrap().set_len((MAX_COPY_ARTIFACT_BYTES+1)as u64).unwrap(),
                _=>return Err("private renderer diagnostic /secret/draft; token=private".into()),
            }
            Ok(rendered)
        }).unwrap_err();
        assert_eq!(error.code,match broken{"oversized"=>"export_snapshot_budget","private-error"=>"export_snapshot_render_failed",_=>"export_snapshot_output_unverified"});
        assert!(error.detail.is_none());assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&later,&snapshot);
    }
}

#[test]
fn pdf_copy_refuses_invalid_or_oversized_cached_bytes_instead_of_claiming_a_verified_artifact(){
    for oversized in [false,true]{
        let(_dir,runtime,source,review,snapshot)=pdf_scenario();let original=fs::read(&source).unwrap();let later=propose(&runtime,&review);
        let frozen=service(&runtime).load(snapshot["snapshot_id"].as_str().unwrap()).unwrap();
        let artifact=crate::export_preview::prepare_snapshot(&frozen,&runtime.paths.data_dir).unwrap();
        if oversized{fs::OpenOptions::new().write(true).open(&artifact.file).unwrap().set_len((MAX_COPY_ARTIFACT_BYTES+1)as u64).unwrap();}
        else{fs::write(&artifact.file,b"%PDF-1.7\ncorrupted private cache").unwrap();}
        let(status,result)=api(&runtime,&request(&snapshot));
        assert_eq!(status,if oversized{413}else{422},"{result}");
        assert_eq!(result["error_code"],if oversized{"export_snapshot_budget"}else{"export_snapshot_output_unverified"});
        assert!(result.get("bytes_base64").is_none());
        assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&later,&snapshot);
    }
}

#[test]
fn pdf_copy_rechecks_application_runtime_identity_after_real_render(){
    let(_dir,runtime,source,review,snapshot)=pdf_scenario();let original=fs::read(&source).unwrap();let later=propose(&runtime,&review);
    let error=artifact_with_renderer(&runtime,&request(&snapshot),|app,frozen,output,pdf|{
        let rendered=render_copy_artifact(app,frozen,output,pdf)?;
        let engine=app.paths.assets_dir.join("engines/resvg").join(crate::capability_packs::platform());
        fs::create_dir_all(&engine).unwrap();
        fs::write(engine.join(if cfg!(windows){"resvg.exe"}else{"resvg"}),b"changed owned runtime").unwrap();
        fs::write(engine.join("lock.json"),b"{}").unwrap();Ok(rendered)
    }).unwrap_err();
    assert_eq!(error.code,"export_snapshot_runtime_changed");
    assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&later,&snapshot);
}

fn counted_pdf(count:i64)->lopdf::Document{
    let mut document=lopdf::Document::with_version("1.7");
    let root=document.new_object_id();let branch=document.new_object_id();
    let font=document.add_object(dictionary!{"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica"});
    let contents=document.add_object(lopdf::Stream::new(dictionary!{},b"BT /F1 12 Tf 20 100 Td (Foreign body.) Tj ET".to_vec()));
    let page=document.add_object(dictionary!{"Type"=>"Page","Parent"=>branch,
        "MediaBox"=>vec![0.into(),0.into(),200.into(),200.into()],"Contents"=>contents,
        "Resources"=>dictionary!{"Font"=>dictionary!{"F1"=>font}}});
    document.objects.insert(branch,dictionary!{"Type"=>"Pages","Parent"=>root,"Kids"=>vec![page.into()],"Count"=>count}.into());
    document.objects.insert(root,dictionary!{"Type"=>"Pages","Kids"=>vec![branch.into()],"Count"=>count}.into());
    let catalog=document.add_object(dictionary!{"Type"=>"Catalog","Pages"=>root});
    document.trailer.set("Root",catalog);document
}
fn foreign_pdf(size:usize)->Vec<u8>{
    let mut bytes=Vec::new();counted_pdf(1).save_to(&mut bytes).unwrap();
    assert!(bytes.len()<size);
    // Keep startxref/EOF in the parser's bounded tail search. Padding after the
    // xref object and before startxref leaves every recorded offset unchanged.
    let tail=bytes.windows(b"startxref".len()).rposition(|part|part==b"startxref").unwrap();
    let padding=size-bytes.len();bytes.splice(tail..tail,std::iter::repeat_n(b'\n',padding));
    let document=lopdf::Document::load_mem(&bytes).unwrap();
    assert_eq!(copy_pdf_page_count(&document).unwrap(),1);
    assert!(document.extract_text(&[1]).unwrap().contains("Foreign body"));bytes
}

#[test]
fn pdf_copy_rejects_an_equal_size_valid_foreign_pdf_replacing_the_existing_snapshot_preview_cache(){
    let(_dir,runtime,source,review,snapshot)=pdf_scenario();let original=fs::read(&source).unwrap();let later=propose(&runtime,&review);
    // Exercise the established preview endpoint, not an artifact-only producer.
    let shown=preview(&runtime,&json!({"snapshot_id":snapshot["snapshot_id"]})).unwrap();
    let shown_bytes=base64::engine::general_purpose::STANDARD.decode(shown["pdf"].as_str().unwrap()).unwrap();
    let frozen=service(&runtime).load(snapshot["snapshot_id"].as_str().unwrap()).unwrap();
    let artifact=crate::export_preview::cached(&crate::export_preview::snapshot_key(&frozen)).unwrap();
    let foreign=foreign_pdf(shown_bytes.len());assert_ne!(hash(&foreign),hash(&shown_bytes));
    crate::content::write_bytes_atomic(&artifact.file,&foreign).unwrap();
    for _ in 0..2{
        let(status,result)=api(&runtime,&request(&snapshot));assert_eq!(status,422,"{result}");
        assert_eq!(result["error_code"],"export_snapshot_output_unverified");assert!(result.get("bytes_base64").is_none());
        assert!(Arc::ptr_eq(&artifact,&crate::export_preview::prepare_snapshot(&frozen,&runtime.paths.data_dir).unwrap()),
            "a cache hit must not rebaseline changed bytes");
    }
    assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&later,&snapshot);
}

#[test]
fn pdf_copy_rechecks_staged_bytes_against_the_pinned_generation_proof_after_the_verified_cache_read(){
    let(_dir,runtime,source,review,snapshot)=pdf_scenario();let original=fs::read(&source).unwrap();let later=propose(&runtime,&review);
    let error=artifact_with_renderer(&runtime,&request(&snapshot),|app,frozen,output,pdf|{
        let rendered=render_copy_artifact(app,frozen,output,pdf)?;
        let size=fs::metadata(output).unwrap().len()as usize;
        crate::content::write_bytes_atomic(output,&foreign_pdf(size)).unwrap();Ok(rendered)
    }).unwrap_err();
    assert_eq!(error.code,"export_snapshot_output_unverified");
    assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&later,&snapshot);
}

#[test]
fn concurrent_snapshot_preview_producers_publish_one_bound_pdf_artifact(){
    let(_dir,runtime,_source,_review,snapshot)=pdf_scenario();
    let frozen=service(&runtime).load(snapshot["snapshot_id"].as_str().unwrap()).unwrap();
    let barrier=std::sync::Barrier::new(2);
    let (first,second)=std::thread::scope(|scope|{
        let prepare=||{barrier.wait();crate::export_preview::prepare_snapshot(&frozen,&runtime.paths.data_dir).unwrap()};
        let first=scope.spawn(prepare);let second=scope.spawn(prepare);
        (first.join().unwrap(),second.join().unwrap())
    });
    assert!(Arc::ptr_eq(&first,&second));
    let bytes=first.read_verified_pdf(MAX_COPY_ARTIFACT_BYTES).unwrap();
    second.verify_generated_pdf_bytes(&bytes,MAX_COPY_ARTIFACT_BYTES).unwrap();
    let(status,result)=api(&runtime,&request(&snapshot));assert_eq!(status,200,"{result}");assert_eq!(result["sha256"],hash(&bytes));
}

#[test]
fn pdf_copy_pins_the_generated_file_and_proof_across_cache_eviction(){
    let(_dir,runtime,source,review,snapshot)=pdf_scenario();let original=fs::read(&source).unwrap();let later=propose(&runtime,&review);
    let result=artifact_with_renderer(&runtime,&request(&snapshot),|app,frozen,output,pdf|{
        for _ in 0..6{
            let mut other=frozen.clone();other.snapshot_id=uuid::Uuid::new_v4().to_string();
            crate::export_preview::prepare_snapshot(&other,&app.paths.data_dir)?;
        }
        assert!(crate::export_preview::cached(&crate::export_preview::snapshot_key(frozen)).is_none());
        render_copy_artifact(app,frozen,output,pdf)
    }).unwrap();
    assert_eq!(result["ok"],true);let bytes=base64::engine::general_purpose::STANDARD.decode(result["bytes_base64"].as_str().unwrap()).unwrap();
    assert_eq!(result["sha256"],hash(&bytes));assert!(lopdf::Document::load_mem(&bytes).unwrap().extract_text(&[1]).unwrap().contains("Frozen body"));
    assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&later,&snapshot);
}

#[test]
fn pdf_artifact_page_count_ignores_forged_huge_counts_in_a_real_small_pdf(){
    for count in [0,1,i64::MAX]{
        let mut bytes=Vec::new();counted_pdf(count).save_to(&mut bytes).unwrap();assert!(bytes.len()<2048);
        let document=lopdf::Document::load_mem(&bytes).unwrap();
        assert_eq!(copy_pdf_page_count(&document).unwrap(),1);
    }
}

fn pdf_tree(children:impl FnOnce(&mut lopdf::Document,lopdf::ObjectId)->Vec<Object>)->lopdf::Document{
    let mut document=lopdf::Document::with_version("1.7");let root=document.new_object_id();
    let children=children(&mut document,root);
    document.objects.insert(root,dictionary!{"Type"=>"Pages","Kids"=>children,"Count"=>i64::MAX}.into());
    let catalog=document.add_object(dictionary!{"Type"=>"Catalog","Pages"=>root});document.trailer.set("Root",catalog);document
}

#[test]
fn pdf_artifact_page_tree_enforces_node_depth_and_page_budgets_before_iterator_traversal(){
    let nodes=pdf_tree(|document,_|(0..MAX_COPY_PDF_PAGE_NODES).map(|_|
        document.add_object(dictionary!{"Type"=>"Pages","Kids"=>Vec::<Object>::new(),"Count"=>i64::MAX}).into()).collect());
    assert_eq!(copy_pdf_page_count(&nodes).unwrap_err().code,"export_snapshot_budget");
    let pages=pdf_tree(|document,root|(0..=MAX_COPY_PDF_PAGES).map(|_|
        document.add_object(dictionary!{"Type"=>"Page","Parent"=>root}).into()).collect());
    assert_eq!(copy_pdf_page_count(&pages).unwrap_err().code,"export_snapshot_budget");
    let depth=pdf_tree(|document,_|{
        let mut child=document.add_object(dictionary!{"Type"=>"Page"});
        for _ in 0..MAX_COPY_PDF_PAGE_DEPTH{child=document.add_object(dictionary!{"Type"=>"Pages","Kids"=>vec![child.into()],"Count"=>1});}
        vec![child.into()]
    });
    assert_eq!(copy_pdf_page_count(&depth).unwrap_err().code,"export_snapshot_budget");
}

#[test]
fn pdf_artifact_page_tree_rejects_cycles_duplicate_pages_and_empty_trees(){
    let cycle=pdf_tree(|_,root|vec![root.into()]);
    let repeated=pdf_tree(|document,root|{let page=document.add_object(dictionary!{"Type"=>"Page","Parent"=>root});vec![page.into(),page.into()]});
    let empty=pdf_tree(|_,_|Vec::new());
    for document in [cycle,repeated,empty]{assert_eq!(copy_pdf_page_count(&document).unwrap_err().code,"export_snapshot_render_failed");}
}

#[test]
fn pdf_artifact_page_tree_checks_cancellation_during_node_scanning(){
    use std::sync::atomic::{AtomicUsize,Ordering};
    let document=pdf_tree(|document,root|(0..64).map(|_|
        document.add_object(dictionary!{"Type"=>"Page","Parent"=>root}).into()).collect());
    let calls=Arc::new(AtomicUsize::new(0));let counter=calls.clone();
    crate::speech::with_cancel(Arc::new(move||counter.fetch_add(1,Ordering::SeqCst)>=16),||{
        assert_eq!(copy_pdf_page_count(&document).unwrap_err().code,"cancelled");
    });
    assert!(calls.load(Ordering::SeqCst)>=17);
}
