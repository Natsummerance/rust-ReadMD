use super::*;

fn scenario_docx()->(tempfile::TempDir,Arc<App>,PathBuf,Value,Value){
    let dir=tempfile::tempdir().unwrap();let runtime=app(dir.path());let source=dir.path().join("Word.md");
    fs::write(&source,"# Frozen DOCX\n\nExact frozen prose with **bold** and $x^2$.\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n![Owned](figure.png)\n").unwrap();
    image::DynamicImage::new_rgb8(2,2).save_with_format(dir.path().join("figure.png"),image::ImageFormat::Png).unwrap();
    let review=open(&runtime,&source);let snapshot=prepare(&runtime,&review,"docx");
    (dir,runtime,source,review,snapshot)
}

#[test]
fn pptx_copy_is_a_real_frozen_editable_deck_and_preserves_later_pending_review(){
    let dir=tempfile::tempdir().unwrap();let runtime=app(dir.path());let source=dir.path().join("Deck.md");
    fs::write(&source,"# Frozen deck\n\nEditable **frozen body**.\n\n<!-- slide -->\n## Frozen table\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n![Owned](figure.png)\n").unwrap();
    let image_path=dir.path().join("figure.png");
    image::DynamicImage::new_rgb8(2,2).save_with_format(&image_path,image::ImageFormat::Png).unwrap();
    let original=fs::read(&source).unwrap();let image=fs::read(&image_path).unwrap();let review=open(&runtime,&source);
    let(status,snapshot)=api(&runtime,&json!({"action":"prepare","document_id":review["document_id"],
        "generation":review["generation"],"review_revision":review["review_revision"],"format":"pptx",
        "options":{"pptxLayout":"plain"},"suggested_name":"Deck.md","call_id":uuid::Uuid::new_v4().to_string()}));
    assert_eq!(status,200,"{snapshot}");let later=propose(&runtime,&review);
    let(status,result)=api(&runtime,&request(&snapshot));assert_eq!(status,200,"{result}");
    assert_eq!(result["snapshot_id"],snapshot["snapshot_id"]);assert_eq!(result["format"],"pptx");
    assert_eq!(result["mime"],"application/vnd.openxmlformats-officedocument.presentationml.presentation");
    assert_eq!(result["mode"],"artifact");assert_eq!(result["slides"],2);
    assert_eq!(result["artifact_only"],true);assert_eq!(result["exported_copy"],true);
    let bytes=base64::engine::general_purpose::STANDARD.decode(result["bytes_base64"].as_str().unwrap()).unwrap();
    assert_eq!(result["size"],bytes.len());assert_eq!(result["sha256"],hash(&bytes));assert_eq!(verify_pptx_copy(&bytes).unwrap(),2);
    let parts=crate::convert::parse_zip_entries(&bytes).unwrap();
    let part=|name:&str|parts.iter().find(|(path,_)|path==name).unwrap().1.as_slice();
    assert!(std::str::from_utf8(part("[Content_Types].xml")).unwrap().contains("presentationml.presentation.main+xml"));
    assert!(std::str::from_utf8(part("_rels/.rels")).unwrap().contains("ppt/presentation.xml"));
    let presentation=std::str::from_utf8(part("ppt/presentation.xml")).unwrap();assert_eq!(presentation.matches("<p:sldId ").count(),2);
    let first=std::str::from_utf8(part("ppt/slides/slide1.xml")).unwrap();
    assert!(first.contains("<p:sp>"));assert!(first.contains("<a:t"));assert!(first.contains("frozen body"));
    let second=std::str::from_utf8(part("ppt/slides/slide2.xml")).unwrap();
    assert!(second.contains("<a:tbl>"));assert!(second.contains("<p:pic>"));
    for slide in [first,second]{assert!(!slide.contains("Later pending proposal"));}
    assert!(parts.iter().any(|(name,body)|name.starts_with("ppt/media/")&&body==&image));
    for field in ["pages","path","output","review","receipt"]{assert!(result.get(field).is_none());}
    assert_eq!(fs::read(image_path).unwrap(),image);
    assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&later,&snapshot);
}

#[test]
fn docx_copy_is_real_openxml_with_frozen_text_table_native_math_and_image(){
    let(dir,runtime,source,review,snapshot)=scenario_docx();let original=fs::read(&source).unwrap();
    let image=fs::read(dir.path().join("figure.png")).unwrap();let later=propose(&runtime,&review);
    let(status,result)=api(&runtime,&request(&snapshot));assert_eq!(status,200,"{result}");
    assert_eq!(result["format"],"docx");assert_eq!(result["mime"],"application/vnd.openxmlformats-officedocument.wordprocessingml.document");
    assert_eq!(result["snapshot_id"],snapshot["snapshot_id"]);assert_eq!(result["mode"],"artifact");
    assert_eq!(result["artifact_only"],true);assert_eq!(result["exported_copy"],true);
    let bytes=base64::engine::general_purpose::STANDARD.decode(result["bytes_base64"].as_str().unwrap()).unwrap();
    assert_eq!(result["size"],bytes.len());assert_eq!(result["sha256"],hash(&bytes));verify_docx_copy(&bytes).unwrap();
    // Our own writer's bytes only; no runtime ZIP decoder is added.
    let parts=crate::convert::parse_zip_entries(&bytes).unwrap();
    let part=|name:&str|parts.iter().find(|(path,_)|path==name).unwrap().1.as_slice();
    let types=std::str::from_utf8(part("[Content_Types].xml")).unwrap();assert!(types.contains("wordprocessingml.document.main+xml"));
    assert!(std::str::from_utf8(part("_rels/.rels")).unwrap().contains("word/document.xml"));
    let document=std::str::from_utf8(part("word/document.xml")).unwrap();
    assert!(document.contains("Exact frozen prose"));assert!(!document.contains("Later pending proposal"));
    assert!(document.contains("<w:tbl>"));assert!(document.contains("<m:oMath"));
    assert!(parts.iter().any(|(name,body)|name.starts_with("word/media/")&&body==&image));
    for field in ["pages","path","output","review","receipt"]{assert!(result.get(field).is_none());}
    if let Some(directory)=std::env::var_os("READMD_DOCX_ARTIFACT_QA_DIR"){
        fs::create_dir_all(&directory).unwrap();fs::write(Path::new(&directory).join("frozen-mobile.docx"),&bytes).unwrap();
    }
    assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&later,&snapshot);
}

#[test]
fn docx_copy_rejects_corrupt_framing_missing_opc_parts_and_oversize_after_real_writer(){
    for corruption in ["signature","part","truncated","oversize"]{
        let(_dir,runtime,source,review,snapshot)=scenario_docx();let original=fs::read(&source).unwrap();let later=propose(&runtime,&review);
        let failure=artifact_with_renderer(&runtime,&request(&snapshot),|app,frozen,output,pdf|{
            let rendered=render_copy_artifact(app,frozen,output,pdf)?;let mut bytes=fs::read(output).unwrap();
            match corruption{
                "signature"=>bytes[0]^=1,
                "part"=>{while let Some(at)=bytes.windows(17).position(|value|value==b"word/document.xml"){bytes[at..at+17].copy_from_slice(b"word/foreignx.xml");}},
                "truncated"=>{bytes.pop();},_=>bytes.resize(MAX_COPY_ARTIFACT_BYTES+1,0),
            }
            fs::write(output,bytes).unwrap();Ok(rendered)
        }).unwrap_err();
        assert_eq!(failure.code,if corruption=="oversize"{"export_snapshot_budget"}else{"export_snapshot_output_unverified"});
        assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&later,&snapshot);
    }
}

#[test]
fn docx_copy_cancellation_and_pending_review_never_commit_or_accept_changes(){
    let(_dir,runtime,source,review,snapshot)=scenario_docx();let original=fs::read(&source).unwrap();let later=propose(&runtime,&review);
    let body=request(&snapshot);let task=body["task_id"].as_str().unwrap().to_string();
    let result=artifact_with_renderer(&runtime,&body,|app,frozen,output,pdf|{
        let rendered=render_copy_artifact(app,frozen,output,pdf)?;crate::cancel::cancel(&task);Ok(rendered)
    }).unwrap();assert_eq!(result["error_code"],"cancelled");
    assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&later,&snapshot);
    let pending=prepare(&runtime,&later,"docx");let(status,result)=api(&runtime,&request(&pending));
    assert_eq!(status,409);assert_eq!(result["error_code"],"export_snapshot_consent_required");assert_eq!(read_review(&runtime,&review),later);
}

#[test]
fn docx_copy_rechecks_frozen_images_after_real_render(){
    let(_dir,runtime,source,review,snapshot)=scenario_docx();let original=fs::read(&source).unwrap();
    let frozen=service(&runtime).load(snapshot["snapshot_id"].as_str().unwrap()).unwrap();let image=frozen.base_dir.join("figure.png");
    let failure=artifact_with_renderer(&runtime,&request(&snapshot),|app,frozen,output,pdf|{
        let rendered=render_copy_artifact(app,frozen,output,pdf)?;fs::write(&image,b"changed image").unwrap();Ok(rendered)
    }).unwrap_err();assert_eq!(failure.code,"export_snapshot_resource_changed");
    assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&review,&snapshot);
}

#[test]
fn docx_copy_never_turns_skipped_svg_renderer_warnings_into_a_successful_copy(){
    let(_dir,runtime,source,review,snapshot)=scenario_docx();let original=fs::read(&source).unwrap();
    let failure=artifact_with_renderer(&runtime,&request(&snapshot),|app,frozen,output,pdf|{
        let mut rendered=render_copy_artifact(app,frozen,output,pdf)?;
        rendered.warns.get_or_insert_with(Vec::new).push("DOCX 不支持该图片格式（svg），已跳过：/private/never-display.svg".into());Ok(rendered)
    }).unwrap_err();assert_eq!(failure.code,"export_snapshot_resource_missing");
    assert_copy_inputs_unchanged(&runtime,&source,&original,&review,&review,&snapshot);
}

#[test]
fn docx_copy_missing_managed_cjk_fonts_is_not_replaced_by_a_partial_artifact(){
    let dir=tempfile::tempdir().unwrap();let runtime=app(dir.path());let source=dir.path().join("CJK.md");
    fs::write(&source,"# 中文正文\n").unwrap();let review=open(&runtime,&source);let snapshot=prepare(&runtime,&review,"docx");
    assert_eq!(snapshot["runtime_ready"],false);assert_eq!(snapshot["pending_fonts"],true);
    let(_,binding)=api(&runtime,&json!({"action":"runtime","snapshot_id":snapshot["snapshot_id"]}));
    assert_eq!(binding["error_code"],"publication_fonts_unavailable");
    let(status,result)=api(&runtime,&request(&snapshot));assert_ne!(status,200);assert!(result.get("bytes_base64").is_none());
    assert_eq!(read_review(&runtime,&review),review);assert_eq!(fs::read_to_string(source).unwrap(),"# 中文正文\n");no_temporary_artifacts(&runtime);
}

fn html_docx_source(html:&str)->(tempfile::TempDir,Arc<App>,PathBuf,Value,String,Vec<u8>){
    let dir=tempfile::tempdir().unwrap();let runtime=app(dir.path());let source=dir.path().join("Html.md");
    let original=format!("# HTML example\n\n{html}\n");fs::write(&source,&original).unwrap();
    let image_path=dir.path().join("figure.png");image::DynamicImage::new_rgb8(2,2).save_with_format(&image_path,image::ImageFormat::Png).unwrap();
    let image=fs::read(image_path).unwrap();let review=open(&runtime,&source);
    (dir,runtime,source,review,original,image)
}

#[test]
fn docx_html_whitelist_refuses_foreign_complex_and_uncertain_markup_but_keeps_supported_nodes(){
    for source in [
        "<div><img src=figure.png></div>","A <img src='figure.png'> B", "A <span><IMG SRC=figure.png /></span>",
        "<pre><code><img src=figure.png></code></pre>", "<picture><source srcset='figure.png 1x'></picture>",
        "<img srcset='figure.png 1x, other.png 2x'>", "<img src='data:image/png;base64,AAAA'>",
        "<div style='background-image:url(figure.png)'>Text</div>", "<style>.figure{background:url(figure.png)}</style>",
        "<table background='figure.png'><tr><td>Text</td></tr></table>", "<svg><image href='figure.png'/></svg>","<svg><path d='M0 0L1 1'/></svg>",
        "before <math><style><img src=figure.png></style></math> after",
        "before <math><textarea><img src=figure.png></textarea></math> after",
        "before <math><iframe><img src=figure.png></iframe></math> after",
        "<math><annotation-xml encoding='text/html'><img src=figure.png></annotation-xml></math>",
        "<div>Visible HTML text must not disappear</div>","Text <em>unsupported raw styling</em>",
        "<pre><code>&lt;img src=figure.png&gt;</code></pre>","<div title='<img src=figure.png>'>Example</div>",
        "<script>let literal = '<img src=figure.png>';</script>","<textarea><img src=figure.png></textarea>",
        "<style>.figure{color:red}</style>","<span data-note='srcset is literal'>Text</span>",
        "<!-- first --><img src=figure.png><!-- last -->","<!-- first --!><img src=figure.png><!-- last -->",
    ]{assert_eq!(docx_html_resource_preflight(source).unwrap_err().code,"export_snapshot_html_image_unsupported","{source}");}
    for source in [
        "![Ordinary Markdown](figure.png)","Text <span>kept text</span>","Text <SPAN>kept text</SPAN>",
        "`<img src=figure.png>`", "```html\n<img src=figure.png srcset='other.png 2x'>\n```\n",
        "<!-- <img src=figure.png> -->", "<!-- first -->\n<!-- second -->", "&lt;img src=figure.png&gt;",
        "![Alt <img src=unused.png>](figure.png)","Text <span data-readmd-text=\"v1\" data-size-pt=\"16\">native author text</span>",
    ]{docx_html_resource_preflight(source).unwrap_or_else(|error|panic!("{source}: {}",error.code));}
}

#[test]
fn real_html_images_are_rejected_before_the_docx_writer_without_changing_images_or_review(){
    for html in ["<div><img src=figure.png></div>","A <img src='figure.png'> B","A <span><IMG SRC=figure.png /></span>",
        "<pre><code><img src=figure.png></code></pre>","<div style='background-image:url(figure.png)'>Text</div>","<svg><path d='M0 0L1 1'/></svg>"]{
        let(dir,runtime,source,review,original,image)=html_docx_source(html);
        let snapshot=prepare(&runtime,&review,"docx");let later=propose(&runtime,&review);
        let failure=artifact_with_renderer(&runtime,&request(&snapshot),|_,_,_,_|panic!("HTML image must be rejected before generating a misleading Word copy")).unwrap_err();
        assert_eq!(failure.code,"export_snapshot_html_image_unsupported");
        assert_copy_inputs_unchanged(&runtime,&source,original.as_bytes(),&review,&later,&snapshot);
        assert_eq!(fs::read(dir.path().join("figure.png")).unwrap(),image);
    }
}

#[test]
fn real_srcset_requests_fail_before_packaging_and_leave_the_complete_source_and_image(){
    for html in ["<img src='figure.png' srcset='figure.png 1x'>","<picture><source srcset='figure.png 1x'></picture>"]{
        let(dir,runtime,source,review,original,image)=html_docx_source(html);
        let(status,result)=api(&runtime,&json!({"action":"prepare","document_id":review["document_id"],"generation":review["generation"],
            "review_revision":review["review_revision"],"format":"docx","options":{},"suggested_name":"Source.md","call_id":uuid::Uuid::new_v4().to_string()}));
        assert_ne!(status,200);assert_eq!(result["error_code"],"export_snapshot_dynamic_resource");assert!(result.get("bytes_base64").is_none());assert_eq!(read_review(&runtime,&review),review);
        assert_eq!(fs::read_to_string(&source).unwrap(),original);assert_eq!(fs::read(dir.path().join("figure.png")).unwrap(),image);no_temporary_artifacts(&runtime);
    }
}

#[test]
fn docx_artifact_keeps_bare_inline_spans_comments_and_literal_image_code_available(){
    for html in ["Text <span>kept text</span>","`<img src=figure.png>`",
        "```html\n<img src=figure.png srcset='other.png 2x'>\n```\n", "<!-- <img src=figure.png> -->",
        "&lt;img src=figure.png&gt;","Text <span data-readmd-text=\"v1\" data-size-pt=\"16\">native author text</span>"]{
        let(dir,runtime,source,review,original,image)=html_docx_source(html);let snapshot=prepare(&runtime,&review,"docx");
        let(status,result)=api(&runtime,&request(&snapshot));assert_eq!(status,200,"{html}: {result}");
        if html.starts_with('`')||html.starts_with("&lt;")||html.contains("kept text")||html.contains("native author text"){
            let bytes=base64::engine::general_purpose::STANDARD.decode(result["bytes_base64"].as_str().unwrap()).unwrap();
            let parts=crate::convert::parse_zip_entries(&bytes).unwrap();let document=parts.iter().find(|(name,_)|name=="word/document.xml").unwrap();
            let xml=std::str::from_utf8(&document.1).unwrap();
            let expected=if html.contains("kept text"){"kept text"}else if html.contains("native author text"){"native author text"}else{"&lt;img"};
            assert!(xml.contains(expected),"whitelisted visible text must survive Word generation: {expected}");
        }
        assert_copy_inputs_unchanged(&runtime,&source,original.as_bytes(),&review,&review,&snapshot);assert_eq!(fs::read(dir.path().join("figure.png")).unwrap(),image);
    }
}

#[test]
fn actual_math_foreign_breakout_sources_cannot_publish_a_docx_missing_the_reader_image(){
    // These inputs are reader-visible HTML5 foreign-content breakouts, not
    // literal code or normal raw-text HTML. Reject the whole unsupported
    // context; do not try to reproduce HTML5 namespace parsing with a regex.
    for html in ["before <math><style><img src=figure.png></style></math> after",
        "before <math><textarea><img src=figure.png></textarea></math> after",
        "before <math><iframe><img src=figure.png></iframe></math> after",
        "<div>Visible HTML text must not disappear</div>"]{
        let(dir,runtime,source,review,original,image)=html_docx_source(html);
        let(status,snapshot)=api(&runtime,&json!({"action":"prepare","document_id":review["document_id"],"generation":review["generation"],
            "review_revision":review["review_revision"],"format":"docx","options":{},"suggested_name":"Source.md","call_id":uuid::Uuid::new_v4().to_string()}));
        if status==200{
            let later=propose(&runtime,&review);
            let failure=artifact_with_renderer(&runtime,&request(&snapshot),|_,_,_,_|panic!("foreign or dropped HTML cannot reach Word generation")).unwrap_err();
            assert_eq!(failure.code,"export_snapshot_html_image_unsupported");
            assert_copy_inputs_unchanged(&runtime,&source,original.as_bytes(),&review,&later,&snapshot);
        }else{assert_eq!(snapshot["error_code"],"export_snapshot_dynamic_resource");assert!(snapshot.get("bytes_base64").is_none());assert_eq!(read_review(&runtime,&review),review);}
        assert_eq!(fs::read_to_string(&source).unwrap(),original);assert_eq!(fs::read(dir.path().join("figure.png")).unwrap(),image);no_temporary_artifacts(&runtime);
    }
}

#[test]
fn desktop_docx_writer_is_unchanged_by_the_mobile_html_resource_guard(){
    let dir=tempfile::tempdir().unwrap();let output=dir.path().join("desktop.docx");
    let result=crate::mdexport::export_docx("# Desktop\n\n<div>Ordinary HTML</div>\n\nA <img src='missing.png'> B",dir.path().to_str().unwrap(),output.to_str().unwrap(),&json!({}),"Desktop").unwrap();
    assert!(result.ok);assert!(output.is_file());
}
