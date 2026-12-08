//! AI maintenance: all providers use the same OpenAI-compatible /models and /chat/completions paths.
use crate::data::Settings;
use reqwest::{blocking::{Client, RequestBuilder, Response}, Url};
use serde_json::{json, Value};
use std::{io::{BufRead, BufReader}, time::Duration};
type Result<T> = std::result::Result<T, String>;

pub fn base_url(raw: &str) -> Result<String> {
    let mut u=Url::parse(raw.trim()).map_err(|_| "請輸入完整 API URL（http:// 或 https://）".to_string())?;
    if !matches!(u.scheme(),"http"|"https") || u.host_str().is_none() || !u.username().is_empty()
        || u.password().is_some() || u.query().is_some() || u.fragment().is_some() {
        return Err("API URL 必須為 HTTP(S)，不得含帳密、查詢參數或片段".into());
    }
    let p=u.path().trim_end_matches('/').to_string();
    let p=p.strip_suffix("/chat/completions").or_else(||p.strip_suffix("/models")).unwrap_or(&p);
    u.set_path(if p.is_empty(){"/v1"}else{p});
    Ok(u.as_str().trim_end_matches('/').to_owned())
}
fn client(timeout: u64) -> Result<Client> {
    Client::builder().connect_timeout(Duration::from_secs(8)).timeout(Duration::from_secs(timeout))
        .redirect(reqwest::redirect::Policy::none()).build().map_err(|e|e.to_string())
}
fn auth(b:RequestBuilder,s:&Settings)->RequestBuilder {
    if s.api_key.trim().is_empty(){b}else{b.bearer_auth(s.api_key.trim())}
}
fn redact(msg:&str,s:&Settings)->String {
    let key=s.api_key.trim();
    let safe=if key.is_empty(){msg.to_owned()}else{msg.replace(key,"[已隱藏]")};
    safe.chars().take(1500).collect()
}
fn checked(r:Response,s:&Settings)->Result<Response> {
    if r.status().is_success(){return Ok(r)}
    let status=r.status();
    let msg=r.text().unwrap_or_default();
    Err(format!("HTTP {status}：{}",redact(&msg,s)))
}
pub fn models(s:&Settings)->Result<Vec<String>> {
    let url=format!("{}/models",base_url(&s.api_url)?);
    let r=auth(client(20)?.get(url),s).send().map_err(|e|redact(&e.to_string(),s))?;
    let j:Value=checked(r,s)?.json().map_err(|e|redact(&e.to_string(),s))?;
    let list=j["data"].as_array().ok_or("模型清單格式不符 OpenAI API")?;
    let mut out:Vec<_>=list.iter().filter_map(|x|x["id"].as_str()).filter(|s|!s.is_empty()).map(str::to_owned).collect();
    out.sort();out.dedup();Ok(out)
}
#[derive(Default)]
struct StreamState { output:String, finished:bool, done:bool }
impl StreamState {
    fn event(&mut self,data:&str,token:&mut impl FnMut(&str))->Result<()> {
        if data.trim()=="[DONE]" {self.done=true;return Ok(())}
        let j:Value=serde_json::from_str(data).map_err(|e|format!("串流 JSON 格式錯誤：{e}"))?;
        if let Some(e)=j.get("error").filter(|e|!e.is_null()){return Err(format!("API 串流錯誤：{e}"))}
        if let Some(c)=j["choices"].as_array().and_then(|v|v.first()) {
            if let Some(t)=c["delta"]["content"].as_str(){self.output.push_str(t);token(t);}
            if let Some(f)=c["finish_reason"].as_str(){
                match f {"stop"=>self.finished=true,"length"=>return Err("模型達到輸出上限，保留部分內容但不寫入歷史".into()),_=>return Err(format!("生成未正常完成：{f}"))}
            }
        }
        Ok(())
    }
}
fn read_stream(reader:impl BufRead,mut token:impl FnMut(&str))->Result<String> {
    let mut state=StreamState::default();
    let mut data=Vec::new();
    for line in reader.lines() {
        let line=line.map_err(|e|format!("串流中斷：{e}"))?;
        if line.is_empty() {
            if !data.is_empty(){state.event(&data.join("\n"),&mut token)?;data.clear();}
            if state.done {break}
        } else if let Some(s)=line.strip_prefix("data:") {
            data.push(s.strip_prefix(' ').unwrap_or(s).to_owned());
        }
    }
    if !state.done && !data.is_empty(){state.event(&data.join("\n"),&mut token)?;}
    if !state.done && !state.finished{return Err("串流未收到完成訊號，未寫入歷史".into())}
    if state.output.trim().is_empty(){return Err("模型沒有回傳公告文字".into())}
    Ok(state.output)
}
pub fn generate(s:&Settings,prompt:&str,token:impl FnMut(&str))->Result<String> {
    if s.selected_model.trim().is_empty(){return Err("請先選擇或輸入模型".into())}
    let url=format!("{}/chat/completions",base_url(&s.api_url)?);
    let payload=json!({"model":s.selected_model.trim(),"messages":[{"role":"system","content":s.system_prompt},{"role":"user","content":prompt}],"stream":true});
    let r=auth(client(600)?.post(url),s).json(&payload).send().map_err(|e|redact(&e.to_string(),s))?;
    let r=checked(r,s)?;
    read_stream(BufReader::new(r),token).map_err(|e|redact(&e,s))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn urls(){
        assert_eq!(base_url("http://localhost:11434/").unwrap(),"http://localhost:11434/v1");
        assert_eq!(base_url("https://host/proxy/v1/chat/completions").unwrap(),"https://host/proxy/v1");
        assert!(base_url("ftp://host").is_err());assert!(base_url("http://user:pass@host").is_err());
    }
    #[test] fn sse_normal(){
        let s=": ping\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"公告\"}}]}\n\ndata: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
        let mut tokens=String::new();assert_eq!(read_stream(s.as_bytes(),|t|tokens.push_str(t)).unwrap(),"公告");assert_eq!(tokens,"公告");
    }
    #[test] fn truncated_and_error(){
        assert!(read_stream(b"data: {\"choices\":[{\"delta\":{\"content\":\"x\"}}]}\n\n".as_slice(), |_|{}).is_err());
        assert!(read_stream(b"data: {\"error\":{\"message\":\"bad\"}}\n\n".as_slice(), |_|{}).is_err());
    }
}
