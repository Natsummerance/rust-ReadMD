use super::*;
use crate::export_preview::pdf_pages::{CheckedPdf,tests::{bytes,document,nested_ids}};
use std::sync::atomic::{AtomicBool,Ordering};

#[test]
fn real_rich_text_reparse_uses_the_exact_count_verified_buffer(){
    let bytes=bytes(document(1));let checked=CheckedPdf::parse(&bytes,&||Ok(())).ok().unwrap();
    let called=AtomicBool::new(false);
    let text=extract_with(checked.document(),checked.bytes(),&||Ok(()),|actual|{
        assert_eq!(actual,bytes);called.store(true,Ordering::SeqCst);pdf_extract::extract_text_from_mem(actual)
    }).unwrap();
    assert!(called.load(Ordering::SeqCst));assert!(text.contains("Preview body"));
    assert!(extract_preview(&checked,&||Ok(())).unwrap().contains("Preview body"));
}
#[test]
fn real_rich_reparse_can_inherit_resources_and_box_from_an_absent_or_null_parent_root(){
    for null_parent in [false,true]{
        let mut doc=document(1);let(root,_,page)=nested_ids(&doc);
        let page=doc.get_object_mut(page).unwrap().as_dict_mut().unwrap();
        let resources=page.remove(b"Resources").unwrap();let media_box=page.remove(b"MediaBox").unwrap();
        let root=doc.get_object_mut(root).unwrap().as_dict_mut().unwrap();
        root.set("Resources",resources);root.set("MediaBox",media_box);
        if null_parent{root.set("Parent",lopdf::Object::Null);}
        let bytes=bytes(doc);let checked=CheckedPdf::parse(&bytes,&||Ok(())).ok().unwrap();
        // Only a checked buffer is ever given to the real recursive consumer.
        assert!(pdf_extract::extract_text_from_mem(checked.bytes()).unwrap().contains("Preview body"));
        assert!(extract_preview(&checked,&||Ok(())).unwrap().contains("Preview body"));
    }
}
#[test]
fn interruption_after_actual_rich_reparse_cannot_be_swallowed_as_text_or_fallback(){
    for code in ["cancelled","latex_timeout"]{
        let bytes=bytes(document(1));let checked=CheckedPdf::parse(&bytes,&||Ok(())).ok().unwrap();
        let stopped=AtomicBool::new(false);
        let result=extract_with(checked.document(),checked.bytes(),&||if stopped.load(Ordering::SeqCst){Err(code.into())}else{Ok(())},|actual|{
            let result=pdf_extract::extract_text_from_mem(actual);stopped.store(true,Ordering::SeqCst);result
        });
        assert_eq!(result.unwrap_err(),code);
    }
}
#[test]
fn optional_rich_failure_still_uses_the_existing_lopdf_text_projection(){
    let bytes=bytes(document(1));let checked=CheckedPdf::parse(&bytes,&||Ok(())).ok().unwrap();
    let text=extract_with(checked.document(),checked.bytes(),&||Ok(()),|_|Err(pdf_extract::OutputError::IoError(std::io::ErrorKind::InvalidData.into()))).unwrap();
    assert!(text.contains("Preview body"));
}
