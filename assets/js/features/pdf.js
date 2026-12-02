'use strict';
/* Contextual PDF editor. The reader's toolbar stays unchanged. */
(function () {
  const t=(key,params)=>window.i18n.t(key,params);
  let modal,session=null,selected=null,working=false,closing=false,task=null,opener=null,openedPath=null,listKind=null;
  let navigation=[];
  let imageSelectionEpoch=0;
  let deleteConfirmation=null;
  let taskCancellation=null;
  let readingMode=false,opening=null,extracting=false;
  let inkSelectionEpoch=0,pendingInk=null;
  const closeSavePermit=Symbol('pdf-close-save');
  const $pdf=id=>document.getElementById('pdf-'+id);
  function button(id,key,action){const b=document.createElement('button');b.id='pdf-'+id;b.type='button';b.className='tb-btn';b.dataset.i18n=key;b.textContent=t(key);b.onclick=()=>Promise.resolve(action()).catch(()=>{$pdf('status').textContent=t('error.pdf_operation_failed');});return b;}
  function label(key,input){const el=document.createElement('label'),text=document.createElement('span');text.dataset.i18n=key;text.textContent=t(key);el.append(input,text);return el;}
  function labelLink(hit,target){const label=target.kind==='internal'?t('pdf.goToPage',{page:target.page+1}):target.uri;hit.setAttribute('aria-label',label);hit.title=label+' · '+t('pdf.linkEditHint');}
  addEventListener('readmd:language-changed',()=>{for(const hit of modal?.querySelectorAll('.pdf-link')||[])labelLink(hit,hit.pdfTarget);});
  function build(){
    if(modal)return;
    modal=document.createElement('div');modal.id='pdf-modal';modal.className='modal hidden';modal.setAttribute('role','dialog');modal.setAttribute('aria-modal','true');modal.setAttribute('aria-labelledby','pdf-title');
    const box=document.createElement('section');box.className='pdf-workspace';
    const header=document.createElement('header');header.className='pdf-toolbar';
    const title=document.createElement('strong');title.id='pdf-title';title.dataset.i18n='pdf.title';title.textContent=t('pdf.title');header.append(title);
    header.append(button('previous','pdf.previous',()=>page(-1)));
    const number=document.createElement('input');number.id='pdf-page';number.type='number';number.min='1';number.dataset.i18nAria='pdf.page';number.setAttribute('aria-label',t('pdf.page'));number.onchange=()=>refresh(Math.max(0,Number(number.value)-1));header.append(number);
    const total=document.createElement('span');total.id='pdf-pages';header.append(total,button('next','pdf.next',()=>page(1)),button('undo','editor.undo',()=>run('undo')),button('redo','editor.redo',()=>run('redo')));
    for(const[id,symbol]of[['previous','‹'],['next','›'],['undo','↶'],['redo','↷']]){const b=$pdf(id)||header.querySelector('#pdf-'+id);b.dataset.i18nTitle=b.dataset.i18n;b.dataset.i18nAria=b.dataset.i18n;delete b.dataset.i18n;b.title=b.textContent;b.setAttribute('aria-label',b.textContent);b.textContent=symbol;}
    const more=document.createElement('details');more.className='pdf-more';const summary=document.createElement('summary');summary.textContent='…';summary.dataset.i18nAria='toolbar.more';summary.dataset.i18nTitle='toolbar.more';summary.setAttribute('aria-label',t('toolbar.more'));summary.title=t('toolbar.more');more.append(summary);
    const options=document.createElement('div');options.className='pdf-more-items';options.append(button('rotate','pdf.rotate',()=>session&&edit({kind:'rotate',page:session.page,turns:(session.rotation+1)%4})),button('delete-page','pdf.deletePage',deletePage));
    const destination=document.createElement('input');
    destination.id='pdf-destination';destination.type='number';destination.required=true;destination.min='1';destination.step='1';
    destination.dataset.i18nAria='pdf.page';destination.setAttribute('aria-label',t('pdf.page'));
    options.append(button('insert-page','pdf.insertPage',insertPage),destination,button('move-page','pdf.movePage',movePage));
    const signed=document.createElement('input');signed.type='checkbox';signed.id='pdf-signatures';options.append(label('pdf.allowSignatures',signed));
    const password=document.createElement('input');password.id='pdf-password';password.type='password';password.autocomplete='off';password.dataset.i18nAria='pdf.password';password.setAttribute('aria-label',t('pdf.password'));options.append(label('pdf.password',password),button('retry','audit.retryLoad',()=>openedPath&&queueOpen(openedPath,readingMode)));
    options.append(button('back','pdf.back',navigateBack),button('drafts','pdf.drafts',loadDrafts),button('history','storage.history',loadHistory));const drafts=document.createElement('div');drafts.id='pdf-drafts';options.append(drafts);more.append(options);header.append(more);
    const readingActions=document.createElement('div');readingActions.className='pdf-context-actions';readingActions.style.padding='0 12px 8px';readingActions.setAttribute('role','group');readingActions.dataset.i18nAria='pdf.readTitle';readingActions.setAttribute('aria-label',t('pdf.readTitle'));
    const insertInk=button('insert-ink','pdf.insertInk',chooseInk);insertInk.dataset.i18nTitle='pdf.placeInk';insertInk.title=t('pdf.placeInk');
    readingActions.append(button('edit-original','pdf.editOriginalAction',startEditing),button('extract-markdown','pdf.extractMarkdown',extractMarkdown),insertInk);
    const save=button('save','editor.save',()=>run('save'));save.classList.add('accent');header.append(save,button('close','toolbar.close',close));
    const status=document.createElement('p');status.id='pdf-status';status.className='pdf-status';status.setAttribute('role','status');
    const viewport=document.createElement('div');viewport.className='pdf-viewport';viewport.id='pdf-viewport';
    const loading=document.createElement('div');loading.id='pdf-loading';loading.hidden=true;viewport.append(loading);
    const stage=document.createElement('div');stage.className='pdf-page';stage.id='pdf-stage';
    stage.addEventListener('click',event=>{if(pendingInk){event.preventDefault();event.stopImmediatePropagation();placeInk(event).catch(()=>{$pdf('status').textContent=t('error.pdf_operation_failed');});}},true);
    const image=document.createElement('img');image.id='pdf-image';image.alt=t('pdf.page');image.draggable=false;const hits=document.createElement('div');hits.id='pdf-hits';stage.append(image,hits);viewport.append(stage);
    const context=document.createElement('form');context.id='pdf-context';context.className='pdf-context';context.hidden=true;
    const input=document.createElement('textarea');input.id='pdf-text';input.rows=2;input.dataset.i18nAria='pdf.selectedText';input.setAttribute('aria-label',t('pdf.selectedText'));context.append(input);
    const choice=document.createElement('select');choice.id='pdf-choice';choice.required=true;choice.hidden=true;choice.dataset.i18nAria='pdf.selectedText';choice.setAttribute('aria-label',t('pdf.selectedText'));context.append(choice);
    const actions=document.createElement('div');actions.className='pdf-context-actions';const overflow=document.createElement('input');overflow.type='checkbox';overflow.id='pdf-overflow';actions.append(label('pdf.allowOverflow',overflow));
    const font=document.createElement('select');font.id='pdf-font';font.dataset.i18nAria='pdf.font';font.setAttribute('aria-label',t('pdf.font'));actions.append(font,button('replace-image','pdf.replaceImage',replaceImage));
    actions.append(button('apply','pdf.apply',apply),button('note','pdf.note',async()=>{if(!selected)return;const p=selected.point||session.coordinates.origin;await edit({kind:'note',page:session.page,x:p[0],y:p[1],text:$pdf('text').value});}),button('remove','ai.delete',()=>selected&&edit({kind:['note','ink'].includes(selected.kind)?'remove_annotation':'remove',page:session.page,object:selected.id,annotation:selected.annotation})),button('deselect','common.cancel',()=>select(null)));context.append(actions);context.onsubmit=e=>{e.preventDefault();apply();};
    box.append(header,status,readingActions,viewport,context);modal.append(box);document.body.append(modal);
    modal.addEventListener('keydown',e=>{const mod=e.ctrlKey||e.metaKey;if(mod&&e.key.toLowerCase()==='s'){e.preventDefault();e.stopPropagation();run('save');}else if(mod&&e.key.toLowerCase()==='z'&&e.target.tagName!=='TEXTAREA'){e.preventDefault();e.stopPropagation();run(e.shiftKey?'redo':'undo');}else if(e.key==='Escape'){e.preventDefault();e.stopPropagation();if(pendingInk){cancelInk();updateReadingMode();}else if(selected)select(null);else close();}else if(mod||/^F\d{1,2}$/.test(e.key)){e.stopPropagation();if(['r','w','n','p','o','f','e','g','d','k'].includes(e.key.toLowerCase())||/^F\d{1,2}$/.test(e.key))e.preventDefault();}});
    modal.addEventListener('keydown',e=>{if(e.altKey&&e.key==='ArrowLeft'){e.preventDefault();e.stopPropagation();navigateBack();}});
    window.ReadMDModal?.setGuard?.('pdf-modal',()=>{if(selected)select(null);else close();return false;});
  }
  function select(item){
    imageSelectionEpoch++;
    if(readingMode)item=null;
    selected=item;$pdf('context').hidden=!item;
    if(!item)return;
    $pdf('text').value=item.text||'';$pdf('text').hidden=item.kind==='choice';$pdf('text').readOnly=!!item.readonly||['image','checkbox','ink'].includes(item.kind);
    const choice=$pdf('choice');choice.hidden=item.kind!=='choice';choice.disabled=item.kind!=='choice'||!!item.readonly;
    if(item.kind==='choice'){choice.replaceChildren();for(const value of item.options||[]){const option=document.createElement('option');option.value=String(value.index);option.textContent=value.label;choice.append(option);}choice.value=String(item.options?.find(option=>option.selected)?.index??'');choice.setAttribute('aria-label',item.name||t('pdf.selectedText'));}
    const allowed=session.permissions||{content:session.can_edit,annotations:session.can_edit,forms:session.can_edit,pages:session.can_edit};
    if(allowed.forms===false)choice.disabled=true;
    $pdf('note').hidden=item.kind==='choice';
    $pdf('apply').disabled=!['text','field','checkbox','choice','note'].includes(item.kind)||item.readonly||!(item.kind==='note'?allowed.annotations:item.annotation!==undefined?allowed.forms:allowed.content);
    $pdf('remove').disabled=!!item.readonly||(item.annotation!==undefined&&!['note','ink'].includes(item.kind))||!(['note','ink'].includes(item.kind)?allowed.annotations:allowed.content);$pdf('note').disabled=!allowed.annotations;$pdf('replace-image').disabled=!allowed.content;
    $pdf('replace-image').hidden=item.kind!=='image';$pdf('font').hidden=item.kind!=='text'||!!item.readonly;
    $pdf('overflow').closest('label').hidden=item.kind!=='text'||!!item.readonly;
    $pdf('apply').hidden=!!item.readonly;$pdf('remove').hidden=!!item.readonly;
    $pdf('text').focus();
  }
  function setLoading(value){
    modal.setAttribute('aria-busy',String(value));$pdf('viewport').setAttribute('aria-busy',String(value));
    $pdf('loading').hidden=!value;
    if(value){cancelInk();window.ReadMDTask.loading($pdf('loading'));$pdf('stage').hidden=true;select(null);}
    for(const control of modal.querySelectorAll('.pdf-toolbar button,.pdf-toolbar input'))if(control.id!=='pdf-close')control.inert=value;
  }
  async function paint(data){
    if(session && (session.pages!==data.pages || session.revision!==data.revision)) navigation=[];
    if(session?.session!==data.session){$pdf('drafts').replaceChildren();listKind=null;navigation=[];}
    session=data;openedPath=data.path||openedPath;updateUnloadGuard();select(null);$pdf('image').src='data:image/bmp;base64,'+data.image;$pdf('stage').style.aspectRatio=data.width+'/'+data.height;
    $pdf('page').value=String(data.page+1);$pdf('page').max=String(data.pages);$pdf('pages').textContent='/ '+data.pages;
    $pdf('previous').disabled=data.page===0;$pdf('next').disabled=data.page+1>=data.pages;$pdf('undo').disabled=!data.can_undo;$pdf('redo').disabled=!data.can_redo;$pdf('save').disabled=!data.dirty;
    $pdf('destination').value=String(data.page+1);$pdf('destination').max=String(data.pages);
    $pdf('insert-page').disabled=data.permissions?.pages===false;
    $pdf('destination').disabled=$pdf('move-page').disabled=data.pages<2||data.permissions?.pages===false;
    $pdf('rotate').disabled=data.permissions?.pages===false;$pdf('delete-page').disabled=data.pages===1||data.permissions?.pages===false;
    updateReadingMode();
    $pdf('font').replaceChildren();for(const name of ['',...(data.fonts||[])]){const option=document.createElement('option');option.value=name;option.textContent=name||t('pdf.originalFont');$pdf('font').append(option);}
    const hits=$pdf('hits');hits.replaceChildren();
    for(const item of [...data.objects,...data.annotations.map(a=>({...a,annotation:a.id}))]){
      if(readingMode)continue;
      if(!['text','image','field','checkbox','choice','note','ink'].includes(item.kind))continue;
      const r=item.bounds;if(!r.width||!r.height)continue;
      const hit=document.createElement('button');hit.type='button';hit.className='pdf-hit';hit.setAttribute('aria-label',item.text||item.name||t(item.kind==='image'?'pdf.image':item.kind==='ink'?'pdf.inkStroke':'pdf.selectedText'));
      hit.style.left=(100*r.x/data.width)+'%';hit.style.top=(100*r.y/data.height)+'%';hit.style.width=(100*r.width/data.width)+'%';hit.style.height=(100*r.height/data.height)+'%';
      hit.onclick=()=>{
        const c=data.coordinates,x=r.x,y=r.y;item.point=[c.origin[0]+x*c.x[0]+y*c.y[0],c.origin[1]+x*c.x[1]+y*c.y[1]];select(item);
      };hits.append(hit);
    }
    for(const link of data.links||[]){
      const r=link.bounds;if(!r.width||!r.height)continue;
      const target=link.target,hit=document.createElement('button');hit.type='button';hit.className='pdf-hit pdf-link';hit.dataset.link=String(link.id);
      hit.pdfTarget=target;labelLink(hit,target);
      hit.style.left=(100*r.x/data.width)+'%';hit.style.top=(100*r.y/data.height)+'%';hit.style.width=(100*r.width/data.width)+'%';hit.style.height=(100*r.height/data.height)+'%';
      hit.onclick=e=>{if(e.altKey&&!readingMode){const x=r.x+r.width/2,y=r.y+r.height/2,item=data.objects.find(o=>o.kind==='text'&&o.bounds.x<=x&&o.bounds.y<=y&&o.bounds.x+o.bounds.width>=x&&o.bounds.y+o.bounds.height>=y);if(item)select(item);return;}navigateLink(target).catch(()=>{$pdf('status').textContent=t('error.pdf_operation_failed');});};
      hits.append(hit);
    }
    $pdf('back').disabled=!navigation.length;
    await $pdf('image').decode();
    $pdf('stage').hidden=false;
  }
  function scrollToTarget(target){
    const viewport=$pdf('viewport'),stage=$pdf('stage');let y=0;
    if(Number.isFinite(target.y)){
      const c=session.coordinates,dx=Number.isFinite(target.x)?target.x-c.origin[0]:0,dy=target.y-c.origin[1],det=c.x[0]*c.y[1]-c.x[1]*c.y[0];
      if(Math.abs(det)>1e-12)y=(dy*c.x[0]-dx*c.x[1])/det;
    }
    const top=stage.getBoundingClientRect().top-viewport.getBoundingClientRect().top+viewport.scrollTop;
    viewport.scrollTo({top:Math.max(0,top+y*stage.clientHeight/session.height-16),behavior:'instant'});
  }
  async function navigateLink(target){
    if(working||!session)return;
    if(target.kind==='external'){
      // A PDF action cannot launch programs, access local files, or execute script.
      if(!/^(https?:\/\/|mailto:)/i.test(target.uri)||/[\u0000-\u001f\u007f]/.test(target.uri))return;
      if(hasPy)await py.open_external(target.uri);else window.open(target.uri,'_blank','noopener');return;
    }
    if(!Number.isInteger(target.page)||target.page<0||target.page>=session.pages)return;
    const previous={page:session.page,top:$pdf('viewport').scrollTop};
    if(target.page!==session.page&&!await refresh(target.page))return;
    await $pdf('image').decode().catch(()=>{});
    navigation.push(previous);if(navigation.length>100)navigation.shift();$pdf('back').disabled=false;select(null);scrollToTarget(target);
  }
  async function navigateBack(){
    if(working||!session||!navigation.length)return;
    const previous=navigation[navigation.length-1];
    if(previous.page!==session.page&&!await refresh(previous.page))return;
    await $pdf('image').decode().catch(()=>{});
    navigation.pop();$pdf('back').disabled=!navigation.length;select(null);$pdf('viewport').scrollTop=previous.top;
  }
  async function request(payload){
    task=crypto.randomUUID();
    const response=await apiFetch('/api/pdf/workspace',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({...payload,task_id:task,allow_signatures:!!$pdf('signatures')?.checked})});
    const data=await response.json();if(!response.ok||!data.ok)throw Error(data.error_code||'pdf_operation_failed');return data;
  }
  async function run(action,extra={},permit=null){
    if(working||!session||(closing&&permit!==closeSavePermit))return false;
    if(readingMode&&['edit','undo','redo','save'].includes(action))return false;
    cancelDeleteConfirmation();
    const old=session,selection=selected,draft=selection?{text:$pdf('text').value,choice:$pdf('choice').value,font:$pdf('font').value,overflow:$pdf('overflow').checked}:null;
    working=true;if(action!=='save')setLoading(true);
    try{
      const data=await request({action,session:old.session,revision:old.revision,page:old.page,width:1600,...extra});
      if(action==='save'){session={...old,...data};updateUnloadGuard();$pdf('save').disabled=true;$pdf('status').textContent=t('pdf.saved');}
      else await paint(data);return true;
    }catch(error){
      // A rejected edit leaves the old page valid. Restore its selection and
      // uncommitted input so overflow/font errors can be corrected in place.
      if(action!=='save'&&session===old){
        $pdf('stage').hidden=false;select(selection);
        if(draft){$pdf('text').value=draft.text;$pdf('choice').value=draft.choice;$pdf('font').value=draft.font;$pdf('overflow').checked=draft.overflow;}
      }
      $pdf('status').textContent=t('error.'+error.message);return false;
    }
    finally{working=false;task=null;setLoading(false);}
  }
  const refresh=number=>run('render',{page:number});const page=delta=>session&&refresh(Math.max(0,Math.min(session.pages-1,session.page+delta)));
  const edit=operation=>run('edit',{operation});
  function cancelInk(){inkSelectionEpoch++;pendingInk=null;if($pdf('stage'))$pdf('stage').style.cursor='';}
  function inkTargetCurrent(target){return !readingMode&&!working&&!closing&&!extracting&&session===target.session&&session?.revision===target.revision&&session.page===target.page&&inkSelectionEpoch===target.epoch;}
  function chooseInk(){
    if(readingMode||working||closing||extracting||!session||session.permissions?.annotations===false)return;
    cancelInk();const target={session,revision:session.revision,page:session.page,epoch:inkSelectionEpoch};
    const input=document.createElement('input');input.type='file';input.accept='.svg,image/svg+xml';
    input.onchange=async()=>{
      const file=input.files?.[0];if(!file||!inkTargetCurrent(target))return;
      try{
        if(!file.size||file.size>768*1024)throw Error('pdf_limit');
        const svg=await file.text();if(!inkTargetCurrent(target))return;
        // Preparation is read-only and uses the exact shared Drawing::open
        // validator. The edit request validates it again before journaling.
        const response=await apiFetch('/api/pdf/workspace',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({action:'prepare_ink',session:session.session,revision:session.revision,svg})});
        const data=await response.json();if(!inkTargetCurrent(target))return;
        if(!response.ok||!data.ok)throw Error(data.error_code||'pdf_operation_failed');
        if(!Number.isInteger(data.width)||!Number.isInteger(data.height)||data.width<1||data.height<1||data.width>8192||data.height>8192)throw Error('pdf_invalid_operation');
        pendingInk={...target,svg,width:data.width,height:data.height};$pdf('stage').style.cursor='crosshair';$pdf('status').textContent=t('pdf.placeInk');
      }catch(error){if(inkTargetCurrent(target))$pdf('status').textContent=t('error.'+error.message);}
    };input.click();
  }
  async function placeInk(event){
    const target=pendingInk;if(!target||!inkTargetCurrent(target)){cancelInk();return false;}
    const rect=$pdf('stage').getBoundingClientRect();if(!rect.width||!rect.height)return false;
    const scale=Math.min(session.width*0.4/target.width,session.height*0.4/target.height);
    const x=Math.max(0,Math.min(session.width-target.width*scale,(event.clientX-rect.left)*session.width/rect.width-target.width*scale/2));
    const y=Math.max(0,Math.min(session.height-target.height*scale,(event.clientY-rect.top)*session.height/rect.height-target.height*scale/2));
    const c=session.coordinates,sx=Math.hypot(...c.x),sy=Math.hypot(...c.y),unit=Math.min(sx,sy);
    if(!sx||!sy||!Number.isFinite(unit)){cancelInk();return false;}
    // PDFium rounds the raster width/height to integers. Normalize that pixel
    // rounding before placing a physically uniform native PDF pen width.
    const transform=[c.origin[0]+x*c.x[0]+y*c.y[0],c.origin[1]+x*c.x[1]+y*c.y[1],c.x[0]*scale*unit/sx,c.x[1]*scale*unit/sx,c.y[0]*scale*unit/sy,c.y[1]*scale*unit/sy];
    cancelInk();return edit({kind:'ink',page:target.page,svg:target.svg,transform});
  }
  function cancelDeleteConfirmation(){if(deleteConfirmation){deleteConfirmation.abort();deleteConfirmation=null;}}
  function insertPage(){
    if(!session||working||closing)return;
    return run('edit',{page:session.page+1,operation:{kind:'insert_page',page:session.page}});
  }
  function movePage(){
    if(!session||working||closing)return;
    const field=$pdf('destination'),to=field.valueAsNumber-1;
    if(!Number.isInteger(to)||to<0||to>=session.pages){field.reportValidity();field.focus();return;}
    if(to!==session.page)return run('edit',{page:to,operation:{kind:'move_page',page:session.page,to}});
  }
  async function deletePage(){
    if(!session||working||closing)return;
    const current=session,revision=current.revision,page=current.page;
    cancelDeleteConfirmation();const controller=new AbortController();deleteConfirmation=controller;
    let confirmed=false;
    try{confirmed=await confirmAction({title:t('pdf.deletePage'),message:t('pdf.deletePageConfirm'),confirmText:t('ai.delete'),cancelText:t('common.cancel'),danger:true,signal:controller.signal});}
    finally{if(deleteConfirmation===controller)deleteConfirmation=null;}
    if(!confirmed||controller.signal.aborted||working||closing||session!==current||current.revision!==revision||current.page!==page)return;
    await edit({kind:'delete_page',page});
  }
  async function apply(){
    if(!selected||working)return;
    const current=session,target=selected;
    const op={kind:target.kind==='note'?'annotation':target.annotation!==undefined?'field':'text',page:current.page,object:target.id,annotation:target.annotation,text:$pdf('text').value,font:$pdf('font').value,allow_overflow:$pdf('overflow').checked};
    if(target.kind==='checkbox')op.checked=!target.checked;
    if(target.kind==='choice'){if(!$pdf('choice').reportValidity())return;op.option=Number($pdf('choice').value);delete op.text;delete op.font;delete op.allow_overflow;}
    if(op.kind==='text'&&op.font&&!await window.ReadMDCapabilities.ensure('fonts'))return;
    // Installation can take time. Never apply the old selection to a newer
    // page or revision after the user has continued working.
    if(session!==current||selected!==target)return;
    await edit(op);
  }
  async function replaceImage(){
    if(!session||!selected||selected.kind!=='image'||working||closing)return;
    const current=session,target=selected,revision=current.revision,page=current.page,object=target.id,epoch=++imageSelectionEpoch;
    // A file picker and image decoder outlive their click. Only that exact
    // selection may commit; a newer picker also permanently cancels this one.
    const currentTarget=()=>session===current&&selected===target&&imageSelectionEpoch===epoch&&current.revision===revision&&current.page===page&&target.id===object&&!working&&!closing;
    const input=document.createElement('input');input.type='file';input.accept='image/png,image/jpeg,image/webp';
    input.onchange=async()=>{const file=input.files?.[0];if(!file||!currentTarget())return;try{
      const bitmap=await createImageBitmap(file);try{if(!currentTarget())return;if(bitmap.width*bitmap.height>4000000)throw Error('pdf_limit');const canvas=document.createElement('canvas');canvas.width=bitmap.width;canvas.height=bitmap.height;const context=canvas.getContext('2d');context.drawImage(bitmap,0,0);const bytes=context.getImageData(0,0,bitmap.width,bitmap.height).data;
      let raw='';for(let i=0;i<bytes.length;i+=32768)raw+=String.fromCharCode(...bytes.subarray(i,i+32768));if(!currentTarget())return;await edit({kind:'image',page,object,width:bitmap.width,height:bitmap.height,rgba:btoa(raw)});
      }finally{bitmap.close();}
    }catch(error){if(currentTarget())$pdf('status').textContent=t('error.'+(error.message==='pdf_limit'?'pdf_limit':'pdf_operation_failed'));}};input.click();
  }
  async function cancelWorkingTask(){
    if(!task)return;
    if(taskCancellation?.id===task){await taskCancellation.promise;return;}
    const id=task,promise=apiFetch('/api/task/cancel',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({id})});
    taskCancellation={id,promise};
    try{await promise;}finally{if(taskCancellation?.promise===promise)taskCancellation=null;}
  }
  async function close(){
    if(closing){if(working){$pdf('status').textContent=t('task.cancelling');await cancelWorkingTask();}return false;}
    closing=true;
    try{
      cancelDeleteConfirmation();
      if(working){$pdf('status').textContent=t('task.cancelling');await cancelWorkingTask();return false;}
      if(session?.dirty){const answer=await promptDirtyClose((openedPath||t('pdf.title')).split(/[\\/]/).pop());if(answer==='cancel')return false;if(answer==='save'&&!await run('save',{},closeSavePermit))return false;}
      if(session){try{await request({action:'close',session:session.session,revision:session.revision,discard:true});}catch(error){$pdf('status').textContent=t('error.'+error.message);return false;}session=null;updateUnloadGuard();}
      if(modal){modal.classList.add('hidden');$pdf('password').value='';}opener?.focus?.();return true;
    }finally{closing=false;}
  }
  async function open(path){
    return queueOpen(path,false);
  }
  function updateReadingMode(){
    const key=readingMode?'pdf.readTitle':'pdf.title',title=$pdf('title'),name=(openedPath||'').split(/[\\/]/).pop();title.dataset.i18n=key;title.textContent=t(key)+(name?' · '+name:'');
    title.title=name;title.style.flex='1 1 0';title.style.minWidth='0';title.style.overflow='hidden';title.style.textOverflow='ellipsis';
    for(const id of ['undo','redo','save','rotate','delete-page','insert-page','destination','move-page']){const node=$pdf(id);node.hidden=readingMode;node.classList.toggle('hidden',readingMode);}
    const signatures=$pdf('signatures').closest('label');signatures.hidden=readingMode;signatures.classList.toggle('hidden',readingMode);
    $pdf('edit-original').hidden=!readingMode;$pdf('edit-original').classList.toggle('hidden',!readingMode);$pdf('edit-original').disabled=!session?.can_edit&&!Object.values(session?.permissions||{}).some(Boolean);
    $pdf('insert-ink').hidden=readingMode;$pdf('insert-ink').classList.toggle('hidden',readingMode);$pdf('insert-ink').disabled=!session||session.permissions?.annotations===false;
    $pdf('extract-markdown').disabled=!session;
    $pdf('status').textContent=t(readingMode?'pdf.readHint':session?.can_edit?'pdf.hint':'error.pdf_read_only')+(session?.dirty?' · '+t('pdf.unsaved'):'');
  }
  async function startEditing(){
    if(working||closing||extracting||!session||(!session.can_edit&&!Object.values(session.permissions||{}).some(Boolean)))return false;
    readingMode=false;working=true;setLoading(true);
    try{await paint(session);return true;}finally{working=false;setLoading(false);}
  }
  async function extractMarkdown(){
    if(working||closing||extracting||opening||!session)return false;
    if(typeof convertFile!=='function'){$pdf('status').textContent=t('convert.moduleUnavailable');return false;}
    extracting=true;const path=openedPath;
    try{
      // Save/discard/cancel belongs to this PDF, before extraction reads its
      // last saved bytes. A cancelled/failed close must never start conversion.
      if(!await close())return false;
      return await convertFile(path)===true;
    }finally{extracting=false;}
  }
  async function queueOpen(path,readOnly){
    if(!path||closing||extracting){showToast(t('error.pdf_busy'));return false;}
    const previous=opening;
    const pending=(async()=>{
      if(previous)await previous.catch(()=>{});
      if(!window.ReadMDCapabilities?.ensure){showToast(t('pdf.readUnavailable'));return false;}
      if(!await window.ReadMDCapabilities.ensure('pdfium'))return false;
      build();const password=openedPath===path?$pdf('password').value:'';
      if(session&&!await close())return false;
      readingMode=readOnly;opener=document.activeElement;openedPath=path;$pdf('password').value=password;updateReadingMode();window.ReadMDModal.open(modal);$pdf('status').textContent=t('app.loading');working=true;setLoading(true);
      try{await paint(await request({action:'open',path,password,width:1600}));return true;}
      catch(error){$pdf('status').textContent=t('error.'+error.message);return false;}
      finally{working=false;task=null;setLoading(false);}
    })();
    opening=pending;
    try{return await pending;}finally{if(opening===pending)opening=null;}
  }
  async function choose(){
    if(hasPy){const path=await py.choose_any_file();if(path)await open(path);return;}
    const input=document.createElement('input');input.type='file';input.accept='.pdf';input.onchange=async()=>{const file=input.files?.[0];if(file){const path=await uploadFile(file);if(path)await open(path);}};input.click();
  }
  async function loadDrafts(){
    if(working||closing)return;listKind='drafts';const result=await request({action:'drafts'}),list=$pdf('drafts');list.replaceChildren();
    if(!result.drafts.length){list.textContent=t('pdf.noDrafts');return;}
    for(const draft of result.drafts){const b=button('resume-'+draft.id,'pdf.drafts',async()=>{const password=$pdf('password').value;if(!await close())return;readingMode=false;window.ReadMDModal.open(modal);working=true;setLoading(true);try{await paint(await request({action:'resume',draft:draft.id,password,width:1600}));}catch(error){$pdf('status').textContent=t('error.'+error.message);}finally{working=false;setLoading(false);}});delete b.dataset.i18n;b.textContent=draft.name+' · '+new Date(draft.created).toLocaleDateString(window.i18n.currentLang);list.append(b);}
  }
  async function loadHistory(){
    if(working||closing||!session)return;listKind='history';const result=await request({action:'history',path:session.path}),list=$pdf('drafts');list.replaceChildren();if(!result.history.length){list.textContent=t('storage.empty');return;}
    const path=session.path;
    for(const entry of result.history){const date=new Date(entry.created).toLocaleString(window.i18n.currentLang),b=button('restore-'+entry.id,'storage.history',async()=>{
      if(!await confirmAction({title:t('pdf.restoreHistory'),message:t('pdf.restoreHistoryConfirm',{date}),confirmText:t('pdf.restoreHistory'),cancelText:t('common.cancel')}))return;
      const password=$pdf('password').value;if(!await close())return;
      let failure;try{await request({action:'restore_history',path,checkpoint:entry.id,expected_source_revision:result.source_revision});}catch(error){failure=error;}
      $pdf('password').value=password;await open(path);if(failure)$pdf('status').textContent=t('error.'+failure.message);
    });delete b.dataset.i18n;b.textContent=date;list.append(b);}
  }
  window.ReadMDPdf={open,read:path=>queueOpen(path,true),choose,close,prepareClose:async()=>{if(opening||extracting){showToast(t('error.pdf_busy'));return false;}return close();},get dirty(){return !!session?.dirty;}};
  async function packRequest(payload){
    const d=await window.ReadMDCapabilities.request(payload);
    if(payload.action!=='status'&&(d.id==='pdfium'||d.id==='ocr')){
      // Installation has already run the engine probe. Update the same module
      // state used by the rest of the reader without starting another poll loop.
      state.modules[d.id==='pdfium'?'pdf_editor':'ocr']=d.installed?'ready':'error';updateModuleUi();
    }
    return d;
  }
  let capabilityPanelRefresh=null,capabilityPanelOperation=null,capabilityPanelGeneration=0;
  const canManageCapabilityPacks=()=>window.ReadMDCapabilities?.canManagePacks?.()??window.READMD_MOBILE!==true;
  const capabilityInstallUnavailable=()=>window.ReadMDCapabilities?.installUnavailableMessage?.()||t('error.capability_install_unavailable');
  const capabilityErrorMessage=error=>error?.message==='capability_install_unavailable'?capabilityInstallUnavailable():t('error.'+error.message);
  function syncCapabilityPanelBusy(){
    const row=document.getElementById('plugin-capability-pack'),busy=!!(capabilityPanelRefresh||capabilityPanelOperation),mutable=canManageCapabilityPacks();
    if(row){row.setAttribute('aria-busy',String(busy));for(const button of row.querySelectorAll('button[data-capability-action]'))button.disabled=busy||!mutable||button.dataset.capabilityBusy==='true';}
    const offline=document.getElementById('plugin-offline-pack');if(offline){offline.disabled=busy||!mutable;offline.hidden=!mutable;offline.classList.toggle('hidden',!mutable);}
  }
  function capabilityActionAllowed(button,data){return canManageCapabilityPacks()&&button.isConnected&&!button.disabled&&!data.busy&&!capabilityPanelRefresh&&!capabilityPanelOperation;}
  async function runCapabilityPanelOperation(action){
    if(capabilityPanelOperation)return false;
    const previous=capabilityPanelRefresh?.promise;
    let release;const operation={done:new Promise(resolve=>{release=resolve;}),refresh:null};
    capabilityPanelOperation=operation;capabilityPanelGeneration++;syncCapabilityPanelBusy();
    try{if(previous)await previous;return await action();}
    finally{
      capabilityPanelOperation=null;release();
      // A queued refresh joins this one after the real operation has settled.
      // Never probe while uninstall owns the capability's exclusive lease.
      await(operation.refresh||window.refreshOfflineCapabilityPack());
    }
  }
  window.refreshOfflineCapabilityPack=()=>{
    if(capabilityPanelOperation){
      const operation=capabilityPanelOperation;
      if(!operation.refresh)operation.refresh=operation.done.then(()=>window.refreshOfflineCapabilityPack());
      return operation.refresh;
    }
    if(capabilityPanelRefresh)return capabilityPanelRefresh.promise;
    const pending={promise:null},generation=capabilityPanelGeneration;capabilityPanelRefresh=pending;syncCapabilityPanelBusy();
    pending.promise=(async()=>{
    const row=document.getElementById('plugin-capability-pack');if(!row)return false;
    try{
    const catalog=await window.ReadMDCapabilities.request({action:'catalog'}),entries=catalog.packs.filter(p=>p.available);
    const results=await Promise.allSettled(entries.map(p=>packRequest({action:'status',id:p.id})));
    if(generation!==capabilityPanelGeneration||capabilityPanelOperation||row!==document.getElementById('plugin-capability-pack'))return false;
    row.replaceChildren();row.classList.remove('hidden');
    const mutable=canManageCapabilityPacks();
    if(!mutable){const note=document.createElement('p');note.className='hint';note.setAttribute('role','status');note.textContent=capabilityInstallUnavailable();row.append(note);}
    for(let i=0;i<results.length;i++){
      const result=results[i],item=document.createElement('div');item.className='plugin-capability-item';row.append(item);
      if(result.status!=='fulfilled'){item.textContent=capabilityErrorMessage(result.reason);continue;}
      const data=result.value,entry=entries[i],engine=window.ReadMDCapabilities.label(entry),name=document.createElement('details');name.className='plugin-capability-details';const summary=document.createElement('summary'),title=document.createElement('strong');title.textContent=engine+' · '+t(data.busy?'error.'+(data.busy_code||'capability_install_busy'):data.installed?'plugin.installed':'plugin.notInstalled');summary.append(title);const purpose=document.createElement('p');purpose.textContent=window.ReadMDCapabilities.description(entry);purpose.hidden=!purpose.textContent;const sizes=document.createElement('p'),installed=window.ReadMDCapabilities.size(entry.installedBytes);sizes.textContent=entry.delivery==='bundled'?t('capability.core.name')+' · '+installed:t('capability.sizes',{download:window.ReadMDCapabilities.size(entry.downloadBytes),installed});name.append(summary,purpose,sizes);item.append(name);
      if(!data.installed&&mutable){const install=document.createElement('button');install.type='button';install.className='tb-btn';install.dataset.capabilityAction='install';install.dataset.capabilityBusy=String(!!data.busy);install.textContent=t('plugin.install');install.id='plugin-capability-install-'+data.id;install.onclick=async()=>{if(!capabilityActionAllowed(install,data))return;await runCapabilityPanelOperation(()=>window.ReadMDCapabilities.ensure(data.id));};item.append(install);}
      if(data.present&&mutable){const remove=document.createElement('button');remove.type='button';remove.className='tb-btn';remove.id=data.id==='pdfium'?'plugin-capability-uninstall':'plugin-capability-uninstall-'+data.id;remove.textContent=t('plugin.uninstall');remove.onclick=async()=>{
        if(!capabilityActionAllowed(remove,data))return;
        try{const result=await runCapabilityPanelOperation(async()=>{
        if(!await confirmAction({title:t('plugin.uninstall'),message:t('capability.uninstallConfirm',{name:engine}),confirmText:t('plugin.uninstall'),cancelText:t('common.cancel'),danger:true}))return;
        const operation=document.createElement('div');operation.className='plugin-capability-operation';
        const progress=document.createElement('progress');progress.max=100;progress.setAttribute('aria-label',t('plugin.uninstall'));
        const status=document.createElement('span');status.setAttribute('role','status');status.setAttribute('aria-live','polite');status.textContent=t('plugin.uninstall')+'…';
        const cancel=document.createElement('button');cancel.type='button';cancel.className='tb-btn';cancel.id='plugin-capability-cancel-'+data.id;cancel.textContent=t('common.cancel');
        operation.append(progress,status,cancel);item.append(operation);
        let cancelTask=null,cancelRequested=false;
        const paint=d=>{cancel.disabled=!['removing'].includes(d.phase);if(d.files_total){progress.value=100*d.files_done/d.files_total;}else{progress.removeAttribute('value');}status.textContent=d.phase==='cancelling'?t('task.cancelling'):t('plugin.uninstall')+'…'+(d.files_total?' '+new Intl.NumberFormat(window.i18n.currentLang).format(d.files_done)+' / '+new Intl.NumberFormat(window.i18n.currentLang).format(d.files_total):'');};
        const requestCancel=async()=>{cancelRequested=true;cancel.disabled=true;status.textContent=t('task.cancelling');if(!cancelTask)return;try{paint(await cancelTask());}catch(error){status.textContent=t('error.'+error.message);}};
        cancel.onclick=requestCancel;
        try{return await window.ReadMDCapabilities.uninstall(data.id,{onJob:(_job,action)=>{cancelTask=action;if(cancelRequested)requestCancel();},onProgress:paint});}
        finally{operation.remove();}
        });if(result)showToast(t(result.cleanup_pending?'capability.cleanupPending':'plugin.uninstallSuccess',{name:engine}));}
        catch(error){if(error.message!=='cancelled')showToast(capabilityErrorMessage(error));}
      };remove.dataset.capabilityAction='uninstall';remove.dataset.capabilityBusy=String(!!data.busy);item.append(remove);}
    }
    return true;
    }catch(error){if(generation===capabilityPanelGeneration&&!capabilityPanelOperation){row.textContent=capabilityErrorMessage(error);row.classList.remove('hidden');}return false;}
    })().finally(()=>{if(capabilityPanelRefresh===pending)capabilityPanelRefresh=null;syncCapabilityPanelBusy();});
    return pending.promise;
  };
  window.installOfflineCapabilityPack=async()=>{
    if(!canManageCapabilityPacks()){showToast(capabilityInstallUnavailable());return false;}
    if(capabilityPanelOperation||capabilityPanelRefresh)return;
    const install=async picked=>{if(!picked)return;try{const installed=await packRequest({action:'install',path:picked});showToast(t('capability.packInstalled',{name:window.ReadMDCapabilities.label(installed.id)}));}catch(error){showToast(t('error.'+error.message));}};
    if(hasPy){await runCapabilityPanelOperation(async()=>install(await py.choose_any_file()));return;}
    const input=document.createElement('input');input.type='file';input.accept='.readmd-pack';input.onchange=async()=>{const file=input.files?.[0];if(!file||capabilityPanelOperation)return;await runCapabilityPanelOperation(async()=>{try{const installed=await window.ReadMDCapabilities.upload(file);showToast(t('capability.packInstalled',{name:window.ReadMDCapabilities.label(installed.id)}));}catch(error){showToast(t('error.'+error.message));}});};input.click();
  };
  document.getElementById('plugin-offline-pack')?.addEventListener('click',()=>window.installOfflineCapabilityPack().catch(()=>showToast(t('error.capability_pack_invalid'))));
  syncCapabilityPanelBusy();
  window.addEventListener('readmd:language-changed',()=>{if(!document.getElementById('plugin-modal')?.classList.contains('hidden'))window.refreshOfflineCapabilityPack();if(session){updateReadingMode();const original=$pdf('font').querySelector('option[value=""]');if(original)original.textContent=t('pdf.originalFont');}});
  window.openPdfEditor=choose;
  document.getElementById('btn-pdf-edit')?.addEventListener('click',choose);
})();
