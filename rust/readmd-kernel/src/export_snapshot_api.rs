//! Authorized snapshot/export adapter. Rendering never reads live source assets.
use crate::{server::{Request,Response}, ApiError, ApiResult, App};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{fs,io::Read,path::{Path,PathBuf},sync::Arc};
#[path="export_html_fallback.rs"]
mod export_html_fallback;

fn error(code:&'static str)->ApiError{
    let status=if code.contains("not_authorized"){403}else if code.contains("persistence"){507}
        else if code.contains("budget"){413}else if code.contains("conflict")||code.contains("stale")||code.contains("recovery")||code.contains("unavailable")||code.contains("required"){409}else{422};
    ApiError::new(status,code)
}
fn service(app:&App)->crate::export_snapshot::Service{crate::export_snapshot::Service::new(&app.paths.data_dir)}
fn read(app:&Arc<App>,id:&Value)->ApiResult<Value>{
    let snapshot=app.review.handle(&json!({"action":"read","document_id":id})).map_err(error)?;
    let path=snapshot["path"].as_str().ok_or_else(||error("review_invalid_request"))?;
    if !path.starts_with("draft:")&&crate::server::review_authorized_path(path).is_none(){return Err(error("review_not_authorized"));}
    Ok(snapshot)
}
fn authorized_snapshot(app:&Arc<App>,id:&str)->ApiResult<Value>{
    let meta=service(app).get(id).map_err(error)?;read(app,&meta["document_id"])?;Ok(meta)
}
pub fn handle(app:&Arc<App>,req:&Request)->ApiResult<Response>{
    if req.method!="POST"{return Err(ApiError::new(405,"method_not_allowed"));}
    if !crate::server::app_token_authorized(app,req){return Err(error("review_not_authorized"));}
    let body=req.json()?;Ok(Response::json(&dispatch(app,&body)?))
}
pub(crate) fn dispatch(app:&Arc<App>,body:&Value)->ApiResult<Value>{
    match body["action"].as_str().unwrap_or(""){
        "prepare"=>{
            if body.as_object().is_none_or(|object|object.keys().any(|key|!["action","document_id","doc_id","generation","review_revision","format","options","suggestedName","suggested_name","call_id"].contains(&key.as_str()))){return Err(error("review_not_authorized"));}
            let document=body.get("document_id").or_else(||body.get("doc_id")).ok_or_else(||error("review_invalid_request"))?;
            if body.get("document_id").is_some()&&body.get("doc_id").is_some()&&body["document_id"]!=body["doc_id"]{return Err(error("review_not_authorized"));}
            let format=body["format"].as_str().unwrap_or("");
            let options=body.get("options").cloned().unwrap_or_else(||json!({}));
            let name=body.get("suggestedName").or_else(||body.get("suggested_name")).and_then(Value::as_str).unwrap_or("document.md");
            let public=json!({"document_id":document,"generation":body["generation"],"review_revision":body["review_revision"],"format":format,"options":options,"suggested_name":name});
            let identity=hash(&serde_json::to_vec(&canonical(&public)).map_err(|_|error("review_invalid_request"))?);
            let call=body["call_id"].as_str().ok_or_else(||error("review_invalid_request"))?;
            if let Some(mut meta)=service(app).lookup_prepare(call,&identity).map_err(error)?{
                read(app,&meta["document_id"])?;
                if meta["state"]=="prepared"&&meta["discarded"]!=true{
                    let frozen=service(app).load(meta["snapshot_id"].as_str().ok_or_else(||error("review_invalid_request"))?).map_err(error)?;
                    meta["content"]=json!(frozen.content);meta["options"]=frozen.options;
                }
                return Ok(meta);
            }
            let snapshot=read(app,document)?;
            let content=snapshot["content"].as_str().ok_or_else(||error("review_invalid_request"))?;
            let resolved=crate::publication_profile::resolve_for_format(format,content,&options).map_err(|e|ApiError::new(422,&e.code))?;
            crate::publication_profile::preflight(format,content,resolved.values()).map_err(|e|ApiError::new(422,&e.code))?;
            let request=json!({"document_id":snapshot["document_id"],"generation":body["generation"],"review_revision":body["review_revision"],
                "call_id":body["call_id"],"format":format,"suggested_name":name,"prepare_identity":identity,"options":resolved.values(),"resolved_options":serde_json::to_value(resolved.clone()).map_err(|_|error("review_invalid_request"))?});
            let mut meta=service(app).prepare(&app.review,&request,&app.paths.assets_dir).map_err(error)?;
            let frozen=service(app).load(meta["snapshot_id"].as_str().ok_or_else(||error("review_invalid_request"))?).map_err(error)?;
            meta["content"]=json!(frozen.content);meta["options"]=frozen.options;Ok(meta)
        },
        "status"=>authorized_snapshot(app,identifier(body)?),
        "runtime"=>{let id=identifier(body)?;authorized_snapshot(app,id)?;service(app).bind_runtime(id,&app.paths.assets_dir).map_err(error)},
        "figures"=>{let id=identifier(body)?;authorized_snapshot(app,id)?;service(app).complete_figures(id,&body["rendered"]).map_err(error)},
        "discard"=>{let id=identifier(body)?;authorized_snapshot(app,id)?;service(app).discard(id).map_err(error)},
        "reconcile"=>{let id=identifier(body)?;authorized_snapshot(app,id)?;let meta=service(app).reconcile(&app.review,id).map_err(error)?;finish_response(app,meta,None)},
        "artifact"=>artifact(app,body),
        "commit"=>commit(app,body,crate::native_dialogs::run),
        _=>Err(error("review_invalid_request")),
    }
}
fn identifier(body:&Value)->ApiResult<&str>{body["snapshot_id"].as_str().filter(|s|!s.is_empty()).ok_or_else(||error("review_invalid_request"))}

// Native copy bridges accept at most 32 MiB. This action produces bytes only:
// no destination authority, output journal, review acceptance or reconciliation.
const MAX_COPY_ARTIFACT_BYTES:usize=32*1024*1024;
#[cfg(test)]
const MAX_COPY_PDF_PAGE_NODES:usize=crate::export_preview::pdf_pages::MAX_NODES;
#[cfg(test)]
const MAX_COPY_PDF_PAGES:usize=crate::export_preview::pdf_pages::MAX_PAGES;
#[cfg(test)]
const MAX_COPY_PDF_PAGE_DEPTH:usize=crate::export_preview::pdf_pages::MAX_DEPTH;
fn artifact(app:&Arc<App>,body:&Value)->ApiResult<Value>{
    artifact_with_renderer(app,body,render_copy_artifact)
}
fn artifact_with_renderer(app:&Arc<App>,body:&Value,
    render:impl FnOnce(&Arc<App>,&crate::export_snapshot::Frozen,&Path,Option<&crate::export_preview::Artifact>)->Result<crate::mdexport::ExportResult,String>)->ApiResult<Value>{
    if body.as_object().is_none_or(|object|object.keys().any(|key|!["action","snapshot_id","task_id"].contains(&key.as_str()))){
        return Err(error("export_snapshot_invalid_request"));
    }
    let id=identifier(body)?;
    let task=match body.get("task_id"){
        Some(value)=>value.as_str().filter(|id|crate::cancel::valid_id(id)).ok_or_else(||error("export_snapshot_invalid_request"))?.to_string(),
        None=>uuid::Uuid::new_v4().to_string(),
    };
    let guard=crate::cancel::register(&task).ok_or_else(||error("export_snapshot_invalid_request"))?;
    let outcome=crate::speech::with_cancel(guard.checker(),||{
        let meta=authorized_snapshot(app,id)?;
        let format=meta["format"].as_str().unwrap_or("");
        if !matches!(format,"html"|"pdf"|"epub"){return Err(error("unsupported_format"));}
        if meta["state"]!="prepared"||meta["discarded"]==true{return Err(error("export_snapshot_unavailable"));}
        if meta["pending_count"].as_u64()!=Some(0){return Err(error("export_snapshot_consent_required"));}
        if meta["figures_complete"]!=true{return Err(error("diagram_client_renderer_required"));}
        let store=service(app);let frozen=store.load(id).map_err(error)?;
        if frozen.review["pending_changes"].as_array().is_none_or(|changes|!changes.is_empty()){
            return Err(error("export_snapshot_consent_required"));
        }
        store.validate_runtime(&frozen,&app.paths.assets_dir).map_err(error)?;
        // The legacy writer reports missing/invalid UTF-8 runtimes as warnings.
        // A transferable artifact must never advertise a blank offline reader.
        if format=="html"{
            for relative in ["marked.min.js","mathjax/tex-svg.js"]{
                let bytes=crate::export_snapshot::read_absolute(&frozen.assets_dir.join(relative),16*1024*1024).map_err(error)?;
                if bytes.is_empty()||std::str::from_utf8(&bytes).is_err(){return Err(error("export_snapshot_resource_changed"));}
            }
        }
        if crate::speech::cancelled(){return Err(error("cancelled"));}
        // Pin the generation-time proof with the exact artifact for the entire
        // response. Eviction or another concurrent producer cannot rebind it.
        let pdf=if format=="pdf"{
            Some(crate::export_preview::prepare_snapshot(&frozen,&app.paths.data_dir).map_err(|message|artifact_render_error(&message))?)
        }else{None};
        let work=tempfile::Builder::new().prefix("export-artifact-").tempdir_in(&app.paths.data_dir)
            .map_err(|_|error("export_snapshot_persistence_failed"))?;
        let output=work.path().join(format!("document.{format}"));
        let rendered=match render(app,&frozen,&output,pdf.as_deref()){
            Ok(result)if result.canceled==Some(true)=>return Ok(json!({"ok":false,"canceled":true,"error_code":"cancelled"})),
            Ok(result)if result.ok=>result,
            Ok(_)=>return Err(error("export_snapshot_render_failed")),
            Err(message)=>{
                let failure=artifact_render_error(&message);
                if failure.code=="cancelled"{return Ok(json!({"ok":false,"canceled":true,"error_code":"cancelled"}));}
                return Err(failure);
            },
        };
        let bytes=crate::export_snapshot::read_absolute(&output,MAX_COPY_ARTIFACT_BYTES).map_err(error)?;
        let pages=if format=="pdf"{
            pdf.as_ref().ok_or_else(||error("export_snapshot_output_unverified"))?
                .verify_generated_pdf_bytes(&bytes,MAX_COPY_ARTIFACT_BYTES).map_err(error)?;
            if !bytes.starts_with(b"%PDF-"){return Err(error("export_snapshot_render_failed"));}
            let document=lopdf::Document::load_mem(&bytes).map_err(|_|error("export_snapshot_render_failed"))?;
            Some(copy_pdf_page_count(&document)?)
        }else if format=="epub"{
            verify_epub_copy(&bytes)?;
            None
        }else{
            if bytes.is_empty()||!bytes.starts_with(b"<!DOCTYPE html>")||std::str::from_utf8(&bytes).is_err(){
                return Err(error("export_snapshot_render_failed"));
            }
            None
        };
        let mut warnings=Vec::new();
        for warning in rendered.warns.unwrap_or_default(){
            let item=crate::api_codes::warn_item(&warning);
            let code=if crate::api_codes::WARN_CODES.contains(&warning.as_str()){warning.as_str()}
                else{item["code"].as_str().unwrap_or(crate::api_codes::WARN_OTHER)};
            if [crate::api_codes::WARN_IMAGE_MISSING,crate::api_codes::WARN_IMAGE_REMOTE,
                crate::api_codes::WARN_IMAGE_UNSUPPORTED,crate::api_codes::WARN_ASSET_COPY_FAILED].contains(&code){
                return Err(error("export_snapshot_resource_missing"));
            }
            // Warning parameters and legacy text can contain private paths.
            warnings.push(json!({"code":code,"params":{}}));
        }
        store.validate_runtime(&frozen,&app.paths.assets_dir).map_err(error)?;
        let current=store.load(id).map_err(error)?;
        if crate::export_preview::snapshot_key(&current)!=crate::export_preview::snapshot_key(&frozen){
            return Err(error("export_snapshot_resource_changed"));
        }
        let current_meta=authorized_snapshot(app,id)?;
        if current_meta["state"]!="prepared"||current_meta["discarded"]==true{return Err(error("export_snapshot_unavailable"));}
        // A newer live proposal is neither exported nor accepted. Only this
        // frozen snapshot's pending set controls copy eligibility.
        use base64::Engine;
        let mut response=json!({"ok":true,"snapshot_id":id,"format":format,
            "mime":match format{"pdf"=>"application/pdf","epub"=>"application/epub+zip",_=>"text/html;charset=utf-8"},
            "encoding":"base64","size":bytes.len(),"sha256":hash(&bytes),
            "bytes_base64":base64::engine::general_purpose::STANDARD.encode(&bytes),
            "exported_copy":true,"artifact_only":true,"warn_items":warnings});
        if let Some(pages)=pages{response["pages"]=json!(pages);response["mode"]=json!("artifact");}
        if format=="epub"{response["mode"]=json!("artifact");}
        Ok(response)
    });
    if guard.is_cancelled(){return Ok(json!({"ok":false,"canceled":true,"error_code":"cancelled"}));}
    outcome
}
fn artifact_render_error(message:&str)->ApiError{
    if message=="export_snapshot_budget"{return error("export_snapshot_budget");}
    if message=="export_snapshot_output_unverified"{return error("export_snapshot_output_unverified");}
    let body=crate::latex_compile::error_body(message);
    ApiError::new(422,body["error_code"].as_str().unwrap_or("export_snapshot_render_failed"))
}
fn copy_pdf_page_count(document:&lopdf::Document)->ApiResult<usize>{
    use crate::export_preview::pdf_pages::{self,CountPolicy,Error};
    pdf_pages::inspect(document,CountPolicy::Ignore,&||{
        if crate::speech::cancelled(){Err("cancelled".into())}else{Ok(())}
    }).map(|pages|pages.len()).map_err(|failure|match failure{
        Error::Budget=>error("export_snapshot_budget"),Error::Interrupted(code)=>ApiError::new(422,code),
        _=>error("export_snapshot_render_failed"),
    })
}
fn render_copy_artifact(app:&Arc<App>,frozen:&crate::export_snapshot::Frozen,output:&Path,
    pdf:Option<&crate::export_preview::Artifact>)->Result<crate::mdexport::ExportResult,String>{
    if frozen.format=="html"{return render_html_artifact(app,frozen,output);}
    if frozen.format=="epub"{
        let resolved:crate::publication_typography::ResolvedOptions=serde_json::from_value(frozen.resolved_options.clone())
            .map_err(|_|"export_snapshot_invalid_request".to_string())?;
        if resolved.values()!=&frozen.options{return Err("export_snapshot_invalid_request".into());}
        // Fresh output in this request's private directory, never a preview
        // cache, user-selected path, or externally supplied ZIP archive.
        return crate::mdexport::export_document_with_resolved_options("epub",&frozen.content,&frozen.base_dir.to_string_lossy(),
            &output.to_string_lossy(),&resolved,&frozen.name,&frozen.assets_dir,&app.paths.data_dir);
    }
    if frozen.format!="pdf"{return Err("unsupported_format".into());}
    let resolved:crate::publication_typography::ResolvedOptions=serde_json::from_value(frozen.resolved_options.clone())
        .map_err(|_|"export_snapshot_invalid_request".to_string())?;
    if resolved.values()!=&frozen.options{return Err("export_snapshot_invalid_request".into());}
    // Reuse the exact frozen layout artifact, without rasterizing a page or
    // probing a device-specific PDF viewer/renderer. Only this private cache
    // chooses the path; no client field can supply a file or another source.
    let artifact=pdf.ok_or("export_snapshot_output_unverified")?;
    if artifact.key!=crate::export_preview::snapshot_key(frozen)||artifact.format!="pdf"||artifact.file!=artifact.pdf{
        return Err("export_snapshot_render_failed".into());
    }
    let bytes=artifact.read_verified_pdf(MAX_COPY_ARTIFACT_BYTES).map_err(str::to_string)?;
    if crate::speech::cancelled(){return Err("cancelled".into());}
    fs::write(output,&bytes).map_err(|_|"export_snapshot_persistence_failed".to_string())?;
    Ok(crate::mdexport::ExportResult{ok:true,path:None,size:Some(bytes.len()as u64),
        warns:Some(artifact.warnings.clone()),error:None,canceled:Some(false)})
}
// This endpoint only consumes its own trusted EPUB writer. Keep its OCF/ZIP32
// framing explicit without reusing the permissive, unbounded Office importer
// or introducing another general ZIP decoder into mobile export.
fn verify_epub_copy(bytes:&[u8])->ApiResult<()>{
    let invalid=||error("export_snapshot_output_unverified");
    if bytes.len()<80{return Err(invalid());}
    let u16_at=|at|u16::from_le_bytes(bytes[at..at+2].try_into().unwrap())as usize;
    let u32_at=|at|u32::from_le_bytes(bytes[at..at+4].try_into().unwrap())as usize;
    let end=bytes.len()-22;
    if &bytes[..4]!=b"PK\x03\x04"||u16_at(6)&!0x800!=0||u16_at(8)!=0||u32_at(18)!=20||u32_at(22)!=20
        ||u16_at(26)!=8||u16_at(28)!=0||&bytes[30..58]!=b"mimetypeapplication/epub+zip"
        ||&bytes[end..end+4]!=b"PK\x05\x06"||u16_at(end+4)!=0||u16_at(end+6)!=0||u16_at(end+20)!=0
        ||u16_at(end+10)<3||u16_at(end+8)!=u16_at(end+10){return Err(invalid());}
    let directory=u32_at(end+16);let size=u32_at(end+12);
    if directory<58||directory.checked_add(size)!=Some(end)||directory.checked_add(46).is_none_or(|n|n>end)
        ||&bytes[directory..directory+4]!=b"PK\x01\x02"{return Err(invalid());}
    Ok(())
}
fn render_html_artifact(app:&Arc<App>,frozen:&crate::export_snapshot::Frozen,output:&Path)->Result<crate::mdexport::ExportResult,String>{
    let resolved:crate::publication_typography::ResolvedOptions=serde_json::from_value(frozen.resolved_options.clone())
        .map_err(|_|"export_snapshot_invalid_request".to_string())?;
    if resolved.values()!=&frozen.options{return Err("export_snapshot_invalid_request".into());}
    let mut result=crate::mdexport::export_document_with_resolved_options("html",&frozen.content,&frozen.base_dir.to_string_lossy(),
        &output.to_string_lossy(),&resolved,&frozen.name,&frozen.assets_dir,&app.paths.data_dir)?;
    if result.ok&&result.canceled!=Some(true){
        let bytes=crate::export_snapshot::read_absolute(output,MAX_COPY_ARTIFACT_BYTES).map_err(str::to_string)?;
        let html=std::str::from_utf8(&bytes).map_err(|_|"export_snapshot_render_failed".to_string())?;
        let html=export_html_fallback::augment(html,MAX_COPY_ARTIFACT_BYTES).map_err(str::to_string)?;
        fs::write(output,html.as_bytes()).map_err(|_|"export_snapshot_persistence_failed".to_string())?;
        result.size=Some(html.len()as u64);
    }
    Ok(result)
}
pub(crate) fn preview(app:&Arc<App>,body:&Value)->ApiResult<Value>{
    let id=identifier(body)?;let meta=authorized_snapshot(app,id)?;if meta["figures_complete"]!=true{return Err(error("diagram_client_renderer_required"));}
    let store=service(app);let frozen=store.load(id).map_err(error)?;store.validate_runtime(&frozen,&app.paths.assets_dir).map_err(error)?;
    let result=if frozen.format=="html"{
        let budget = crate::publication_budget::capture();
        let _fonts = crate::publication_fonts::scope_checked(&app.paths.data_dir, &app.paths.assets_dir, &|| budget.api())?;
        crate::mdexport::html_preview(&frozen.content, &frozen.base_dir.to_string_lossy(), &frozen.options, &frozen.name)
    }else if frozen.format=="epub"{
        crate::epub_preview::prepare(&frozen.content,&frozen.base_dir.to_string_lossy(),&frozen.options,&frozen.name)
    }else if frozen.format=="tex"{
        crate::export_preview::source_snapshot(&frozen,&app.paths.data_dir)
    }else if frozen.format=="pptx"{
        let budget=crate::publication_budget::capture();
        let _fonts=crate::publication_fonts::scope_checked(&app.paths.data_dir,&app.paths.assets_dir,&||budget.api()).map_err(|e|e)?;
        crate::pptx_export::preview(&frozen.content,&frozen.base_dir.to_string_lossy(),&frozen.name,&frozen.options)
    }else if frozen.format=="presentation"{
        crate::export_preview::presentation_snapshot(&frozen)
    }else if crate::image_export::is_image(&frozen.format) {
        let mut layout = frozen.clone();
        layout.format = "pdf".into();
        crate::export_preview::prepare_snapshot(&layout, &app.paths.data_dir)
            .and_then(|artifact| crate::export_preview::preview_for_request(&artifact,body,&app.paths))
            .map(|mut value| {
                value["format"] = json!(frozen.format);
                value["mode"] = json!("image-layout");
                value
            })
    }else{
        crate::export_preview::prepare_snapshot(&frozen,&app.paths.data_dir).and_then(|artifact|crate::export_preview::preview_for_request(&artifact,body,&app.paths))
    }.map_err(|code|ApiError::new(422,crate::latex_compile::error_body(&code)["error_code"].as_str().unwrap_or("export_snapshot_render_failed")))?;
    store.validate_runtime(&frozen,&app.paths.assets_dir).map_err(error)?;Ok(result)
}
fn hash(bytes:&[u8])->String{format!("{:x}",Sha256::digest(bytes))}
fn canonical(value:&Value)->Value{
    match value{
        Value::Object(object)=>{let sorted=object.iter().map(|(key,value)|(key.clone(),canonical(value))).collect::<std::collections::BTreeMap<_,_>>();serde_json::to_value(sorted).unwrap_or(Value::Null)},
        Value::Array(items)=>Value::Array(items.iter().map(canonical).collect()),
        _=>value.clone(),
    }
}
fn file_hash(path:&Path)->ApiResult<Option<String>>{
    match fs::File::open(path){
        Ok(file)=>{if !file.metadata().map_err(|_|error("export_snapshot_output_unverified"))?.is_file(){return Err(error("export_snapshot_output_unverified"));}
            let mut data=Vec::new();file.take((crate::export_snapshot::MAX_SNAPSHOT_BYTES+1)as u64).read_to_end(&mut data).map_err(|_|error("export_snapshot_output_unverified"))?;
            if data.len()>crate::export_snapshot::MAX_SNAPSHOT_BYTES{return Err(error("export_snapshot_budget"));}Ok(Some(hash(&data)))},
        Err(e)if e.kind()==std::io::ErrorKind::NotFound=>Ok(None),
        Err(_)=>Err(error("export_snapshot_output_unverified")),
    }
}
fn target(app:&App,raw:&str,format:&str)->ApiResult<PathBuf>{
    let path=Path::new(raw);if !path.is_absolute(){return Err(error("review_not_authorized"));}
    let extension=path.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase();
    let extension_format=crate::image_export::output_extension(format);
    if extension!=extension_format&&!(extension_format=="html"&&extension=="htm"){return Err(error("export_snapshot_invalid_request"));}
    let parent=dunce::canonicalize(path.parent().ok_or_else(||error("review_not_authorized"))?).map_err(|_|error("export_snapshot_output_unverified"))?;
    let output=parent.join(path.file_name().ok_or_else(||error("review_not_authorized"))?);
    let inside=|root:&Path|{let root=dunce::canonicalize(root).unwrap_or_else(|_|dunce::simplified(root).to_path_buf());if cfg!(windows){let child=output.to_string_lossy().to_ascii_lowercase();let root=root.to_string_lossy().trim_end_matches(['\\','/']).to_ascii_lowercase();child==root||child.starts_with(&(root+"\\"))}else{output.starts_with(root)}};
    if inside(&app.paths.data_dir)||inside(&app.paths.assets_dir){return Err(error("review_not_authorized"));}
    if let Ok(meta)=fs::symlink_metadata(&output){if meta.file_type().is_symlink()||!meta.is_file(){return Err(error("review_not_authorized"));}}
    Ok(output)
}
pub(crate) fn commit(app:&Arc<App>,body:&Value,pick:impl FnOnce(&crate::native_dialogs::Request)->crate::native_dialogs::DialogOutcome)->ApiResult<Value>{
    let id=identifier(body)?;let meta=authorized_snapshot(app,id)?;
    if meta["state"]=="prepared"&&meta["pending_count"].as_u64().unwrap_or(0)>0&&body["accept_pending"]!=true{return Err(error("export_snapshot_consent_required"));}
    let store=service(app);
    if meta["state"]!="prepared"{
        if let Some(requested)=body.get("out_path").or_else(||body.get("outPath")).and_then(Value::as_str).filter(|s|!s.is_empty()){
            let recorded=meta.pointer("/output/target").and_then(Value::as_str).ok_or_else(||error("export_snapshot_commit_conflict"))?;
            let normalized=target(app,requested,meta["format"].as_str().unwrap_or(""))?;
            let equal=if cfg!(windows){normalized.to_string_lossy().eq_ignore_ascii_case(&dunce::simplified(Path::new(recorded)).to_string_lossy())}else{normalized==Path::new(recorded)};
            if !equal{return Err(error("export_snapshot_commit_conflict"));}
        }
        let done=store.reconcile(&app.review,id).map_err(error)?;return finish_response(app,done,None);
    }
    if meta["runtime_ready"]==false{store.bind_runtime(id,&app.paths.assets_dir).map_err(error)?;}
    let frozen=store.load(id).map_err(error)?;store.validate_runtime(&frozen,&app.paths.assets_dir).map_err(error)?;
    let task_id=body["task_id"].as_str().filter(|s|crate::cancel::valid_id(s)).map(str::to_string).unwrap_or_else(||uuid::Uuid::new_v4().to_string());
    let guard=crate::cancel::register(&task_id).ok_or_else(||error("review_invalid_request"))?;
    let raw=body.get("out_path").or_else(||body.get("outPath")).and_then(Value::as_str).unwrap_or("");
    let raw=if raw.is_empty(){
        use crate::native_dialogs::{DialogOutcome,DialogShape,Request as Dialog};
        let request=Dialog::new(DialogShape::Export).name(&frozen.name).export(&frozen.format);
        match pick(&request){DialogOutcome::Picked(paths)if !paths.is_empty()=>paths[0].clone(),DialogOutcome::Unavailable=>return Err(error("dialog_unavailable")),_=>return Ok(json!({"ok":false,"canceled":true}))}
    }else{raw.to_string()};
    if guard.is_cancelled(){return Ok(json!({"ok":false,"error_code":"cancelled","canceled":true}));}
    let output=target(app,&raw,&frozen.format)?;let before=file_hash(&output)?;
    if body["overwrite"]==false&&before.is_some(){return Err(error("export_snapshot_commit_conflict"));}
    let work=tempfile::Builder::new().prefix("export-render-").tempdir_in(&app.paths.data_dir).map_err(|_|error("export_snapshot_persistence_failed"))?;
    let artifact=work.path().join(output.file_name().ok_or_else(||error("export_snapshot_invalid_request"))?);
    let resolved:crate::publication_typography::ResolvedOptions=serde_json::from_value(frozen.resolved_options.clone()).map_err(|_|error("export_snapshot_invalid_request"))?;
    if resolved.values()!=&frozen.options{return Err(error("export_snapshot_invalid_request"));}
    let cached=crate::export_preview::cached(&crate::export_preview::snapshot_key(&frozen));
    let mut verified_pdf=None;
    let rendered=if let Some(cached)=cached.as_ref(){
        if frozen.format=="pdf"{
            // The cache key binds inputs, not the bytes currently at its path.
            // Keep the generation-verified owned bytes through intent, publish
            // and finish; never copy a path and then bless its replacement.
            let bytes=match crate::speech::with_cancel(guard.checker(),||cached.read_verified_pdf(crate::export_snapshot::MAX_SNAPSHOT_BYTES)){
                Err("cancelled")=>return Ok(json!({"ok":false,"canceled":true,"error_code":"cancelled"})),
                outcome=>outcome.map_err(error)?,
            };
            let size=bytes.len()as u64;verified_pdf=Some(bytes);
            Ok(crate::mdexport::ExportResult{ok:true,path:None,size:Some(size),warns:Some(cached.warnings.clone()),error:None,canceled:Some(false)})
        }else{
            fs::copy(&cached.file,&artifact).map_err(|_|"export_snapshot_render_failed".to_string()).map(|size|crate::mdexport::ExportResult{ok:true,path:Some(artifact.to_string_lossy().into_owned()),size:Some(size),warns:Some(cached.warnings.clone()),error:None,canceled:Some(false)})
        }
    }else{crate::speech::with_cancel(guard.checker(),||crate::mdexport::export_document_with_resolved_options(&frozen.format,&frozen.content,&frozen.base_dir.to_string_lossy(),&artifact.to_string_lossy(),&resolved,&frozen.name,&frozen.assets_dir,&app.paths.data_dir))};
    let rendered=match rendered{Ok(result)if result.ok=>result,Ok(_)=>return Err(error("export_snapshot_render_failed")),Err(message)=>{
        let code=crate::latex_compile::error_body(&message)["error_code"].as_str().unwrap_or("export_snapshot_render_failed").to_string();
        return Ok(json!({"ok":false,"error_code":code}));
    }};
    let mut bytes=match verified_pdf{Some(bytes)=>bytes,None=>fs::read(&artifact).map_err(|_|error("export_snapshot_render_failed"))?};
    if bytes.len()>crate::export_snapshot::MAX_SNAPSHOT_BYTES{return Err(error("export_snapshot_budget"));}
    store.validate_runtime(&frozen,&app.paths.assets_dir).map_err(error)?;
    let mut dependencies=Vec::<(PathBuf,String)>::new();let mut dependency_bytes=Vec::new();let mut bundle_bytes=bytes.len();let mut resource_destination=None;
    if frozen.format=="tex"{
        let stem=output.file_stem().and_then(|s|s.to_str()).ok_or_else(||error("export_snapshot_invalid_request"))?;
        let folder=work.path().join(format!("{stem}.assets"));
        if folder.is_dir(){
            let resource_root=output.parent().unwrap().join("readmd-assets");
            if fs::symlink_metadata(&resource_root).is_ok_and(|meta|meta.file_type().is_symlink()){return Err(error("review_not_authorized"));}
            let destination=resource_root.join(format!("export-{id}"));resource_destination=Some(destination.clone());
            // TeX writer produces flat, owned resources. Reject unexpected
            // directories rather than silently publishing only half a bundle.
            for entry in fs::read_dir(&folder).map_err(|_|error("export_snapshot_render_failed"))?{
                let entry=entry.map_err(|_|error("export_snapshot_render_failed"))?;if !entry.file_type().map_err(|_|error("export_snapshot_render_failed"))?.is_file(){return Err(error("export_snapshot_render_failed"));}
                let data=fs::read(entry.path()).map_err(|_|error("export_snapshot_render_failed"))?;
                bundle_bytes=bundle_bytes.checked_add(data.len()).ok_or_else(||error("export_snapshot_budget"))?;
                if bundle_bytes>crate::export_snapshot::MAX_SNAPSHOT_BYTES{return Err(error("export_snapshot_budget"));}
                if data.len()>16*1024*1024||dependencies.len()>=256{return Err(error("export_snapshot_budget"));}
                let path=destination.join(entry.file_name());dependencies.push((path.clone(),hash(&data)));dependency_bytes.push((path,data));
            }
            let text=String::from_utf8(bytes).map_err(|_|error("export_snapshot_render_failed"))?;
            bytes=text.replace(&format!("{stem}.assets/"),&format!("readmd-assets/export-{id}/")).into_bytes();
        }
    }
    // This mutex only orders writers. Recover its unit guard like the other
    // save services; the journal and target checks below validate disk state.
    let _saving=crate::document_history::SAVE_LOCK.lock().unwrap_or_else(|e|e.into_inner());
    if file_hash(&output)?!=before{return Err(error("export_snapshot_commit_conflict"));}
    if guard.is_cancelled(){return Ok(json!({"ok":false,"canceled":true,"error_code":"cancelled"}));}
    // Cancel is finalized before recording an output intent. Afterwards the
    // journal precedes every write and survives any following I/O failure.
    if !guard.try_commit(){return Ok(json!({"ok":false,"canceled":true,"error_code":"cancelled"}));}
    store.begin_commit_bundle(id,&output,before.as_deref(),&hash(&bytes),&dependencies).map_err(error)?;
    if file_hash(&output)?!=before{return Err(error("export_snapshot_commit_conflict"));}
    if let Some(destination)=resource_destination{
        let parent=destination.parent().unwrap();fs::create_dir_all(parent).map_err(|_|error("export_snapshot_persistence_failed"))?;
        if fs::symlink_metadata(parent).map_err(|_|error("export_snapshot_persistence_failed"))?.file_type().is_symlink(){return Err(error("review_not_authorized"));}
        fs::create_dir(&destination).map_err(|_|error("export_snapshot_commit_conflict"))?;
    }
    for(path,data)in dependency_bytes{
        let mut file=fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(|_|error("export_snapshot_persistence_failed"))?;
        use std::io::Write;file.write_all(&data).and_then(|_|file.sync_all()).map_err(|_|error("export_snapshot_persistence_failed"))?;
    }
    if before.is_none(){
        use std::io::Write;let mut temp=tempfile::Builder::new().prefix(".readmd-export-").tempfile_in(output.parent().unwrap()).map_err(|_|error("export_snapshot_persistence_failed"))?;
        temp.write_all(&bytes).and_then(|_|temp.as_file().sync_all()).map_err(|_|error("export_snapshot_persistence_failed"))?;
        temp.persist_noclobber(&output).map_err(|_|error("export_snapshot_output_unverified"))?;
    }else{crate::content::write_bytes_atomic(&output,&bytes).map_err(|_|error("export_snapshot_output_unverified"))?;}
    finish_response(app,store.finish(&app.review,id).map_err(error)?,rendered.warns)
}
fn finish_response(app:&Arc<App>,meta:Value,warnings:Option<Vec<String>>)->ApiResult<Value>{
    let finished=matches!(meta["state"].as_str(),Some("finished"|"acceptance_conflict"));
    let target=meta.pointer("/output/target").cloned().unwrap_or(Value::Null);
    let snapshot=read(app,&meta["document_id"])?;
    let size=target.as_str().and_then(|p|fs::metadata(p).ok()).map(|m|m.len());
    // The store checks all paths without following redirected/reparse entries.
    // A same-hash file behind a replacement symlink is not this output.
    let output_verified=meta["artifact_current"]==true;
    let mut result=json!({"ok":output_verified,"path":target,"size":size,"snapshot_id":meta["snapshot_id"],"snapshot_state":meta["state"],
        "warns":warnings.unwrap_or_default(),"review":snapshot,"review_conflicts":meta.pointer("/receipt/conflict_ids").cloned().unwrap_or_else(||json!([])),
        "finalization_pending":!finished&&output_verified,"review_receipt":meta.get("receipt"),"error_code":meta.get("error_code")});
    if output_verified {result.as_object_mut().unwrap().remove("error_code");}else{result["error_code"]=json!("export_snapshot_output_unverified");}
    crate::api_codes::attach_warn_items(&mut result);Ok(result)
}

/// Legacy callers cannot export a known reviewed document behind the user's
/// consent. Explicitly unrelated raw Markdown remains a supported legacy input.
pub(crate) fn legacy_guard(app:&Arc<App>,body:&Value)->ApiResult<()>{
    if !app.paths.data_dir.join("review.sqlite3").is_file(){return Ok(());}
    let explicit=body.get("review_session").and_then(|s|s.get("document_id")).or_else(||body.get("document_id"));
    let source_path=body.get("source_path").and_then(Value::as_str);
    let found=if let Some(id)=explicit{Some(read(app,id)?)}else if let Some(path)=source_path{
        if !path.starts_with("draft:")&&crate::server::review_authorized_path(path).is_none(){return Err(error("review_not_authorized"));}
        let lookup=app.review.handle(&json!({"action":"lookup","path":path})).map_err(error)?;
        if lookup["found"]==true{return Err(error("export_snapshot_consent_required"));}None
    }else{
        let name=body.get("suggestedName").or_else(||body.get("suggested_name")).and_then(Value::as_str);
        let base=body.get("baseDir").or_else(||body.get("base_dir")).and_then(Value::as_str);
        if let(Some(name),Some(base))=(name,base){
            let path=Path::new(base).join(name);if let Some(path)=crate::server::review_authorized_path(&path.to_string_lossy()){
                let lookup=app.review.handle(&json!({"action":"lookup","path":path.to_string_lossy()})).map_err(error)?;
                if lookup["found"]==true{Some(read(app,&lookup["snapshot"]["document_id"])?) }else{None}
            }else{None}
        }else{None}
    };
    if found.is_some_and(|s|s["changes"].as_array().is_some_and(|all|all.iter().any(|c|c["decision"]=="pending"||c["decision"]=="conflict"))){return Err(error("export_snapshot_consent_required"));}
    Ok(())
}

#[cfg(test)]
#[path="export_snapshot_api_tests.rs"]
mod tests;

#[cfg(test)]
#[path="export_snapshot_artifact_tests.rs"]
mod artifact_tests;
