//! Encode caller-owned frozen text only. No path, file grant, review action,
//! pending decision, or persistent snapshot is accepted by this endpoint.
use crate::{server::{Request,Response},ApiError,ApiResult,App};
use base64::{engine::general_purpose::STANDARD,Engine};
use encoding_rs::{BIG5,GB18030,GBK,UTF_16BE,UTF_16LE,WINDOWS_1252};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::sync::Arc;

const MAX_BYTES:usize=32*1024*1024;
fn error(code:&str)->ApiError{ApiError::new(if code=="copy_snapshot_changed"{409}else{422},code)}
fn check()->ApiResult<()>{if crate::speech::cancelled(){Err(error("cancelled"))}else{Ok(())}}
fn digest(bytes:&[u8])->String{format!("{:x}",Sha256::digest(bytes))}

pub(crate) fn line_ending(source:&str)->&'static str{
    let(mut lf,mut cr,mut crlf)=(false,false,false);let mut bytes=source.bytes().peekable();
    while let Some(byte)=bytes.next(){match byte{
        b'\r' if bytes.peek()==Some(&b'\n')=>{crlf=true;bytes.next();},
        b'\r'=>cr=true,b'\n'=>lf=true,_=>(),
    }}
    if usize::from(lf)+usize::from(cr)+usize::from(crlf)>1{"mixed"}
    else if crlf{"crlf"}else if cr{"cr"}else if lf{"lf"}else{"none"}
}
fn charset(encoding:&str)->&str{match encoding{
    "utf-8-sig"=>"utf-8","utf-16-le"=>"utf-16le","utf-16-be"=>"utf-16be",
    "cp1252"=>"windows-1252","latin-1"=>"iso-8859-1","ascii"=>"us-ascii",other=>other,
}}
pub(crate) fn round_trips(bytes:&[u8],source:&str,encoding:&str)->bool{
    let decoded=match encoding{
        "utf-8"=>std::str::from_utf8(bytes).ok().map(std::borrow::Cow::Borrowed),
        "utf-8-sig"=>bytes.strip_prefix(&[0xef,0xbb,0xbf]).and_then(|bytes|std::str::from_utf8(bytes).ok()).map(std::borrow::Cow::Borrowed),
        "utf-16-le"=>bytes.strip_prefix(&[0xff,0xfe]).and_then(|bytes|UTF_16LE.decode_without_bom_handling_and_without_replacement(bytes)),
        "utf-16-be"=>bytes.strip_prefix(&[0xfe,0xff]).and_then(|bytes|UTF_16BE.decode_without_bom_handling_and_without_replacement(bytes)),
        "gb18030"=>GB18030.decode_without_bom_handling_and_without_replacement(bytes),
        "gbk"=>GBK.decode_without_bom_handling_and_without_replacement(bytes),
        "big5"=>BIG5.decode_without_bom_handling_and_without_replacement(bytes),
        "cp1252"=>WINDOWS_1252.decode_without_bom_handling_and_without_replacement(bytes),
        "latin-1"|"ascii"=>Some(std::borrow::Cow::Owned(bytes.iter().copied().map(char::from).collect())),
        _=>None,
    };
    decoded.is_some_and(|decoded|decoded==source)
}
fn encode_text(source:&str,label:&str,expected_revision:&str,expected_ending:&str,format:&str,checked:&dyn Fn()->ApiResult<()>)->ApiResult<Value>{
    checked()?;
    if source.len()>MAX_BYTES{return Err(error("copy_snapshot_budget"));}
    let revision=crate::document_transaction::revision(source);let ending=line_ending(source);
    if expected_revision!=revision||expected_ending!=ending{return Err(error("copy_snapshot_changed"));}
    let encoding=crate::text_encoding::canonical_name(label).ok_or_else(||error("unsupported_encoding"))?;
    let media=match format{"markdown"=>"text/markdown","text"=>"text/plain",_=>return Err(error("copy_snapshot_invalid"))};
    let bytes=crate::text_encoding::encode(source,encoding).map_err(|failure|match failure{
        crate::text_encoding::EncodeError::Unrepresentable{..}=>error("encoding_unrepresentable"),
        crate::text_encoding::EncodeError::Unknown(_)=>error("unsupported_encoding"),
    })?;
    checked()?;
    if bytes.len()>MAX_BYTES{return Err(error("copy_snapshot_budget"));}
    if !round_trips(&bytes,source,encoding){return Err(error("copy_encoding_not_lossless"));}
    checked()?;
    let sha256=digest(&bytes);let base64=STANDARD.encode(&bytes);checked()?;
    Ok(json!({"ok":true,"format":format,"revision":revision,"line_ending":ending,
        "encoding":encoding,"mime":format!("{media};charset={}",charset(encoding)),
        "transfer_encoding":"base64","bytes_base64":base64,"size":bytes.len(),"sha256":sha256}))
}
pub(crate) fn handle(_app:&Arc<App>,request:&Request)->ApiResult<Response>{
    if request.method!="POST"{return Err(ApiError::new(405,"method_not_allowed"));}
    if request.body.len()>MAX_BYTES{return Err(error("copy_snapshot_budget"));}
    if request.header("content-type")!=Some("application/octet-stream")||!request.query.is_empty()
        ||request.headers.keys().any(|key|key.starts_with("x-readmd-copy-")&&!matches!(key.as_str(),
            "x-readmd-copy-encoding"|"x-readmd-copy-revision"|"x-readmd-copy-line-ending"|"x-readmd-copy-format")){
        return Err(error("copy_snapshot_invalid"));
    }
    let header=|key:&str|request.header(key).filter(|value|!value.is_empty()&&value.len()<=64&&value.bytes().all(|byte|byte.is_ascii_graphic()))
        .ok_or_else(||error("copy_snapshot_invalid"));
    let source=std::str::from_utf8(&request.body).map_err(|_|error("copy_snapshot_invalid"))?;
    Ok(Response::json(&encode_text(source,header("x-readmd-copy-encoding")?,header("x-readmd-copy-revision")?,
        header("x-readmd-copy-line-ending")?,header("x-readmd-copy-format")?,&check)?))
}

#[cfg(test)]
mod tests;
