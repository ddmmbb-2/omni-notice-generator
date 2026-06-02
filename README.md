# OmniNotice Generator (泛用型公告產生器 - 終極完全體)

這是一款專為提高行政庶務效率而開發的**智慧型公文與公告產生器**。本專案採用 Python + PyQt6 打造精美的圖形介面，並無縫整合本地端大語言模型（如 Gemma 3, Qwen 2.5）與雲端 OpenAI API。

使用者只需輸入白話的發文事由（人事時地物），系統便會自動融合該類別的相關法規，並精準參照你所提供的**無上限多組經典公文範本**，現場模擬並生成排版嚴謹、用語官方的正式公告。

### ✨ 核心特色

* 📥 **操作直覺的開門見山 UI**：調整後的工作流程，一打開程式即是工作面板，大幅降低心智負擔。
* ➕ **無上限動態範本管理**：打破傳統死板的欄位限制，可針對不同公告類別自由增刪、無限擴充參考範本，並具備舊版配置無痛升級相容機制。
* ⚡ **打字機流式輸出 (Streaming)**：比照 ChatGPT 體驗，文字即時逐字吐出，拒絕盲目等待。
* 💾 **歷史生成紀錄側邊欄**：自動保存最近 50 筆生成紀錄，雙擊滑鼠即可秒還原當天的事由與生成現場。
* 📝 **Markdown 轉 Word 真粗體**：一鍵匯出 `.docx` 檔案，底層會自動解析 AI 的 `**粗體**` 語法並轉換為 Word 內建的真正粗體，免去手動排版的痛苦。
* 🔒 **金鑰安全編碼**：設定檔中的 OpenAI API Key 拒絕明文暴露，自動採用 Base64 進行混淆編碼儲存。
* 🧵 **非同步多執行緒技術**：AI 生成與連線檢查皆在背景背景線程流暢執行，介面完全不卡死。

### 🛠️ 技術棧

* **Language:** Python 3.x
* **GUI Framework:** PyQt6
* **AI Integration:** Ollama API (Local LLM), OpenAI API (Cloud)
* **Data Storage:** JSON (Config / History)
* **Document Export:** python-docx

### 🚀 快速開始

1. 克隆此專案：
   ```bash
   git clone [https://github.com/你的帳號/omni-notice-generator.git](https://github.com/你的帳號/omni-notice-generator.git)
