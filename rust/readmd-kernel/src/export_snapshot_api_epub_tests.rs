use super::*;

fn epub_scenario()->(tempfile::TempDir,Arc<App>,PathBuf,Value,Value){
    let dir=tempfile::tempdir().unwrap();let runtime=app(dir.path());let source=dir.path().join("Book.md");
    fs::write(&source,"# Frozen EPUB\n\nExact frozen prose.\n\n![Owned](figure.png)\n").unwrap();
    image::DynamicImage::new_rgb8(2,2).save_with_format(dir.path().join("figure.png"),image::ImageFormat::Png).unwrap();
    let review=open(&runtime,&source);let snapshot=prepare(&runtime,&review,"epub");
    (dir,runtime,source,review,snapshot)
}

#[test]
fn epub_copy_is_a_real_ocf_book_bound_to_the_frozen_source_and_images(){
    let(dir,runtime,source,review,snapshot)=epub_scenario();let original=fs::read(&source).unwrap();
    let image=fs::read(dir.path().join("figure.png")).unwrap();
    let later=propose(&runtime,&review);
    let(status,result)=api(&runtime,&request(&snapshot));assert_eq!(status,200,"{result}");
    assert_eq!(result["format"],"epub");assert_eq!(result["mime"],"application/epub+zip");
    assert_eq!(result["mode"],"artifact");assert_eq!(result["snapshot_id"],snapshot["snapshot_id"]);
    assert_eq!(result["artifact_only"],true);assert_eq!(result["exported_copy"],true);
    let bytes=base64::engine::general_purpose::STANDARD.decode(result["bytes_base64"].as_str().unwrap()).unwrap();
    assert_eq!(result["size"],bytes.len());assert_eq!(result["sha256"],hash(&bytes));verify_epub_copy(&bytes).unwrap();
    // Existing ZIP reader is used only in this test on our genuine writer's
    // output. The public artifact endpoint never accepts a caller ZIP archive.
    let parts=crate::convert::parse_zip_entries(&bytes).unwrap();
    assert_eq!(parts[0],("mimetype".into(),b"application/epub+zip".to_vec()));
    let part=|name:&str|parts.iter().find(|(path,_)|path==name).unwrap().1.as_slice();
    assert!(std::str::from_utf8(part("META-INF/container.xml")).unwrap().contains("OEBPS/content.opf"));
    let opf=std::str::from_utf8(part("OEBPS/content.opf")).unwrap();assert!(opf.contains("<manifest>"));assert!(opf.contains("<spine"));
    let chapters=parts.iter().filter(|(path,_)|path.ends_with(".xhtml")).map(|(_,body)|String::from_utf8(body.clone()).unwrap()).collect::<String>();
    assert!(chapters.contains("Exact frozen prose."));assert!(!chapters.contains("Later pending proposal"));
    assert!(parts.iter().any(|(path,body)|path.contains("images/")&&body==&image));
    for field in ["path","output","review","receipt"]{assert!(result.get(field).is_none());}
    if let Some(directory)=std::env::var_os("READMD_EPUB_ARTIFACT_QA_DIR"){
        fs::create_dir_all(&directory).unwrap();fs::write(Path::new(&directory).join("frozen-mobile.epub"),&bytes).unwrap();
    }
    assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&later,&snapshot);
}

#[test]
fn epub_copy_rejects_corrupt_framing_and_oversize_after_the_real_writer(){
    for corruption in ["signature","mimetype","compression","truncated","oversize"]{
        let(_dir,runtime,source,review,snapshot)=epub_scenario();let original=fs::read(&source).unwrap();let later=propose(&runtime,&review);
        let failure=artifact_with_renderer(&runtime,&request(&snapshot),|app,frozen,output,pdf|{
            let rendered=render_copy_artifact(app,frozen,output,pdf)?;
            let mut bytes=fs::read(output).unwrap();
            match corruption{
                "signature"=>bytes[0]^=1,"mimetype"=>bytes[38]^=1,"compression"=>bytes[8]=8,
                "truncated"=>{bytes.pop();},_=>bytes.resize(MAX_COPY_ARTIFACT_BYTES+1,0),
            }
            fs::write(output,bytes).unwrap();Ok(rendered)
        }).unwrap_err();
        assert_eq!(failure.code,if corruption=="oversize"{"export_snapshot_budget"}else{"export_snapshot_output_unverified"});
        assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&later,&snapshot);
    }
}

#[test]
fn epub_copy_cancellation_and_pending_review_never_publish_or_accept_changes(){
    let(_dir,runtime,source,review,snapshot)=epub_scenario();let original=fs::read(&source).unwrap();let later=propose(&runtime,&review);
    let body=request(&snapshot);let task=body["task_id"].as_str().unwrap().to_string();
    let result=artifact_with_renderer(&runtime,&body,|app,frozen,output,pdf|{
        let rendered=render_copy_artifact(app,frozen,output,pdf)?;crate::cancel::cancel(&task);Ok(rendered)
    }).unwrap();
    assert_eq!(result,json!({"ok":false,"canceled":true,"error_code":"cancelled"}));
    assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&later,&snapshot);
    let pending=prepare(&runtime,&later,"epub");let(status,rejected)=api(&runtime,&request(&pending));
    assert_eq!(status,409);assert_eq!(rejected["error_code"],"export_snapshot_consent_required");
    assert_eq!(read_review(&runtime,&review),later);
}

#[test]
fn epub_copy_rechecks_frozen_image_identity_after_the_real_renderer(){
    let(_dir,runtime,source,review,snapshot)=epub_scenario();let original=fs::read(&source).unwrap();
    let frozen=service(&runtime).load(snapshot["snapshot_id"].as_str().unwrap()).unwrap();
    let image=frozen.base_dir.join("figure.png");
    let failure=artifact_with_renderer(&runtime,&request(&snapshot),|app,frozen,output,pdf|{
        let rendered=render_copy_artifact(app,frozen,output,pdf)?;fs::write(&image,b"changed image").unwrap();Ok(rendered)
    }).unwrap_err();
    assert_eq!(failure.code,"export_snapshot_resource_changed");
    assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&review,&snapshot);
}
