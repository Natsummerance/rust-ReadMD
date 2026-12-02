use super::*;
use lopdf::{dictionary,Object};

pub(crate) fn document(count:i64)->Document{
    let mut doc=Document::with_version("1.7");let root=doc.new_object_id();let branch=doc.new_object_id();
    let font=doc.add_object(dictionary!{"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica"});
    let content=doc.add_object(lopdf::Stream::new(dictionary!{},b"BT /F1 12 Tf 20 100 Td (Preview body.) Tj ET".to_vec()));
    let page=doc.add_object(dictionary!{"Type"=>"Page","Parent"=>branch,"MediaBox"=>vec![0.into(),0.into(),200.into(),300.into()],
        "Contents"=>content,"Resources"=>dictionary!{"Font"=>dictionary!{"F1"=>font}}});
    doc.objects.insert(branch,dictionary!{"Type"=>"Pages","Parent"=>root,"Kids"=>vec![page.into()],"Count"=>count}.into());
    doc.objects.insert(root,dictionary!{"Type"=>"Pages","Kids"=>vec![branch.into()],"Count"=>count}.into());
    let catalog=doc.add_object(dictionary!{"Type"=>"Catalog","Pages"=>root});doc.trailer.set("Root",catalog);doc
}
pub(crate) fn bytes(mut document:Document)->Vec<u8>{let mut bytes=Vec::new();document.save_to(&mut bytes).unwrap();bytes}
pub(crate) fn nested_ids(doc:&Document)->(ObjectId,ObjectId,ObjectId){
    let root=doc.catalog().unwrap().get(b"Pages").unwrap().as_reference().unwrap();
    let first_child=|id|doc.get_dictionary(id).unwrap().get(b"Kids").unwrap().as_array().unwrap()[0].as_reference().unwrap();
    let branch=first_child(root);(root,branch,first_child(branch))
}
fn tree(count:i64,children:impl FnOnce(&mut Document,ObjectId)->Vec<Object>)->Document{
    let mut doc=Document::with_version("1.7");let root=doc.new_object_id();let children=children(&mut doc,root);
    doc.objects.insert(root,dictionary!{"Type"=>"Pages","Kids"=>children,"Count"=>count}.into());
    let catalog=doc.add_object(dictionary!{"Type"=>"Catalog","Pages"=>root});doc.trailer.set("Root",catalog);doc
}
#[test]
fn valid_nested_page_order_is_real_kids_order_and_not_the_validation_stack_order(){
    let doc=tree(2,|doc,root|{
        let first=doc.add_object(dictionary!{"Type"=>"Page","Parent"=>root});
        let second=doc.add_object(dictionary!{"Type"=>"Page","Parent"=>root});vec![first.into(),second.into()]
    });
    let root=doc.catalog().unwrap().get(b"Pages").unwrap().as_reference().unwrap();
    let expected=doc.get_dictionary(root).unwrap().get(b"Kids").unwrap().as_array().unwrap().iter().map(|v|v.as_reference().unwrap()).collect::<Vec<_>>();
    assert_eq!(inspect(&doc,CountPolicy::Exact,&||Ok(())).unwrap(),expected);
}
#[test]
fn tiny_forged_counts_cannot_reach_a_hint_allocating_consumer_but_artifact_mode_stays_compatible(){
    for count in [-1,0,2,i64::MAX]{
        let bytes=bytes(document(count));assert!(bytes.len()<2048);
        let doc=Document::load_mem(&bytes).unwrap();
        assert!(matches!(inspect(&doc,CountPolicy::Exact,&||Ok(())),Err(Error::Invalid)));
        assert!(matches!(CheckedPdf::parse(&bytes,&||Ok(())),Err(Error::Invalid)));
        assert_eq!(inspect(&doc,CountPolicy::Ignore,&||Ok(())).unwrap().len(),1);
    }
}
#[test]
fn page_tree_rejects_cycles_duplicate_references_and_invalid_kids(){
    let cycle=tree(1,|_,root|vec![root.into()]);
    let repeated=tree(2,|doc,root|{let page=doc.add_object(dictionary!{"Type"=>"Page","Parent"=>root});vec![page.into(),page.into()]});
    let invalid=tree(1,|_,_|vec![Object::Integer(1)]);
    for doc in [cycle,repeated,invalid]{assert!(matches!(inspect(&doc,CountPolicy::Exact,&||Ok(())),Err(Error::Invalid)));}
}
#[test]
fn exact_parent_links_must_match_kids_before_any_text_extractor_reparse(){
    for case in ["page_self","page_root","page_missing","page_null","page_dictionary","branch_self","branch_page"]{
        let mut doc=document(1);let(root,branch,page)=nested_ids(&doc);
        // With no local Resources, page_self used to reach pdf-extract's
        // unbounded get_inherited recursion. Never invoke that raw consumer.
        doc.get_object_mut(page).unwrap().as_dict_mut().unwrap().remove(b"Resources");
        match case{
            "page_self"=>doc.get_object_mut(page).unwrap().as_dict_mut().unwrap().set("Parent",page),
            "page_root"=>doc.get_object_mut(page).unwrap().as_dict_mut().unwrap().set("Parent",root),
            "page_missing"=>{doc.get_object_mut(page).unwrap().as_dict_mut().unwrap().remove(b"Parent");},
            "page_null"=>doc.get_object_mut(page).unwrap().as_dict_mut().unwrap().set("Parent",Object::Null),
            "page_dictionary"=>doc.get_object_mut(page).unwrap().as_dict_mut().unwrap().set("Parent",dictionary!{"Parent"=>branch}),
            "branch_self"=>doc.get_object_mut(branch).unwrap().as_dict_mut().unwrap().set("Parent",branch),
            "branch_page"=>doc.get_object_mut(branch).unwrap().as_dict_mut().unwrap().set("Parent",page),
            _=>unreachable!(),
        }
        assert!(matches!(inspect(&doc,CountPolicy::Exact,&||Ok(())),Err(Error::Invalid)),"{case}");
        assert_eq!(inspect(&doc,CountPolicy::Ignore,&||Ok(())).unwrap().len(),1,"{case}");
        assert!(matches!(CheckedPdf::parse(&bytes(doc),&||Ok(())),Err(Error::Invalid)),"{case}");
    }
}
#[test]
fn root_parent_accepts_absent_and_null_but_cannot_leave_the_checked_tree(){
    for case in ["absent","null","self","page","outside","scalar"]{
        let mut doc=document(1);let(root,_,page)=nested_ids(&doc);
        let parent=match case{
            "absent"=>None,"null"=>Some(Object::Null),"self"=>Some(root.into()),"page"=>Some(page.into()),
            "outside"=>Some(doc.add_object(dictionary!{"Type"=>"Pages","Count"=>0}).into()),
            "scalar"=>Some(Object::Integer(0)),_=>unreachable!(),
        };
        if let Some(parent)=parent{doc.get_object_mut(root).unwrap().as_dict_mut().unwrap().set("Parent",parent);}
        assert_eq!(inspect(&doc,CountPolicy::Ignore,&||Ok(())).unwrap().len(),1,"{case}");
        let encoded=bytes(doc);let result=CheckedPdf::parse(&encoded,&||Ok(()));
        if matches!(case,"absent"|"null"){assert_eq!(result.ok().unwrap().pages().len(),1);}
        else{assert!(matches!(result,Err(Error::Invalid)),"{case}");}
    }
}
#[test]
fn ancestor_walk_has_its_own_bound_and_preserves_cancellation(){
    use std::sync::atomic::{AtomicUsize,Ordering};
    let mut doc=document(1);let(root,branch,page)=nested_ids(&doc);
    doc.get_object_mut(branch).unwrap().as_dict_mut().unwrap().set("Parent",page);
    // Even if a future caller supplies a cyclic parent map, this nonrecursive
    // helper must stop before handing it to either third-party extractor.
    let parents=HashMap::from([(root,None),(branch,Some(page)),(page,Some(branch))]);
    let calls=AtomicUsize::new(0);
    assert!(matches!(check_ancestors(&doc,root,&parents,&||{calls.fetch_add(1,Ordering::SeqCst);Ok(())}),Err(Error::Budget)));
    assert!(calls.load(Ordering::SeqCst)<=MAX_DEPTH+5);
    for code in ["cancelled","typst_timeout"]{
        let calls=AtomicUsize::new(0);
        let result=check_ancestors(&doc,root,&parents,&||if calls.fetch_add(1,Ordering::SeqCst)>=8{Err(code.into())}else{Ok(())});
        assert!(matches!(result,Err(Error::Interrupted(ref actual))if actual==code));
    }
}
#[test]
fn actual_node_depth_and_page_budgets_bound_traversal_before_page_iterator_calls(){
    let nodes=tree(0,|doc,root|(0..MAX_NODES).map(|_|
        doc.add_object(dictionary!{"Type"=>"Pages","Parent"=>root,"Kids"=>Vec::<Object>::new(),"Count"=>0}).into()).collect());
    assert!(matches!(inspect(&nodes,CountPolicy::Exact,&||Ok(())),Err(Error::Budget)));
    for extra in [false,true]{
        let count=MAX_PAGES+usize::from(extra);
        let pages=tree(count as i64,|doc,root|(0..count).map(|_|doc.add_object(dictionary!{"Type"=>"Page","Parent"=>root}).into()).collect());
        let result=inspect(&pages,CountPolicy::Exact,&||Ok(()));
        if extra{assert!(matches!(result,Err(Error::Budget)));}else{assert_eq!(result.unwrap().len(),MAX_PAGES);}
        let depth=tree(1,|doc,root|{
            let mut child=doc.add_object(dictionary!{"Type"=>"Page"});
            for _ in 0..MAX_DEPTH-usize::from(!extra){
                let parent=doc.add_object(dictionary!{"Type"=>"Pages","Kids"=>vec![child.into()],"Count"=>1});
                doc.get_object_mut(child).unwrap().as_dict_mut().unwrap().set("Parent",parent);child=parent;
            }
            doc.get_object_mut(child).unwrap().as_dict_mut().unwrap().set("Parent",root);
            vec![child.into()]
        });
        let result=inspect(&depth,CountPolicy::Exact,&||Ok(()));
        if extra{assert!(matches!(result,Err(Error::Budget)));}else{assert_eq!(result.unwrap().len(),1);}
    }
}
#[test]
fn cancellation_and_deadline_are_preserved_during_real_tree_scanning(){
    use std::sync::atomic::{AtomicUsize,Ordering};
    let doc=tree(64,|doc,root|(0..64).map(|_|doc.add_object(dictionary!{"Type"=>"Page","Parent"=>root}).into()).collect());
    for code in ["cancelled","typst_timeout"]{
        let checks=AtomicUsize::new(0);
        let result=inspect(&doc,CountPolicy::Exact,&||if checks.fetch_add(1,Ordering::SeqCst)>=16{Err(code.into())}else{Ok(())});
        assert!(matches!(result,Err(Error::Interrupted(ref actual))if actual==code));assert!(checks.load(Ordering::SeqCst)>16);
    }
}
