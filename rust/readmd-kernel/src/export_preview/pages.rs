use super::Artifact;
use crate::{image_export, paths::AppPaths, publication_budget};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::path::Path;

const MAX_PDF_BYTES: u64 = super::pdf_pages::MAX_BYTES as u64;

fn read_pdf(path: &Path) -> Result<Vec<u8>, String> {
    publication_budget::check()?;
    let parent=dunce::canonicalize(path.parent().ok_or("preview_expired")?).map_err(|_|"preview_expired")?;
    let path=parent.join(path.file_name().ok_or("preview_expired")?);
    let bytes=crate::export_snapshot::read_absolute(&path,MAX_PDF_BYTES as usize).map_err(|code|
        if code=="export_snapshot_budget"{"preview_too_large"}else{"preview_expired"})?;
    publication_budget::check()?;
    Ok(bytes)
}
fn checked_pdf<'a>(bytes:&'a[u8],budget:&publication_budget::Check)->Result<super::pdf_pages::CheckedPdf<'a>,String>{
    super::pdf_pages::CheckedPdf::parse(bytes,&||budget.check()).map_err(super::pdf_pages::Error::preview)
}

// Older PDFium workers send their native BMP raster. Preserve legacy packs
// while returning a real PNG to page-image consumers on every platform.
fn preview_png(bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Ok(bytes);
    }
    let raster = image::load_from_memory_with_format(&bytes, image::ImageFormat::Bmp)
        .map_err(|_| "preview_generation_failed")?;
    publication_budget::check()?;
    let mut png = std::io::Cursor::new(Vec::new());
    raster
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|_| "preview_generation_failed")?;
    Ok(png.into_inner())
}

// Match the visible sheet used by the native page rasterizers. Page trees
// can define each of these attributes at a different ancestor.
fn sheet_bounds(doc: &lopdf::Document, id: lopdf::ObjectId) -> Option<[f64; 4]> {
    let mut node = id;
    let mut media = None;
    let mut crop = None;
    let mut rotation = None;
    for _ in 0..64 {
        let dict = doc.get_object(node).ok()?.as_dict().ok()?;
        let resolved = |key: &[u8]| {
            doc.dereference(dict.get(key).ok()?)
                .ok()
                .map(|(_, value)| value)
        };
        let rect = |key: &[u8]| {
            let values = resolved(key)?.as_array().ok()?;
            let coord = |i: usize| {
                let (_, v) = doc.dereference(values.get(i)?).ok()?;
                Some(f64::from(v.as_float().ok()?))
            };
            let bounds = [coord(0)?, coord(1)?, coord(2)?, coord(3)?];
            (values.len() == 4
                && bounds.iter().all(|v| v.is_finite())
                && bounds[0] < bounds[2]
                && bounds[1] < bounds[3])
                .then_some(bounds)
        };
        media = media.or_else(|| rect(b"MediaBox"));
        crop = crop.or_else(|| rect(b"CropBox"));
        rotation = rotation.or_else(|| resolved(b"Rotate")?.as_i64().ok());
        if media.is_some() && crop.is_some() && rotation.is_some() {
            break;
        }
        let Ok(parent) = dict.get(b"Parent").and_then(|value| value.as_reference()) else {
            break;
        };
        node = parent;
    }
    let media = media?;
    let [x0, y0, x1, y1] = crop.unwrap_or(media);
    let (x0, y0, x1, y1) = (
        x0.max(media[0]),
        y0.max(media[1]),
        x1.min(media[2]),
        y1.min(media[3]),
    );
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    if rotation.unwrap_or(0).rem_euclid(180) == 90 {
        Some([0.0, 0.0, y1 - y0, x1 - x0])
    } else {
        Some([x0, y0, x1, y1])
    }
}

fn describe_page(
    doc: &lopdf::Document,
    id: lopdf::ObjectId,
    number: u32,
    include_text: bool,
    budget:&publication_budget::Check,
) -> Result<(Vec<f64>, String),String> {
    budget.check()?;
    let dimensions = sheet_bounds(doc, id).map(Vec::from).unwrap_or_default();
    let text = if include_text {
        let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| doc.extract_text(&[number])));
        budget.check()?;
        result
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default()
    } else {
        String::new()
    };
    budget.check()?;Ok((dimensions, text))
}

pub(crate) fn preview_for_request(
    artifact: &Artifact,
    body: &Value,
    paths: &AppPaths,
) -> Result<Value, String> {
    payload(
        artifact,
        body["delivery"].as_str() == Some("pages"),
        &paths.data_dir,
        &paths.assets_dir,
    )
}

pub(super) fn payload(
    artifact: &Artifact,
    paged: bool,
    data: &Path,
    assets: &Path,
) -> Result<Value, String> {
    let budget = publication_budget::capture();
    let pdf = read_pdf(&artifact.pdf)?;
    let checked=checked_pdf(&pdf,&budget)?;let document=checked.document();let pages=checked.pages();
    let first = pages.first().ok_or("invalid_page_range")?;
    budget.check()?;
    let rendered = image_export::raster_page(&pdf, &artifact.pdf, 0, data, assets);
    budget.check()?;
    let first_page = match rendered {
        Ok(bytes) => Some(STANDARD.encode(preview_png(bytes)?)),
        Err(error) if budget.interrupted(&error) => return Err(error),
        // Legacy consumers can display the PDF themselves; the desktop client
        // can install its page renderer or retry and must see the actual error.
        Err(error) if paged => return Err(error),
        Err(_) => None,
    };
    let need_pdf = !paged;
    let (dimensions, page_text) =
        describe_page(&document, *first, 1, paged && first_page.is_some(),&budget)?;
    let text = if paged && first_page.is_some() {
        page_text
    } else {
        let result=crate::pdf_text::extract_preview(&checked,&||budget.check());
        budget.check()?;
        match result{Ok(text)=>text,Err(code)if budget.interrupted(&code)=>return Err(code),Err(_)=>String::new()}
    };
    let mut value = json!({
        "ok":true, "key":artifact.key, "format":artifact.format, "firstPage":first_page,
        "pages":pages.len(), "dimensions":dimensions, "text":text,
        "mode":if artifact.format=="pdf" {"artifact"} else {"shared-layout"},
        "previewEngine":artifact.projection_engine, "sourceMap":artifact.source_map,
        "warnings":artifact.warnings
    });
    if need_pdf {
        value["pdf"] = Value::String(STANDARD.encode(pdf));
    }
    budget.check()?;
    Ok(value)
}

pub(crate) fn page_for_request(
    artifact: &Artifact,
    index: usize,
    paths: &AppPaths,
) -> Result<Value, String> {
    page(artifact, index, &paths.data_dir, &paths.assets_dir)
}

pub(super) fn page(
    artifact: &Artifact,
    index: usize,
    data: &Path,
    assets: &Path,
) -> Result<Value, String> {
    publication_budget::run(
        "pdf",
        &json!({"pdf":{"engine":artifact.projection_engine}}),
        || {
            if index == 0 {
                return Err("invalid_page_range".into());
            }
            let budget=publication_budget::capture();
            let pdf = read_pdf(&artifact.pdf)?;
            let checked=checked_pdf(&pdf,&budget)?;let doc=checked.document();let pages=checked.pages();
            let n = u32::try_from(index).map_err(|_| "invalid_page_range")?;
            let id = pages
                .get(index-1)
                .copied()
                .ok_or("invalid_page_range")?;
            let (dimensions, text) = describe_page(&doc, id, n, true,&budget)?;
            let png = preview_png(image_export::raster_page(
                &pdf,
                &artifact.pdf,
                index - 1,
                data,
                assets,
            )?)?;
            publication_budget::check()?;
            Ok(
                json!({"ok":true, "key":artifact.key, "page":index, "png":STANDARD.encode(png),"dimensions":dimensions,"text":text}),
            )
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Document, Object};
    fn artifact(count:i64,format:&str)->Artifact{
        artifact_document(super::super::pdf_pages::tests::document(count),format)
    }
    fn artifact_document(document:Document,format:&str)->Artifact{
        let directory=tempfile::tempdir().unwrap();let pdf=directory.path().join("layout.pdf");
        std::fs::write(&pdf,super::super::pdf_pages::tests::bytes(document)).unwrap();
        Artifact{key:uuid::Uuid::new_v4().to_string(),file:if format=="pdf"{pdf.clone()}else{directory.path().join("document.docx")},
            pdf,format:format.into(),warnings:Vec::new(),projection_engine:"rust".into(),source_map:None,generated_pdf:None,
            _directory:directory,created:std::time::Instant::now()}
    }
    #[test]
    fn normal_pdf_and_word_projection_keep_the_same_bytes_text_dimensions_and_payload_fields(){
        for format in ["pdf","docx"]{
            let artifact=artifact(1,format);let root=artifact.pdf.parent().unwrap();let expected=std::fs::read(&artifact.pdf).unwrap();
            let result=payload(&artifact,false,root,root).unwrap();
            assert_eq!(result["ok"],true);assert_eq!(result["pages"],1);assert_eq!(result["format"],format);
            assert_eq!(result["mode"],if format=="pdf"{"artifact"}else{"shared-layout"});
            assert_eq!(result["dimensions"],json!([0.0,0.0,200.0,300.0]));assert!(result["text"].as_str().unwrap().contains("Preview body"));
            assert_eq!(STANDARD.decode(result["pdf"].as_str().unwrap()).unwrap(),expected);
            assert!(result.get("firstPage").is_some());assert_eq!(result["warnings"],json!([]));
        }
    }
    #[test]
    fn invalid_counts_are_rejected_before_full_preview_page_text_or_device_rendering(){
        // The i64::MAX case is exercised directly at the checked-buffer gate;
        // keep this whole rendering-path regression safe if that gate regresses.
        for count in [-1,0,2,super::super::pdf_pages::MAX_PAGES as i64+1]{
            let artifact=artifact(count,"pdf");let root=artifact.pdf.parent().unwrap();
            assert_eq!(payload(&artifact,false,root,root).unwrap_err(),"pdf_invalid");
            assert_eq!(payload(&artifact,true,root,root).unwrap_err(),"pdf_invalid");
            assert_eq!(page(&artifact,1,root,root).unwrap_err(),"pdf_invalid");
        }
    }
    #[test]
    fn cached_page_api_returns_a_structured_rejection_for_forged_counts(){
        let artifact=super::super::publish(artifact(2,"pdf"));let root=tempfile::tempdir().unwrap();
        let app=std::sync::Arc::new(crate::App::bootstrap(AppPaths::with_dirs(&root.path().join("data"),root.path(),root.path())).unwrap());
        let(status,result)=crate::server::call_in_process(&app,"POST","/api/export/preview",Some(&json!({"key":artifact.key,"page":1})));
        assert_eq!(status,200);assert_eq!(result["ok"],false);assert_eq!(result["error_code"],"pdf_invalid");assert_eq!(result["error"],"pdf_invalid");
        assert!(result.get("png").is_none());assert!(result.get("pages").is_none());
    }
    #[test]
    fn inconsistent_parent_is_rejected_by_full_page_and_cached_api_without_changing_the_pdf(){
        for format in ["pdf","docx"]{
            let mut doc=super::super::pdf_pages::tests::document(1);
            let(root,_,page_id)=super::super::pdf_pages::tests::nested_ids(&doc);
            // This acyclic mismatch is safe even if the gate regresses; self
            // cycles are tested only at the gate, never through text extraction.
            doc.get_object_mut(page_id).unwrap().as_dict_mut().unwrap().set("Parent",root);
            let artifact=artifact_document(doc,format);let root=artifact.pdf.parent().unwrap();
            let original=std::fs::read(&artifact.pdf).unwrap();
            assert_eq!(payload(&artifact,false,root,root).unwrap_err(),"pdf_invalid");
            assert_eq!(payload(&artifact,true,root,root).unwrap_err(),"pdf_invalid");
            assert_eq!(page(&artifact,1,root,root).unwrap_err(),"pdf_invalid");
            let artifact=super::super::publish(artifact);let root=tempfile::tempdir().unwrap();
            let app=std::sync::Arc::new(crate::App::bootstrap(AppPaths::with_dirs(&root.path().join("data"),root.path(),root.path())).unwrap());
            let(status,result)=crate::server::call_in_process(&app,"POST","/api/export/preview",Some(&json!({"key":artifact.key,"page":1})));
            assert_eq!(status,200);assert_eq!(result["ok"],false);assert_eq!(result["error_code"],"pdf_invalid");assert_eq!(result["error"],"pdf_invalid");
            assert!(result.get("png").is_none());assert!(result.get("pages").is_none());
            assert_eq!(std::fs::read(&artifact.pdf).unwrap(),original);
        }
    }
    #[test]
    fn cancelled_preview_does_not_publish_even_with_a_valid_tree(){
        let artifact=artifact(1,"pdf");let root=artifact.pdf.parent().unwrap();
        crate::speech::with_cancel(std::sync::Arc::new(||true),||{
            assert_eq!(payload(&artifact,false,root,root).unwrap_err(),"cancelled");
            assert_eq!(page(&artifact,1,root,root).unwrap_err(),"cancelled");
        });
    }

    #[test]
    fn thumbnail_and_full_preview_use_the_rotated_visible_sheet() {
        let mut doc = Document::new();
        let media = doc.add_object(Object::from(vec![
            0.into(),
            0.into(),
            600.into(),
            800.into(),
        ]));
        let root = doc.add_object(dictionary! {"MediaBox"=>media,"Rotate"=>-90});
        let branch = doc.add_object(dictionary! {"Parent"=>root,"CropBox"=>vec![10.into(), 20.into(), 510.into(), 900.into()]});
        let rotated = doc.add_object(dictionary! {"Parent"=>branch});
        let upright = doc.add_object(dictionary! {"Parent"=>branch,"Rotate"=>0});
        assert_eq!(sheet_bounds(&doc, rotated), Some([0., 0., 780., 500.]));
        assert_eq!(sheet_bounds(&doc, upright), Some([10., 20., 510., 800.]));
    }
}
