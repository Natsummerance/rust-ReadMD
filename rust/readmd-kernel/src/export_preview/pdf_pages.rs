//! Bound a generated PDF's reachable page tree before any consumer whose
//! iterator allocation trusts /Count. No allocation uses a PDF-supplied hint.
use lopdf::{Document,Object,ObjectId};
use std::collections::HashMap;

pub(crate) const MAX_NODES:usize=16_384;
pub(crate) const MAX_PAGES:usize=10_000;
pub(crate) const MAX_DEPTH:usize=128;
pub(super) const MAX_BYTES:usize=32*1024*1024;
#[derive(Clone,Copy)]
pub(crate) enum CountPolicy{Ignore,Exact}
#[derive(Debug)]
pub(crate) enum Error{Invalid,Empty,Budget,Interrupted(String)}
impl Error{
    pub(super) fn preview(self)->String{match self{
        Self::Invalid=>"pdf_invalid".into(),Self::Empty=>"invalid_page_range".into(),
        Self::Budget=>"preview_too_large".into(),Self::Interrupted(code)=>code,
    }}
}
/// The document and bytes cannot be mixed across validation calls. The rich
/// text extractor may reparse only the same immutable buffer whose page tree
/// and inheritance paths have both been checked.
pub(crate) struct CheckedPdf<'a>{document:Document,bytes:&'a[u8],pages:Vec<ObjectId>}
impl<'a> CheckedPdf<'a>{
    pub(crate) fn parse(bytes:&'a[u8],check:&dyn Fn()->Result<(),String>)->Result<Self,Error>{
        check().map_err(Error::Interrupted)?;
        if bytes.len()>MAX_BYTES{return Err(Error::Budget);}
        let document=Document::load_mem(bytes).map_err(|_|Error::Invalid)?;
        check().map_err(Error::Interrupted)?;
        let pages=inspect(&document,CountPolicy::Exact,check)?;
        Ok(Self{document,bytes,pages})
    }
    pub(crate) fn document(&self)->&Document{&self.document}
    pub(crate) fn bytes(&self)->&[u8]{self.bytes}
    pub(crate) fn pages(&self)->&[ObjectId]{&self.pages}
}
pub(crate) fn inspect(document:&Document,policy:CountPolicy,check:&dyn Fn()->Result<(),String>)->Result<Vec<ObjectId>,Error>{
    let checked=||check().map_err(Error::Interrupted);checked()?;
    let root=document.catalog().and_then(|catalog|catalog.get(b"Pages")).and_then(Object::as_reference).map_err(|_|Error::Invalid)?;
    let mut parents=HashMap::new();parents.insert(root,None);
    let mut counts=HashMap::<ObjectId,usize>::new();let mut stack=vec![(root,0usize,false)];
    while let Some((id,depth,exit))=stack.pop(){
        checked()?;let node=document.get_dictionary(id).map_err(|_|Error::Invalid)?;
        match node.get_type().map_err(|_|Error::Invalid)?{
            b"Page" if depth>0=>{counts.insert(id,1);},
            b"Pages"=>{
                let children=node.get_deref(b"Kids",document).and_then(Object::as_array).map_err(|_|Error::Invalid)?;
                if exit{
                    let mut count=0usize;
                    for child in children{
                        checked()?;let child=child.as_reference().map_err(|_|Error::Invalid)?;
                        count=count.checked_add(*counts.get(&child).ok_or(Error::Invalid)?).ok_or(Error::Budget)?;
                        if count>MAX_PAGES{return Err(Error::Budget);}
                    }
                    if matches!(policy,CountPolicy::Exact)&&node.get_deref(b"Count",document).and_then(Object::as_i64).ok()!=Some(count as i64){
                        return Err(Error::Invalid);
                    }
                    counts.insert(id,count);
                }else{
                    stack.push((id,depth,true));
                    for child in children{
                        checked()?;
                        if parents.len()>=MAX_NODES||depth>=MAX_DEPTH{return Err(Error::Budget);}
                        let child=child.as_reference().map_err(|_|Error::Invalid)?;
                        if parents.insert(child,Some(id)).is_some(){return Err(Error::Invalid);}
                        stack.push((child,depth+1,false));
                    }
                }
            },
            _=>return Err(Error::Invalid),
        }
    }
    let expected=*counts.get(&root).ok_or(Error::Invalid)?;
    if expected==0{return Err(Error::Empty);}
    if matches!(policy,CountPolicy::Exact){check_ancestors(document,root,&parents,check)?;}
    // The whole reachable tree has already passed the node/depth bounds.
    // Manual next/push never asks PageTreeIter for its untrusted size_hint.
    let mut iter=document.page_iter();let mut pages=Vec::new();
    loop{
        checked()?;let Some(page)=iter.next()else{break;};
        if pages.len()>=MAX_PAGES{return Err(Error::Budget);}pages.push(page);
    }
    if pages.len()!=expected{return Err(Error::Invalid);}
    Ok(pages)
}

fn check_ancestors(document:&Document,root:ObjectId,parents:&HashMap<ObjectId,Option<ObjectId>>,check:&dyn Fn()->Result<(),String>)->Result<(),Error>{
    let checked=||check().map_err(Error::Interrupted);checked()?;
    let root_node=document.get_dictionary(root).map_err(|_|Error::Invalid)?;
    // PDF null dictionary values are equivalent to absent entries. Neither
    // extractor follows them, but a root reference could escape the Kids tree.
    if !matches!(root_node.get(b"Parent").ok(),None|Some(Object::Null)){return Err(Error::Invalid);}
    for &id in parents.keys(){
        checked()?;let mut current=id;let mut depth=0;
        while current!=root{
            checked()?;
            if depth>=MAX_DEPTH{return Err(Error::Budget);}
            let node=document.get_dictionary(current).map_err(|_|Error::Invalid)?;
            let parent=node.get(b"Parent").and_then(Object::as_reference).map_err(|_|Error::Invalid)?;
            if parents.get(&current).copied().flatten()!=Some(parent){return Err(Error::Invalid);}
            current=parent;depth+=1;
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;
