# OmniNotice Generator — 泛用型公告產生器

Rust 桌面版 v0.2.0。輸入公告事由、人事時地物、日期，依類別規定與多組參考範本產生正式公文或公告。

## 功能

- 直接進入工作區；日期選擇、事由編輯、串流輸出、公告內容可編輯及複製。
- 各類別獨立規定；不限數量的參考範本，動態新增、刪除及儲存。
- 最近 50 筆生成紀錄；雙擊還原，清除前確認。
- 匯出真正的 Word .docx；將 Markdown 雙星號粗體轉為 Word 真粗體。
- 自訂系統提示詞、API URL、選填 API Key、從 API 自動取得模型或手動輸入。
- API 操作在背景執行緒；失敗時保留部分生成文字，但不寫入歷史。

## 統一 API

只使用 OpenAI 相容 API，不需要選擇供應商模式。支援符合此協定的本機或遠端服務。

| 服務 | Base URL 範例 |
|---|---|
| Ollama | http://localhost:11434/v1 |
| LM Studio | http://localhost:1234/v1 |
| llama.cpp server | http://localhost:8080/v1 |
| OpenAI | https://api.openai.com/v1 |

實際網址與模型依服務設定為準。需要支援 GET /models 以及 POST /chat/completions 的標準 SSE 串流；若模型清單不可用，可手動輸入模型 ID。遠端服務建議使用 HTTPS。

## Windows 編譯與使用

安裝 Rust stable（rustup）與 Visual Studio Build Tools 的 Desktop development with C++ 工作負載。

```powershell
git clone https://github.com/ddmmbb-2/omni-notice-generator.git
cd omni-notice-generator
git switch rust-openai
cargo test
cargo build --release
.\target\release\omni-notice-generator.exe
```

合併 Rust 版本至 main 後，不再需要 git switch。執行檔可獨立啟動，不需 Python。Windows 優先使用微軟正黑體；其他系統須有可辨識的 CJK 字型。

## 舊版升級

請先備份原有 config.json 與 history.json。由原本的工作目錄啟動新程式（設定和歷史以目前工作目錄為準），或將兩份檔案複製至新程式的工作目錄。

- 原 Ollama URL 自動附加 /v1，其他自訂路徑保留。
- 舊 t1/t2/t3 自動轉為 ref_templates；既有動態範本、歷史及提示詞保留。
- API Key 沿用 Base64 編碼，並非加密；請保護設定檔。不要上傳 config.json 或 history.json。
- 讀取格式錯誤時禁止覆寫該原檔，請先修復並重新啟動。
- 舊版 Python 程式可由 Git 歷史取得；新版執行路徑不再依賴 Python。

## 維護與驗證

遵循 [AGENTS.md](AGENTS.md)。核心模組含 URL、SSE、設定遷移、提示詞及 DOCX 測試。實機須驗證 Windows UI 與實際 API；測試結果以 cargo / CI 輸出為準。
