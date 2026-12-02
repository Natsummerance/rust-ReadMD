//! Publication resources belong to an application profile, never the host's
//! font installation. A scope pins its private files for the whole operation.
use std::{cell::RefCell,collections::BTreeMap,path::{Path,PathBuf},sync::{Arc,atomic::{AtomicUsize,Ordering}}};
pub const MATH:&[u8]=include_bytes!("../../../assets/fonts/STIXTwoMath-Regular.ttf");
pub(crate) const CORE_TEXT_FALLBACK:&[u8]=include_bytes!("../../../assets/fonts/DejaVuSans.ttf");
pub(crate) const CORE_TEXT_FALLBACK_LICENSE:&[u8]=include_bytes!("../../../assets/fonts/DejaVuSans.LICENSE.txt");
/// One reviewed, unmodified regular face; no other Waree styles are bundled.
pub(crate) const CORE_THAI_FALLBACK:&[u8]=include_bytes!("../../../assets/fonts/Waree-Regular.otf");
pub(crate) const CORE_THAI_FALLBACK_LICENSE:&[u8]=include_bytes!("../../../assets/fonts/Waree.LICENSE.txt");
/// Keep ordinary typefaces unchanged. Supplemental-plane text can use the
/// same reviewed outline font in the native renderer and managed engines.
pub(crate) fn core_text_fallback_character(character:char)->bool {
    character as u32>0xffff && ttf_parser::Face::parse(CORE_TEXT_FALLBACK,0).ok()
        .and_then(|face|face.glyph_index(character)).is_some_and(|glyph|glyph.0!=0)
}
pub(crate) fn needs_core_text_fallback(text:&str)->bool {
    if !text.chars().any(|character|character as u32>0xffff){return false;}
    let Ok(face)=ttf_parser::Face::parse(CORE_TEXT_FALLBACK,0)else{return false;};
    text.chars().any(|character|character as u32>0xffff&&face.glyph_index(character).is_some_and(|glyph|glyph.0!=0))
}
pub const VERSION:&str="2026.10.10";
static ACTIVE:AtomicUsize=AtomicUsize::new(0);
pub(crate) const FROZEN_FILES:[&str;7]=[
    "fonts/ReadMDSansSC-Regular.ttf","fonts/ReadMDSansSC-Bold.ttf",
    "fonts/ReadMDSerifSC-Regular.ttf","fonts/ReadMDSerifSC-Bold.ttf",
    "licenses/NotoSansSC-OFL.txt","licenses/NotoSerifSC-OFL.txt","NOTICE",
];
/// These are the same owned observations whose hashes and glyphs were checked
/// by the bundled resource validator. Consumers never reopen their paths.
#[derive(Debug)]
pub(crate) struct FrozenFiles{files:BTreeMap<String,Arc<Vec<u8>>>,lock_revision:Option<String>}
impl FrozenFiles{
    pub(crate) fn new(files:BTreeMap<String,Arc<Vec<u8>>>)->Result<Self,String>{
        if files.len()!=FROZEN_FILES.len()||FROZEN_FILES.iter().any(|name|!files.contains_key(*name))
            ||files.values().any(|bytes|bytes.len()>16*1024*1024)
            ||files.values().try_fold(0usize,|total,bytes|total.checked_add(bytes.len())).is_none_or(|total|total>64*1024*1024){
            return Err("publication_fonts_unavailable".into());
        }
        Ok(Self{files,lock_revision:None})
    }
    pub(crate) fn with_lock_revision(mut self,revision:String)->Self{self.lock_revision=Some(revision);self}
    pub(crate) fn read_file(&self,relative:&str)->Result<Arc<Vec<u8>>,String>{
        self.files.get(relative).cloned().ok_or_else(||"publication_fonts_unavailable".into())
    }
    pub(crate) fn face(&self,name:&str,bold:bool)->Arc<Vec<u8>>{
        // Construction requires every one of these four constant keys.
        self.files[face_name(name,bold)].clone()
    }
}
fn face_name(name:&str,bold:bool)->&'static str{
    match (family(name)=="ReadMD Serif SC",bold){
        (false,false)=>FROZEN_FILES[0],(false,true)=>FROZEN_FILES[1],
        (true,false)=>FROZEN_FILES[2],(true,true)=>FROZEN_FILES[3],
    }
}
#[derive(Debug,Clone)]
pub struct Resources{pub sans:PathBuf,pub serif:PathBuf,pub fingerprint:String,pub(crate) frozen:Option<Arc<FrozenFiles>>}
impl Resources{
    pub(crate) fn face_path(&self,name:&str,bold:bool)->PathBuf{
        let regular=if family(name)=="ReadMD Serif SC"{&self.serif}else{&self.sans};
        if bold{regular.with_file_name(regular.file_name().unwrap_or_default().to_string_lossy().replace("-Regular","-Bold"))}else{regular.clone()}
    }
    pub(crate) fn read_face(&self,name:&str,bold:bool)->Result<Arc<Vec<u8>>,String>{
        if let Some(files)=&self.frozen{return Ok(files.face(name,bold));}
        std::fs::read(self.face_path(name,bold)).map(Arc::new).map_err(|_|"publication_fonts_unavailable".into())
    }
    pub(crate) fn read_file(&self,relative:&str)->Result<Arc<Vec<u8>>,String>{
        if !FROZEN_FILES.contains(&relative){return Err("publication_fonts_unavailable".into());}
        if let Some(files)=&self.frozen{return files.read_file(relative);}
        let root=self.sans.parent().and_then(Path::parent).ok_or("publication_fonts_unavailable")?;
        std::fs::read(root.join(relative)).map(Arc::new).map_err(|_|"publication_fonts_unavailable".into())
    }
}
thread_local!{static CURRENT:RefCell<Option<Arc<Resources>>>=const{RefCell::new(None)};}
#[derive(Clone)]
struct SnapshotBinding{
    directory:PathBuf,directory_identity:crate::document_operations::FileIdentity,
    lock:crate::document_operations::FileFingerprint,resources:Arc<Resources>,
}
thread_local!{static SNAPSHOT:RefCell<Option<SnapshotBinding>>=const{RefCell::new(None)};}
/// Explicit, thread-bound permission to reuse one active bundle for exactly
/// one authorized snapshot directory. Normal readiness/runtime checks stay fresh.
pub(crate) struct SnapshotScope{previous:Option<SnapshotBinding>,_thread_bound:std::marker::PhantomData<std::rc::Rc<()>>}
impl Drop for SnapshotScope{fn drop(&mut self){SNAPSHOT.with(|slot|*slot.borrow_mut()=self.previous.take());}}
fn snapshot_changed()->crate::ApiError{crate::ApiError::new(422,"export_snapshot_runtime_changed")}
fn snapshot_lock(directory:&Path)->crate::ApiResult<crate::document_operations::ObservedFile>{
    let name=crate::capability_packs::resource_lock_filename("fonts").ok_or_else(snapshot_changed)?;
    match crate::document_operations::observe(&directory.join("capabilities").join(name),65536).map_err(|_|snapshot_changed())?{
        crate::document_operations::Observation::Regular(file)=>Ok(file),_=>Err(snapshot_changed()),
    }
}
pub(crate) fn inherit_snapshot_checked(directory:&Path,expected_manifest:&str,check:&(dyn Fn()->crate::ApiResult<()>+Sync))->crate::ApiResult<Option<SnapshotScope>>{
    use sha2::{Digest,Sha256};
    check()?;
    let Some(resources)=current().filter(|resources|resources.frozen.is_some())else{return Ok(None);};
    let files=resources.frozen.as_ref().ok_or_else(snapshot_changed)?;
    if resources.fingerprint!=expected_manifest{return Err(snapshot_changed());}
    let directory_identity=crate::document_operations::directory_identity(directory).map_err(|_|snapshot_changed())?;
    let lock=snapshot_lock(directory)?;
    if files.lock_revision.as_deref()!=Some(lock.fingerprint().revision.as_str()){return Err(snapshot_changed());}
    let manifest:serde_json::Value=serde_json::from_slice(lock.bytes()).map_err(|_|snapshot_changed())?;
    let revision=format!("{:x}",Sha256::digest(serde_json::to_vec(&manifest).map_err(|_|snapshot_changed())?));
    if revision!=expected_manifest{return Err(snapshot_changed());}
    check()?;
    let binding=SnapshotBinding{directory:directory.to_path_buf(),directory_identity,lock:lock.fingerprint().clone(),resources};
    let previous=SNAPSHOT.with(|slot|slot.replace(Some(binding)));
    Ok(Some(SnapshotScope{previous,_thread_bound:std::marker::PhantomData}))
}
fn inherited_snapshot(directory:&Path,check:&(dyn Fn()->crate::ApiResult<()>+Sync))->crate::ApiResult<Option<Arc<Resources>>>{
    let Some(binding)=SNAPSHOT.with(|slot|slot.borrow().clone()).filter(|binding|binding.directory==directory)else{return Ok(None);};
    check()?;
    if !current().is_some_and(|resources|Arc::ptr_eq(&resources,&binding.resources))
        ||crate::document_operations::directory_identity(directory).map_err(|_|snapshot_changed())?!=binding.directory_identity
        ||snapshot_lock(directory)?.fingerprint()!=&binding.lock{return Err(snapshot_changed());}
    check()?;
    Ok(Some(binding.resources))
}
pub struct Scope{previous:Option<Arc<Resources>>,frozen:bool,_lease:Option<crate::capability_packs::ResourceLease>,_thread_bound:std::marker::PhantomData<std::rc::Rc<()>>}
impl Drop for Scope{fn drop(&mut self){if self.frozen{crate::math_layout::clear_publication_caches();}CURRENT.with(|c|*c.borrow_mut()=self.previous.take());ACTIVE.fetch_sub(1,Ordering::AcqRel);}}
pub fn busy()->bool{ACTIVE.load(Ordering::Acquire)>0}
pub fn current()->Option<Arc<Resources>>{CURRENT.with(|c|c.borrow().clone())}
pub fn scope(data:&Path,assets:&Path)->Scope{
    let resources=crate::capability_packs::leased_font_resources(data,assets).ok();
    enter(resources)
}
pub(crate) fn scope_checked(data:&Path,assets:&Path,check:&(dyn Fn()->crate::ApiResult<()>+Sync))->crate::ApiResult<Scope>{
    if let Some(resources)=inherited_snapshot(assets,check)?{return Ok(enter_resources(Some(resources),None));}
    let resources=match crate::capability_packs::leased_font_resources_checked(data,assets,check){
        Ok(resources)=>Some(resources),
        Err(error) if error.code=="capability_pack_invalid"=>None,
        Err(error)=>return Err(error),
    };
    check()?;
    Ok(enter(resources))
}
fn enter(resources:Option<(Resources,crate::capability_packs::ResourceLease)>)->Scope{
    let (fonts,lease)=match resources{Some((resources,lease))=>(Some(Arc::new(resources)),Some(lease)),None=>(None,None)};
    enter_resources(fonts,lease)
}
fn enter_resources(fonts:Option<Arc<Resources>>,lease:Option<crate::capability_packs::ResourceLease>)->Scope{
    ACTIVE.fetch_add(1,Ordering::AcqRel);
    let frozen=fonts.as_ref().is_some_and(|resources|resources.frozen.is_some());
    Scope{previous:CURRENT.with(|c|c.replace(fonts)),frozen,_lease:lease,_thread_bound:std::marker::PhantomData}
}
pub fn needs_cjk(text:&str)->bool{text.chars().any(|c|matches!(c as u32,0x2e80..=0x9fff|0xac00..=0xd7af|0xf900..=0xfaff|0x20000..=0x323af))}
pub(crate) fn required_for_export(format:&str,content:&str,options:&serde_json::Value)->bool {
    if format=="pptx" {
        // Editable CJK text does not require a font installation. Equations
        // and embedded SVGs do: their actual ink is produced by our renderer.
        let mut required=false;let document=crate::md_ast::parse(content);
        crate::md_ast::walk_inlines(&document.blocks,&mut |inline| match inline {
            crate::md_ast::Inline::Math(source)|crate::md_ast::Inline::OfficeMath{latex:source,..}=>required|=needs_cjk(source),
            crate::md_ast::Inline::Image{src,..} if src.starts_with("data:image/svg+xml;base64,")=>{
                use base64::Engine;
                if let Ok(bytes)=base64::engine::general_purpose::STANDARD.decode(&src[26..]){required|=crate::svg_render::inspect(&bytes).unwrap_or(false);}
            },_=>(),
        });
        let mut pending=document.blocks.iter().collect::<Vec<_>>();
        while let Some(block)=pending.pop(){use crate::md_ast::Block;match block {
            Block::Math(source)|Block::OfficeMath{latex:source,..}=>required|=needs_cjk(source),
            Block::Quote(blocks)|Block::FootnoteDef{blocks,..}=>pending.extend(blocks),
            Block::List{items,..}=>for item in items{pending.extend(&item.blocks);},
            Block::Styled{block,..}=>pending.push(block),_=>(),
        }}
        required|=options.pointer("/figures/rendered").and_then(serde_json::Value::as_array).is_some_and(|items|items.iter().any(|item|item["svg"].as_str().is_some_and(|svg|crate::svg_render::inspect(svg.as_bytes()).unwrap_or(false))));
        return required;
    }
    if !(format=="docx"||(format=="pdf"&&options.pointer("/pdf/engine").and_then(serde_json::Value::as_str).is_none_or(|engine|matches!(engine,"rust"|"typst")))){return false;}
    let mut selected=options.clone();
    if let Some(titles)=options.get("calloutTitles").and_then(serde_json::Value::as_object){
        // UI localization is not document text. Only a default title actually
        // used by a parsed callout can require the optional CJK font package.
        // Literal code samples and explicitly authored titles must not cause
        // an unrelated Latin document to be blocked in a Chinese UI.
        use crate::md_ast::Block;
        let document=crate::md_ast::parse(content);let mut stack=document.blocks.iter().collect::<Vec<_>>();
        let mut used=serde_json::Map::new();
        while let Some(block)=stack.pop(){match block{
            Block::Quote(inner)=>{if let Some((kind,title,_))=crate::md_ast::quote_callout(inner){if title.is_empty(){if let Some(value)=titles.get(kind){used.insert(kind.into(),value.clone());}}}stack.extend(inner);},
            Block::List{items,..}=>{for item in items{stack.extend(&item.blocks);}},
            Block::Styled{block,..}=>stack.push(block),
            Block::FootnoteDef{blocks,..}=>stack.extend(blocks),
            _=>(),
        }}
        selected["calloutTitles"]=serde_json::Value::Object(used);
    }
    crate::publication_fonts::needs_cjk(&format!("{content}{selected}"))
}
pub(crate) fn require_for_export(format:&str,content:&str,options:&serde_json::Value)->Result<(),String>{
    if crate::speech::cancelled(){return Err("cancelled".into());}
    if required_for_export(format,content,options)&&current().is_none(){Err("publication_fonts_unavailable".into())}else{Ok(())}
}
pub fn require_cjk(text:&str)->Result<(),String>{if crate::speech::cancelled(){return Err("cancelled".into());}if needs_cjk(text)&&current().is_none(){Err("publication_fonts_unavailable".into())}else{Ok(())}}
pub fn probe_directory(dir:&Path)->Result<(),String>{
    for name in ["ReadMDSansSC-Regular.ttf","ReadMDSansSC-Bold.ttf","ReadMDSerifSC-Regular.ttf","ReadMDSerifSC-Bold.ttf"]{
        let bytes=std::fs::read(dir.join("fonts").join(name)).map_err(|_|"capability_pack_invalid")?;
        let face=ttf_parser::Face::parse(&bytes,0).map_err(|_|"capability_pack_invalid")?;
        if matches!(face.permissions(),Some(ttf_parser::Permissions::Restricted))||!face.is_subsetting_allowed(){return Err("capability_pack_invalid".into());}
        for c in "研究论文书籍α∑".chars(){let glyph=face.glyph_index(c).filter(|g|g.0!=0).ok_or("capability_pack_invalid")?;if face.glyph_hor_advance(glyph).is_none()||face.glyph_bounding_box(glyph).is_none(){return Err("capability_pack_invalid".into());}}
    }Ok(())
}
/// Office family requests remain unchanged in DOCX. Managed PDF workers map
/// platform-specific names to bundled faces with an explicit loss diagnostic.
pub fn family(name:&str)->&str{match name{
    "MicrosoftYaHei"|"Microsoft YaHei"|"SimHei"|"DengXian"|"Arial"|"Helvetica"|"Calibri"|"Noto Sans SC"|"ReadMD Sans SC"=>"ReadMD Sans SC",
    "SimSun"|"KaiTi"|"Times New Roman"|"Georgia"|"Cambria"|"Noto Serif SC"|"ReadMD Serif SC"=>"ReadMD Serif SC",
    "Cambria Math"|"STIX Two Math"=>"STIX Two Math",
    "Consolas"|"Courier New"|"monospace"=>"DejaVu Sans Mono",
    other=>other,
}}
/// MathML uses only faces that can be embedded, rather than requesting an
/// arbitrary host family. The original Office request remains in the DSL.
pub(crate) fn math_text_family(requested:Option<&str>,character:char)->Option<&str>{
    let requested=match requested {Some(name)=>family(name),None if needs_cjk(&character.to_string())=>"ReadMD Sans SC",None=>return None};
    Some(match requested {
        "ReadMD Sans SC"|"ReadMD Serif SC" if current().is_some()=>requested,
        _=>"STIX Two Math",
    })
}
#[cfg(test)]
#[path="publication_fonts_frozen_tests.rs"]
mod frozen_tests;
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn reviewed_thai_regular_retains_locked_bytes_license_and_real_outlines(){
        use sha2::{Digest,Sha256};
        let source:serde_json::Value=serde_json::from_str(include_str!("../../../assets/fonts/Waree.source.json")).unwrap();
        assert_eq!(CORE_THAI_FALLBACK.len(),57596);
        assert_eq!(format!("{:x}",Sha256::digest(CORE_THAI_FALLBACK)),"749185833758edba65c050b18314cef9c44adecb18ec52ebe3d095e25cf23956");
        assert_eq!(source["font"]["sha256"],format!("{:x}",Sha256::digest(CORE_THAI_FALLBACK)));
        assert_eq!(source["font"]["bytes"],CORE_THAI_FALLBACK.len());
        assert_eq!(source["font"]["unmodified"],true);assert_eq!(source["font"]["internalSubfamily"],"Regular");
        assert_eq!(source["license"]["sha256"],format!("{:x}",Sha256::digest(CORE_THAI_FALLBACK_LICENSE)));
        let license=std::str::from_utf8(CORE_THAI_FALLBACK_LICENSE).unwrap();
        for notice in ["TLWG changes are in public domain","Copyright (c) 2003 by Bitstream, Inc.","copyright and trademark notices","Permission is hereby granted","Font Software may be sold as part of a larger software package","WITHOUT WARRANTY OF ANY KIND","Gnome"]{assert!(license.contains(notice),"{notice}");}
        let face=ttf_parser::Face::parse(CORE_THAI_FALLBACK,0).unwrap();
        assert_ne!(face.permissions(),Some(ttf_parser::Permissions::Restricted));assert!(face.is_subsetting_allowed());
        assert!(face.names().into_iter().any(|name|name.name_id==ttf_parser::name_id::FAMILY&&name.to_string().as_deref()==Some("Waree")));
        #[derive(Default)]struct Outline{segments:usize}
        impl ttf_parser::OutlineBuilder for Outline{
            fn move_to(&mut self,_x:f32,_y:f32){}
            fn line_to(&mut self,_x:f32,_y:f32){self.segments+=1;}
            fn quad_to(&mut self,_x1:f32,_y1:f32,_x:f32,_y:f32){self.segments+=1;}
            fn curve_to(&mut self,_x1:f32,_y1:f32,_x2:f32,_y2:f32,_x:f32,_y:f32){self.segments+=1;}
            fn close(&mut self){}
        }
        for character in "ภาษาไทยกิ่".chars(){
            let glyph=face.glyph_index(character).unwrap();assert_ne!(glyph.0,0);assert!(face.glyph_hor_advance(glyph).is_some());
            let mut outline=Outline::default();let bounds=face.outline_glyph(glyph,&mut outline).unwrap();
            assert!(outline.segments>0&&bounds.x_max>bounds.x_min&&bounds.y_max>bounds.y_min,"{character}");
        }
    }
    #[test]fn shared_text_fallback_requires_a_real_supplemental_outline(){
        assert!(needs_core_text_fallback("中文 😀"));
        assert!(core_text_fallback_character('😀'));
        assert!(!needs_core_text_fallback("Latin α 中文"));
        assert!(!needs_core_text_fallback("\u{10ffff}"));
        assert!(!core_text_fallback_character('\u{10ffff}'));
        assert!(std::str::from_utf8(CORE_TEXT_FALLBACK_LICENSE).unwrap().contains("Permission is hereby granted"));
        let face=ttf_parser::Face::parse(CORE_TEXT_FALLBACK,0).unwrap();
        let glyph=face.glyph_index('😀').unwrap();assert!(face.glyph_bounding_box(glyph).is_some());
        assert_ne!(face.permissions(),Some(ttf_parser::Permissions::Restricted));
    }
    #[test]fn font_wait_deadline_preserves_thread_context_and_creates_no_files(){
        let data=tempfile::tempdir().unwrap();let assets=tempfile::tempdir().unwrap();
        let previous=current().map(|resources|resources.fingerprint.clone());
        let error=scope_checked(data.path(),assets.path(),&||Err(crate::ApiError::new(422,"typst_timeout"))).err().unwrap();
        assert_eq!(error.code,"typst_timeout");
        assert_eq!(current().map(|resources|resources.fingerprint.clone()),previous);
        assert_eq!(std::fs::read_dir(data.path()).unwrap().count(),0);
    }
    #[test]fn core_math_is_licensed_embeddable_and_has_real_outlines(){let face=ttf_parser::Face::parse(MATH,0).unwrap();assert!(face.tables().math.is_some());assert_ne!(face.permissions(),Some(ttf_parser::Permissions::Restricted));for c in "α∑∫√ℝ𝑥𝛼".chars(){let id=face.glyph_index(c).unwrap();assert!(id.0>0);assert!(face.glyph_bounding_box(id).is_some());}}
    #[test]fn cjk_detection_and_family_mapping_are_not_host_specific(){assert!(needs_cjk("研究𝑥"));assert!(!needs_cjk("α + x = 2"));assert_eq!(family("SimSun"),"ReadMD Serif SC");assert_eq!(family("Consolas"),"DejaVu Sans Mono");}
    #[test]fn missing_fonts_are_localized_at_both_export_boundaries(){let body=crate::latex_compile::error_body("publication_fonts_unavailable");assert_eq!(body["error_code"],"publication_fonts_unavailable");assert!(body.get("error").is_none());crate::speech::with_cancel(Arc::new(||true),||assert_eq!(require_cjk("研究").unwrap_err(),"cancelled"));}
}
