import sys
import json
import os
import threading
import base64
import re  
import requests
from PyQt6.QtWidgets import (
    QApplication, QMainWindow, QTabWidget, QWidget, QVBoxLayout, 
    QHBoxLayout, QFormLayout, QComboBox, QLineEdit, QTextEdit, 
    QPushButton, QLabel, QDateEdit, QMessageBox, QInputDialog,
    QListWidget, QListWidgetItem, QFileDialog, QScrollArea
)
from PyQt6.QtCore import QDate, pyqtSignal, QObject

CONFIG_FILE = "config.json"
HISTORY_FILE = "history.json"

class WorkerSignals(QObject):
    token = pyqtSignal(str)          
    finished = pyqtSignal(str, dict) 
    error = pyqtSignal(str)          
    status = pyqtSignal(str, bool)   

class AnnouncementGenerator(QMainWindow):
    def __init__(self):
        super().__init__()
        self.setWindowTitle("泛用型公告產生器 - 終極完全體 (動態範本版)")
        self.resize(1050, 750) 
        
        # 用於追蹤動態範本欄位的清單
        self.template_fields = []
        
        # 初始化資料
        self.config = self.load_config()
        self.signals = WorkerSignals()
        
        # 綁定非同步執行緒訊號
        self.signals.token.connect(self.on_token_received)
        self.signals.finished.connect(self.on_generation_finished)
        self.signals.error.connect(self.on_generation_error)
        self.signals.status.connect(self.update_connection_status)

        # 建立分頁系統
        self.tabs = QTabWidget()
        self.setCentralWidget(self.tabs)
        
        # 初始化三個頁面
        self.init_workspace_tab()
        self.init_templates_tab()
        self.init_settings_tab()
        
        # 初始資料同步
        self.sync_models_ui()
        self.refresh_template_dropdowns()
        self.refresh_history_ui()
        self.check_ai_connection()

    # --- 資料持久化與相容性升級 ---
    def load_config(self):
        if os.path.exists(CONFIG_FILE):
            try:
                with open(CONFIG_FILE, "r", encoding="utf-8") as f:
                    data = json.load(f)
                    
                    # 1. 解密 API Key
                    encoded_key = data["settings"].get("api_key", "")
                    if encoded_key:
                        try:
                            data["settings"]["api_key"] = base64.b64decode(encoded_key.encode('utf-8')).decode('utf-8')
                        except:
                            pass 
                    
                    # 2. 【核心升級】：自動將舊版 t1, t2, t3 升級為不限數量的 ref_templates 陣列
                    if "templates" in data:
                        for cat, content in data["templates"].items():
                            if "ref_templates" not in content:
                                legacy_list = []
                                for old_key in ["t1", "t2", "t3"]:
                                    if old_key in content and content[old_key].strip():
                                        legacy_list.append(content[old_key])
                                content["ref_templates"] = legacy_list
                                # 移除舊格式欄位
                                content.pop("t1", None); content.pop("t2", None); content.pop("t3", None)
                    return data
            except:
                pass
        return {
            "settings": {
                "api_mode": "Ollama",
                "api_url": "http://localhost:11434",
                "api_key": "",
                "selected_model": "",
                "system_prompt": "你是一個專業的行政公文與公告撰寫助手。請根據使用者提供的「相關規定」、「參考範本」以及「事由（人事時地物）」，生成一篇格式嚴謹、用字精準的官方公告。"
            },
            "templates": {}
        }

    def save_config(self):
        save_data = json.loads(json.dumps(self.config))
        raw_key = save_data["settings"].get("api_key", "")
        if raw_key:
            save_data["settings"]["api_key"] = base64.b64encode(raw_key.encode('utf-8')).decode('utf-8')
        
        with open(CONFIG_FILE, "w", encoding="utf-8") as f:
            json.dump(save_data, f, ensure_ascii=False, indent=4)

    def load_history(self):
        if os.path.exists(HISTORY_FILE):
            try:
                with open(HISTORY_FILE, "r", encoding="utf-8") as f:
                    return json.load(f)
            except:
                pass
        return []

    def save_history_item(self, item):
        history = self.load_history()
        history.insert(0, item)
        history = history[:50] 
        with open(HISTORY_FILE, "w", encoding="utf-8") as f:
            json.dump(history, f, ensure_ascii=False, indent=4)
        self.refresh_history_ui()

    # --- 1. 工作頁面 ---
    def init_workspace_tab(self):
        tab = QWidget()
        main_h_layout = QHBoxLayout() 
        
        left_layout = QVBoxLayout()
        form_layout = QFormLayout()
        self.work_category_combo = QComboBox()
        
        self.date_input = QDateEdit()
        self.date_input.setCalendarPopup(True)
        self.date_input.setDate(QDate.currentDate())
        
        self.reason_input = QTextEdit()
        self.reason_input.setPlaceholderText("請詳細描述人事時地物內容...")
        
        form_layout.addRow("選取公告類別:", self.work_category_combo)
        form_layout.addRow("發文日期:", self.date_input)
        form_layout.addRow("公告事由 (人事時地物):", self.reason_input)
        left_layout.addLayout(form_layout)
        
        status_layout = QHBoxLayout()
        self.status_label = QLabel("AI 連線狀態檢查中...")
        status_layout.addWidget(self.status_label)
        
        self.generate_btn = QPushButton("產生公文/公告")
        self.generate_btn.setStyleSheet("background-color: #4CAF50; color: white; font-weight: bold; height: 35px;")
        self.generate_btn.clicked.connect(self.start_generation_thread)
        status_layout.addWidget(self.generate_btn)
        left_layout.addLayout(status_layout)
        
        left_layout.addWidget(QLabel("生成結果輸出 (支援打字機即時輸出):"))
        self.output_text = QTextEdit()
        left_layout.addWidget(self.output_text)
        
        self.export_word_btn = QPushButton("匯出為 Word 檔案 (.docx)")
        self.export_word_btn.setStyleSheet("background-color: #2B579A; color: white; font-weight: bold; height: 30px;")
        self.export_word_btn.clicked.connect(self.export_to_word)
        left_layout.addWidget(self.export_word_btn)
        
        right_layout = QVBoxLayout()
        right_layout.addWidget(QLabel("📜 歷史生成紀錄 (雙擊快速載入):"))
        self.history_list = QListWidget()
        self.history_list.itemDoubleClicked.connect(self.load_history_item_to_ui)
        right_layout.addWidget(self.history_list)
        
        clear_history_btn = QPushButton("清除所有歷史清單")
        clear_history_btn.clicked.connect(self.clear_all_history)
        right_layout.addWidget(clear_history_btn)
        
        main_h_layout.addLayout(left_layout, 3)
        main_h_layout.addLayout(right_layout, 1)
        
        tab.setLayout(main_h_layout)
        self.tabs.addTab(tab, "1. 工作頁面")

    def refresh_history_ui(self):
        self.history_list.clear()
        history_data = self.load_history()
        for item in history_data:
            title = f"[{item['date']}] {item['category']} - {item['reason'][:15]}..."
            list_item = QListWidgetItem(title)
            list_item.setData(100, item) 
            self.history_list.addItem(list_item)

    def load_history_item_to_ui(self, item):
        data = item.data(100)
        self.work_category_combo.setCurrentText(data["category"])
        qdate = QDate.fromString(data["date"], "yyyy-MM-dd")
        if qdate.isValid(): self.date_input.setDate(qdate)
        self.reason_input.setPlainText(data["reason"])
        self.output_text.setPlainText(data["result"])
        QMessageBox.information(self, "提示", "歷史紀錄已成功還原至工作區！")

    def clear_all_history(self):
        reply = QMessageBox.question(self, "確認", "確定要清空所有歷史公告產出紀錄嗎？", 
                                     QMessageBox.StandardButton.Yes | QMessageBox.StandardButton.No)
        if reply == QMessageBox.StandardButton.Yes:
            if os.path.exists(HISTORY_FILE): os.remove(HISTORY_FILE)
            self.refresh_history_ui()

    def export_to_word(self):
        text = self.output_text.toPlainText().strip()
        if not text or text == "請稍候...":
            QMessageBox.warning(self, "提示", "目前沒有完整的公告內容可供匯出。")
            return
        
        file_path, _ = QFileDialog.getSaveFileName(self, "匯出 Word 檔案", "", "Word Files (*.docx)")
        if file_path:
            try:
                import docx
                doc = docx.Document()
                for line in text.split('\n'):
                    p = doc.add_paragraph()
                    parts = re.split(r'(\*\*.*?\*\*)', line)
                    for part in parts:
                        if part.startswith('**') and part.endswith('**'):
                            clean_text = part[2:-2]
                            run = p.add_run(clean_text)
                            run.bold = True
                        else:
                            p.add_run(part)
                doc.save(file_path)
                QMessageBox.information(self, "成功", "Word 公告檔案匯出成功（Markdown 粗體已自動轉換）！")
            except Exception as e:
                QMessageBox.critical(self, "錯誤", f"無法成功建立 Word 檔案:\n{str(e)}")

    # --- 2. 新增修改範本頁面 (全面重寫為動態增減結構) ---
    def init_templates_tab(self):
        tab = QWidget()
        layout = QVBoxLayout()
        
        # 頂部類別選擇與新增
        top_layout = QHBoxLayout()
        self.template_select = QComboBox()
        self.template_select.currentTextChanged.connect(self.load_selected_template)
        new_template_btn = QPushButton("新增新類別範本")
        new_template_btn.clicked.connect(self.add_new_template_category)
        
        top_layout.addWidget(QLabel("選擇或修改範本類別:"))
        top_layout.addWidget(self.template_select, 2)
        top_layout.addWidget(new_template_btn)
        layout.addLayout(top_layout)
        
        # 法規輸入區 (維持固定在最上方)
        form_layout = QFormLayout()
        self.tpl_rules = QTextEdit()
        self.tpl_rules.setMaximumHeight(100)
        form_layout.addRow("◆ 該類別之相關規定/辦法:", self.tpl_rules)
        layout.addLayout(form_layout)
        
        # 標題與動態新增按鈕
        mid_layout = QHBoxLayout()
        mid_layout.addWidget(QLabel("<b>◆ 公文參考範本清單 (可自由增刪，不限數量):</b>"))
        add_field_btn = QPushButton("➕ 新增一組公文範本欄位")
        add_field_btn.setStyleSheet("background-color: #E1F5FE; font-weight: bold; color: #0288D1;")
        add_field_btn.clicked.connect(lambda: self.add_template_field_ui(""))
        mid_layout.addWidget(add_field_btn)
        layout.addLayout(mid_layout)
        
        # 無限延伸的動態滾動區域 (關鍵元件)
        self.scroll_area = QScrollArea()
        self.scroll_area.setWidgetResizable(True)
        self.scroll_widget = QWidget()
        self.dynamic_tpl_layout = QVBoxLayout(self.scroll_widget)
        self.dynamic_tpl_layout.addStretch() # 底端彈簧，將元件固定朝上推
        self.scroll_area.setWidget(self.scroll_widget)
        layout.addWidget(self.scroll_area)
        
        # 儲存按鈕
        save_tpl_btn = QPushButton("儲存此類別完整設定與範本")
        save_tpl_btn.setStyleSheet("background-color: #00766c; color: white; font-weight: bold; height: 32px;")
        save_tpl_btn.clicked.connect(self.save_current_template)
        layout.addWidget(save_tpl_btn)
        
        tab.setLayout(layout)
        self.tabs.addTab(tab, "2. 範本管理")

    def add_template_field_ui(self, text=""):
        """動態在滾動區域中插入一組範本輸入框（包含標題與獨立刪除鈕）"""
        container = QWidget()
        row_layout = QVBoxLayout(container)
        row_layout.setContentsMargins(5, 5, 5, 10)
        
        # 頂部控制列
        top_bar = QHBoxLayout()
        lbl = QLabel("公文範本參照")
        lbl.setStyleSheet("font-weight: bold; color: #555;")
        del_btn = QPushButton("❌ 刪除此範本")
        del_btn.setStyleSheet("background-color: #FFEBEE; color: #C62828; border: 1px solid #FFCDD2; padding: 2px 8px;")
        top_bar.addWidget(lbl)
        top_bar.addStretch()
        top_bar.addWidget(del_btn)
        row_layout.addLayout(top_bar)
        
        # 輸入框
        editor = QTextEdit()
        editor.setPlainText(text)
        editor.setMinimumHeight(120)
        editor.setPlaceholderText("請在此處貼上該類別的標準公文或公告範本...")
        row_layout.addWidget(editor)
        
        # 刪除事件處理
        def remove_field():
            self.dynamic_tpl_layout.removeWidget(container)
            container.deleteLater()
            self.template_fields = [f for f in self.template_fields if f["widget"] != container]
            self.update_template_indexes()
            
        del_btn.clicked.connect(remove_field)
        
        # 確保元件插在最底部的 Stretch 彈簧之前
        self.dynamic_tpl_layout.insertWidget(self.dynamic_tpl_layout.count() - 1, container)
        
        # 紀錄至追蹤清單中
        self.template_fields.append({"widget": container, "editor": editor, "label": lbl})
        self.update_template_indexes()

    def update_template_indexes(self):
        """重新編號所有範本欄位的顯示名稱數字"""
        for idx, field in enumerate(self.template_fields):
            field["label"].setText(f"公文範本參照 ({idx + 1})")

    def refresh_template_dropdowns(self):
        categories = list(self.config["templates"].keys())
        self.template_select.blockSignals(True)
        self.template_select.clear()
        self.template_select.addItems(categories)
        self.template_select.blockSignals(False)
        
        self.work_category_combo.clear()
        self.work_category_combo.addItems(categories)
        if categories: self.load_selected_template(self.template_select.currentText())

    def load_selected_template(self, name):
        # 先清空目前的動態 UI 欄位
        for field in self.template_fields:
            field["widget"].deleteLater()
        self.template_fields.clear()
        
        if not name or name not in self.config["templates"]:
            self.tpl_rules.clear()
            return
            
        data = self.config["templates"][name]
        self.tpl_rules.setPlainText(data.get("rules", ""))
        
        # 讀取不限數量的範本清單並動態生成欄位
        ref_tpls = data.get("ref_templates", [])
        for tpl_text in ref_tpls:
            self.add_template_field_ui(tpl_text)

    def add_new_template_category(self):
        name, ok = QInputDialog.getText(self, "新增範本類別", "請輸入新類別名稱:")
        if ok and name.strip():
            name = name.strip()
            if name in self.config["templates"]:
                QMessageBox.warning(self, "錯誤", "該類別已存在！")
                return
            self.config["templates"][name] = {"rules": "", "ref_templates": []}
            self.save_config()
            self.refresh_template_dropdowns()
            self.template_select.setCurrentText(name)

    def save_current_template(self):
        name = self.template_select.currentText()
        if not name:
            QMessageBox.warning(self, "錯誤", "請先建立一個類別。")
            return
            
        # 收集當前畫面上所有動態欄位中的文字內容
        saved_ref_templates = []
        for field in self.template_fields:
            saved_ref_templates.append(field["editor"].toPlainText())
            
        self.config["templates"][name] = {
            "rules": self.tpl_rules.toPlainText(),
            "ref_templates": saved_ref_templates
        }
        self.save_config()
        QMessageBox.information(self, "提示", f"「{name}」內含 {len(saved_ref_templates)} 組範本，已全面儲存成功！")
        self.refresh_template_dropdowns()
        self.work_category_combo.setCurrentText(name)

    # --- 3. 設定頁面 ---
    def init_settings_tab(self):
        tab = QWidget()
        layout = QFormLayout()
        
        self.mode_combo = QComboBox()
        self.mode_combo.addItems(["Ollama", "OpenAI"])
        self.mode_combo.setCurrentText(self.config["settings"]["api_mode"])
        self.mode_combo.currentTextChanged.connect(self.on_api_mode_changed)
        
        self.url_input = QLineEdit(self.config["settings"]["api_url"])
        self.key_input = QLineEdit(self.config["settings"]["api_key"])
        self.key_input.setEchoMode(QLineEdit.EchoMode.Password)
        
        self.model_combo = QComboBox()
        self.refresh_models_btn = QPushButton("重新整理模型清單")
        self.refresh_models_btn.clicked.connect(self.fetch_ollama_models)
        
        self.sys_prompt_input = QTextEdit(self.config["settings"]["system_prompt"])
        
        save_btn = QPushButton("儲存設定")
        save_btn.clicked.connect(self.save_settings)
        
        layout.addRow("API 模式:", self.mode_combo)
        layout.addRow("API 位置 (URL):", self.url_input)
        layout.addRow("API Key (自動安全編碼):", self.key_input)
        layout.addRow("選擇模型:", self.model_combo)
        layout.addRow("", self.refresh_models_btn)
        layout.addRow("AI 系統提示詞 (System Prompt):", self.sys_prompt_input)
        layout.addRow("", save_btn)
        
        tab.setLayout(layout)
        self.tabs.addTab(tab, "3. 設定頁面")

    def on_api_mode_changed(self, mode):
        if mode == "OpenAI":
            self.url_input.setText("https://api.openai.com/v1")
            self.refresh_models_btn.setEnabled(False)
            self.model_combo.clear()
            self.model_combo.addItems(["gpt-4o", "gpt-4o-mini", "o1-mini"])
        else:
            self.url_input.setText("http://localhost:11434")
            self.refresh_models_btn.setEnabled(True)
            self.fetch_ollama_models()

    def sync_models_ui(self):
        self.on_api_mode_changed(self.config["settings"]["api_mode"])
        if self.config["settings"]["api_mode"] == "Ollama":
            self.fetch_ollama_models()
        idx = self.model_combo.findText(self.config["settings"]["selected_model"])
        if idx >= 0: self.model_combo.setCurrentIndex(idx)

    def fetch_ollama_models(self):
        if self.mode_combo.currentText() != "Ollama": return
        url = self.url_input.text().strip() + "/api/tags"
        self.model_combo.clear()
        try:
            res = requests.get(url, timeout=3)
            if res.status_code == 200:
                models = [m["name"] for m in res.json().get("models", [])]
                self.model_combo.addItems(models)
                self.update_connection_status("Ollama 連線成功", True)
            else:
                self.update_connection_status("Ollama 伺服器錯誤", False)
        except:
            self.update_connection_status("Ollama 未連線", False)

    def save_settings(self):
        self.config["settings"]["api_mode"] = self.mode_combo.currentText()
        self.config["settings"]["api_url"] = self.url_input.text().strip()
        self.config["settings"]["api_key"] = self.key_input.text().strip()
        self.config["settings"]["selected_model"] = self.model_combo.currentText()
        self.config["settings"]["system_prompt"] = self.sys_prompt_input.toPlainText()
        self.save_config()
        QMessageBox.information(self, "提示", "設定已儲存（金鑰已安全編碼加密）！")
        self.check_ai_connection()

    def update_connection_status(self, text, success):
        self.status_label.setText(text)
        self.status_label.setStyleSheet(f"color: {'green' if success else 'red'}; font-weight: bold;")

    def check_ai_connection(self):
        threading.Thread(target=self._async_check_connection, daemon=True).start()

    def _async_check_connection(self):
        mode = self.config["settings"]["api_mode"]
        url = self.config["settings"]["api_url"]
        if mode == "Ollama":
            try:
                res = requests.get(url + "/api/tags", timeout=2)
                if res.status_code == 200:
                    self.signals.status.emit(f"Ollama 在線 ({self.config['settings']['selected_model']})", True)
                else:
                    self.signals.status.emit("Ollama 回傳錯誤", False)
            except:
                self.signals.status.emit("Ollama 未連線", False)
        else:
            if self.config["settings"]["api_key"]:
                self.signals.status.emit("OpenAI 配置就緒", True)
            else:
                self.signals.status.emit("OpenAI 缺少 金鑰", False)

    # --- AI 串流生成執行緒 (全面改裝為動態 Prompt 串接) ---
    def start_generation_thread(self):
        category = self.work_category_combo.currentText()
        if not category:
            QMessageBox.warning(self, "提示", "請先至範本管理頁面建立類別。")
            return
        if not self.reason_input.toPlainText().strip():
            QMessageBox.warning(self, "提示", "請輸入公告事由。")
            return
            
        if self.config["settings"]["api_mode"] == "Ollama" and not self.config["settings"]["selected_model"]:
            ui_model = self.model_combo.currentText()
            if ui_model: self.config["settings"]["selected_model"] = ui_model
            else:
                QMessageBox.warning(self, "提示", "請先到設定頁面選取 Ollama 模型。")
                return

        self.generate_btn.setEnabled(False)
        self.generate_btn.setText("AI 正在現場撰寫中...")
        self.output_text.clear() 
        
        threading.Thread(target=self.generate_announcement_streaming, daemon=True).start()

    def generate_announcement_streaming(self):
        settings = self.config["settings"]
        category = self.work_category_combo.currentText()
        date_str = self.date_input.date().toString("yyyy-MM-dd")
        reason_str = self.reason_input.toPlainText()
        tpl_data = self.config["templates"].get(category, {})
        
        # 【動態建置範本 Prompt 區塊】
        ref_tpls = tpl_data.get('ref_templates', [])
        tpl_blocks = ""
        if ref_tpls:
            for idx, tpl_text in enumerate(ref_tpls):
                if tpl_text.strip():
                    tpl_blocks += f"--- 參考範本 ({idx + 1}) ---\n{tpl_text}\n\n"
        if not tpl_blocks:
            tpl_blocks = "（無提供特定範本參考，請依標準公文格式自由發揮）\n"

        user_prompt = f"""
【發文類別】: {category}
【發文日期】: {self.date_input.date().toString("yyyy年MM月dd日")}
【此類別相關法規/辦法】:\n{tpl_data.get('rules', '無')}

【公文參考範本群】:
{tpl_blocks}
【當前發文事由實況】:\n{reason_str}

請嚴格參照上述法規與範本格式，為我生成正式的公文公告。
"""
        mode = settings["api_mode"]
        url = settings["api_url"]
        model = settings["selected_model"]
        
        full_reply = ""
        try:
            if mode == "Ollama":
                endpoint = f"{url}/api/chat"
                payload = {
                    "model": model,
                    "messages": [
                        {"role": "system", "content": settings["system_prompt"]},
                        {"role": "user", "content": user_prompt}
                    ],
                    "stream": True 
                }
                res = requests.post(endpoint, json=payload, stream=True, timeout=60)
                if res.status_code == 200:
                    for line in res.iter_lines():
                        if line:
                            chunk = json.loads(line.decode('utf-8'))
                            token = chunk.get("message", {}).get("content", "")
                            full_reply += token
                            self.signals.token.emit(token)
                else:
                    try: err_detail = res.json().get("error", res.text)
                    except: err_detail = res.text
                    self.signals.error.emit(f"錯誤代碼 {res.status_code}\n原因: {err_detail}")
                    return
            else:
                endpoint = f"{url}/chat/completions"
                headers = {
                    "Authorization": f"Bearer {settings['api_key']}",
                    "Content-Type": "application/json"
                }
                payload = {
                    "model": model if model else "gpt-4o-mini",
                    "messages": [
                        {"role": "system", "content": settings["system_prompt"]},
                        {"role": "user", "content": user_prompt}
                    ],
                    "stream": True 
                }
                res = requests.post(endpoint, headers=headers, json=payload, stream=True, timeout=60)
                if res.status_code == 200:
                    for line in res.iter_lines():
                        if line:
                            line_str = line.decode('utf-8').strip()
                            if line_str.startswith("data: "):
                                if line_str == "data: [DONE]": break
                                try:
                                    chunk = json.loads(line_str[6:])
                                    token = chunk['choices'][0]['delta'].get('content', '')
                                    full_reply += token
                                    self.signals.token.emit(token)
                                except: pass
                else:
                    self.signals.error.emit(f"OpenAI 錯誤代碼 {res.status_code}\n{res.text}")
                    return

            history_item = {
                "date": date_str,
                "category": category,
                "reason": reason_str,
                "result": full_reply
            }
            self.signals.finished.emit(full_reply, history_item)

        except Exception as e:
            self.signals.error.emit(f"連線異常失敗:\n{str(e)}")

    def on_token_received(self, token):
        self.output_text.insertPlainText(token)
        self.output_text.ensureCursorVisible()

    def on_generation_finished(self, total_text, history_item):
        self.generate_btn.setEnabled(True)
        self.generate_btn.setText("產生公文/公告")
        self.save_history_item(history_item)

    def on_generation_error(self, error_message):
        self.output_text.setPlainText(error_message)
        self.generate_btn.setEnabled(True)
        self.generate_btn.setText("產生公文/公告")

if __name__ == "__main__":
    app = QApplication(sys.argv)
    window = AnnouncementGenerator()
    window.show()
    sys.exit(app.exec())