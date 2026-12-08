//! AI maintenance: preserve the Python config/history JSON contracts; never overwrite unreadable data.
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io::Write, path::Path};

pub const CONFIG: &str = "config.json";
pub const HISTORY: &str = "history.json";
pub const DEFAULT_PROMPT: &str = "你是一個專業的行政公文與公告撰寫助手。請根據使用者提供的「相關規定」、「參考範本」以及「事由（人事時地物）」，生成一篇格式嚴謹、用字精準的官方公告。";

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub api_url: String,
    pub api_key: String,
    pub selected_model: String,
    pub system_prompt: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self { api_url: "http://localhost:11434/v1".into(), api_key: String::new(),
            selected_model: String::new(), system_prompt: DEFAULT_PROMPT.into() }
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Template {
    pub rules: String,
    pub ref_templates: Vec<String>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub settings: Settings,
    pub templates: BTreeMap<String, Template>,
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct History {
    pub date: String,
    pub category: String,
    pub reason: String,
    pub result: String,
}
type Result<T> = std::result::Result<T, String>;
fn read_json<T: serde::de::DeserializeOwned + Default>(path: &Path) -> Result<T> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("{} 格式錯誤：{e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(format!("{} 讀取失敗：{e}", path.display())),
    }
}
pub fn parse_config(mut v: serde_json::Value) -> Result<Config> {
    if v.is_null() { return Err("設定檔不可為 null".into()); }
    if let Some(s) = v.get_mut("settings").and_then(|x| x.as_object_mut()) {
        if let Some(key) = s.get_mut("api_key") {
            if let Some(raw) = key.as_str() {
                if let Ok(decoded) = STANDARD.decode(raw) {
                    if let Ok(decoded) = String::from_utf8(decoded) {
                        *key = decoded.into();
                    }
                }
            }
        }
        // Only migrate legacy native Ollama addresses. Preserve custom path prefixes.
        if s.get("api_mode").and_then(|x| x.as_str()) == Some("Ollama") {
            if let Some(url) = s.get_mut("api_url") {
                if let Some(raw) = url.as_str() {
                    let raw = raw.trim_end_matches('/');
                    if !raw.ends_with("/v1") { *url = format!("{raw}/v1").into(); }
                }
            }
        }
    }
    if let Some(templates) = v.get_mut("templates").and_then(|x| x.as_object_mut()) {
        for t in templates.values_mut().filter_map(|x| x.as_object_mut()) {
            if !t.contains_key("ref_templates") {
                let refs: Vec<String> = ["t1", "t2", "t3"].iter()
                    .filter_map(|k| t.get(*k).and_then(|x| x.as_str()))
                    .filter(|s| !s.trim().is_empty()).map(str::to_owned).collect();
                t.insert("ref_templates".into(), serde_json::json!(refs));
            }
        }
    }
    serde_json::from_value(v).map_err(|e| format!("設定檔格式錯誤：{e}"))
}
pub fn load_config() -> Result<Config> {
    if !Path::new(CONFIG).exists() {
        // A permission failure must not be treated as an absent file.
        match fs::metadata(CONFIG) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Config::default()),
            Err(e) => return Err(e.to_string()),
            Ok(_) => {}
        }
    }
    parse_config(read_json(Path::new(CONFIG))?)
}
pub fn load_history() -> Result<Vec<History>> { read_json(Path::new(HISTORY)) }

// Same-directory atomic replacement: a failed write leaves the old file intact.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    temp.write_all(bytes).and_then(|_| temp.as_file().sync_all()).map_err(|e| e.to_string())?;
    temp.persist(path).map_err(|e| e.error.to_string())?;
    Ok(())
}
pub fn save_config(c: &Config) -> Result<()> {
    let mut disk = c.clone();
    disk.settings.api_key = STANDARD.encode(disk.settings.api_key.as_bytes());
    let mut v = serde_json::to_value(disk).map_err(|e| e.to_string())?;
    // Kept for backward readability by older versions; never used for dispatch.
    v["settings"]["api_mode"] = "OpenAI".into();
    write_atomic(Path::new(CONFIG), &serde_json::to_vec_pretty(&v).map_err(|e| e.to_string())?)
}
pub fn save_history(h: &[History]) -> Result<()> {
    write_atomic(Path::new(HISTORY), &serde_json::to_vec_pretty(h).map_err(|e| e.to_string())?)
}
pub fn prompt(h: &History, t: &Template) -> String {
    let refs = t.ref_templates.iter().enumerate().filter(|(_, s)| !s.trim().is_empty())
        .map(|(i,s)| format!("--- 參考範本 ({}) ---\n{s}\n\n", i+1)).collect::<String>();
    let refs = if refs.is_empty() { "（無提供特定範本參考，請依標準公文格式自由發揮）".into() } else { refs };
    let date = chrono::NaiveDate::parse_from_str(&h.date, "%Y-%m-%d")
        .map(|d| d.format("%Y年%m月%d日").to_string()).unwrap_or_else(|_| h.date.clone());
    format!("【發文類別】: {}\n【發文日期】: {date}\n【此類別相關法規/辦法】:\n{}\n\n【公文參考範本群】:\n{refs}\n【當前發文事由實況】:\n{}\n\n請嚴格參照上述法規與範本格式，為我生成正式的公文公告。", h.category, t.rules, h.reason)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn legacy_migration() {
        let c = parse_config(serde_json::json!({"settings":{"api_mode":"Ollama","api_url":"http://host:11434","api_key":"YWJj"},"templates":{"通知":{"rules":"規則","t1":"甲","t2":"","t3":"乙"}}})).unwrap();
        assert_eq!(c.settings.api_url,"http://host:11434/v1");
        assert_eq!(c.settings.api_key,"abc");
        assert_eq!(c.templates["通知"].ref_templates, vec!["甲","乙"]);
    }
    #[test] fn modern_config_preserves_url_and_empty_refs() {
        let c = parse_config(serde_json::json!({"settings":{"api_mode":"OpenAI","api_url":"https://example.org/custom"},"templates":{"A":{"ref_templates":[],"t1":"old"}}})).unwrap();
        assert_eq!(c.settings.api_url,"https://example.org/custom");
        assert!(c.templates["A"].ref_templates.is_empty());
    }
    #[test] fn invalid_config_rejected() { assert!(parse_config(serde_json::json!({"templates":[]})).is_err()); }
    #[test] fn prompt_includes_all_nonempty_templates() {
        let h=History{date:"2026-12-08".into(),category:"A".into(),reason:"事由".into(),result:String::new()};
        let p=prompt(&h,&Template{rules:"規則".into(),ref_templates:vec!["甲".into()," ".into(),"乙".into()]});
        assert!(p.contains("2026年12月08日") && p.contains("規則") && p.contains("甲") && p.contains("乙") && p.contains("事由"));
    }
}
