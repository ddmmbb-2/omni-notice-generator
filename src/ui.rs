//! AI maintenance: UI owns editable drafts; workers receive immutable snapshots.
//! Never read widgets from a worker or persist a failed/partial generation.
use crate::{api, data::{self, Config, History, Settings, Template}, export};
use chrono::{Local,NaiveDate};
use eframe::egui::{self, Color32, RichText, TextEdit, FontData, FontDefinitions, FontFamily, ScrollArea};
use std::{collections::BTreeMap, path::PathBuf, sync::mpsc, thread};

const ACCENT:Color32=Color32::from_rgb(41,111,104);
const INK:Color32=Color32::from_rgb(27,42,48);
const MUTED:Color32=Color32::from_rgb(96,112,117);
const ERROR:Color32=Color32::from_rgb(170,52,48);
const PAPER:Color32=Color32::from_rgb(247,249,249);
#[derive(PartialEq,Clone,Copy)]
enum Page{Work,Templates,Settings}
enum Event{
    Models(u64,Result<Vec<String>,String>),
    Token(String),
    Done(History),
    Failed(String),
}
pub struct App{
    config:Config,
    settings:Settings,
    templates:BTreeMap<String,Template>,
    history:Vec<History>,
    config_error:Option<String>,
    history_error:Option<String>,
    page:Page,
    category:String,
    template_category:String,
    new_category:String,
    date:NaiveDate,
    reason:String,
    output:String,
    models:Vec<String>,
    model_job:u64,
    model_busy:bool,
    connection:String,
    connected:bool,
    busy:bool,
    error:Option<String>,
    notice:String,
    clear_confirm:bool,
    font_ok:bool,
    tx:mpsc::Sender<Event>,
    rx:mpsc::Receiver<Event>,
}

fn theme(ctx:&egui::Context)->bool{
    let mut style=(*ctx.style()).clone();
    style.visuals=egui::Visuals::light();
    style.visuals.panel_fill=PAPER;
    style.visuals.window_fill=Color32::WHITE;
    style.visuals.extreme_bg_color=Color32::WHITE;
    style.visuals.override_text_color=Some(INK);
    style.visuals.selection.bg_fill=Color32::from_rgb(183,220,214);
    style.visuals.widgets.inactive.bg_fill=Color32::from_rgb(232,239,238);
    style.visuals.widgets.hovered.bg_fill=Color32::from_rgb(211,229,226);
    style.spacing.item_spacing=egui::vec2(10.0,9.0);
    style.spacing.button_padding=egui::vec2(12.0,7.0);
    style.text_styles.insert(egui::TextStyle::Body,egui::FontId::proportional(15.0));
    style.text_styles.insert(egui::TextStyle::Button,egui::FontId::proportional(15.0));
    style.text_styles.insert(egui::TextStyle::Heading,egui::FontId::proportional(23.0));
    ctx.set_style(style);
    // egui's bundled fonts lack CJK. Prefer an installed Traditional Chinese font.
    let win=std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(||PathBuf::from("C:/Windows"));
    let candidates=[win.join("Fonts/msjh.ttc"),win.join("Fonts/msjh.ttf"),
        PathBuf::from("/System/Library/Fonts/PingFang.ttc"),
        PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"),
        PathBuf::from("/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc")];
    for path in candidates{
        if let Ok(bytes)=std::fs::read(path){
            let mut fonts=FontDefinitions::default();
            fonts.font_data.insert("cjk".into(),FontData::from_owned(bytes).into());
            for family in [FontFamily::Proportional,FontFamily::Monospace]{
                fonts.families.entry(family).or_default().push("cjk".into());
            }
            ctx.set_fonts(fonts);return true;
        }
    }
    false
}
fn heading(ui:&mut egui::Ui,title:&str,description:&str){
    ui.heading(title);ui.label(RichText::new(description).color(MUTED));ui.add_space(5.0);
}
fn card(ui:&mut egui::Ui,body:impl FnOnce(&mut egui::Ui)){
    egui::Frame::new().fill(Color32::WHITE).stroke(egui::Stroke::new(1.0,Color32::from_rgb(222,231,231)))
        .corner_radius(12.0).inner_margin(16.0).show(ui,|ui|{
            ui.set_min_width(ui.available_width());body(ui);
        });
}
fn primary(label:&str)->egui::Button<'_>{
    egui::Button::new(RichText::new(label).color(Color32::WHITE).strong()).fill(ACCENT)
}
fn choose(ui:&mut egui::Ui,id:&str,current:&mut String,names:&[String]){
    egui::ComboBox::from_id_salt(id).width(220.0)
        .selected_text(if current.is_empty(){"請選擇類別"}else{current.as_str()})
        .show_ui(ui,|ui|{for name in names{ui.selectable_value(current,name.clone(),name);}});
}
fn send(ctx:&egui::Context,tx:&mpsc::Sender<Event>,event:Event){let _=tx.send(event);ctx.request_repaint();}
impl App{
    pub fn new(cc:&eframe::CreationContext<'_>)->Self{
        let font_ok=theme(&cc.egui_ctx);
        let (config,config_error)=match data::load_config(){Ok(c)=>(c,None),Err(e)=>(Config::default(),Some(e))};
        let (history,history_error)=match data::load_history(){Ok(h)=>(h,None),Err(e)=>(Vec::new(),Some(e))};
        let (tx,rx)=mpsc::channel();
        let category=config.templates.keys().next().cloned().unwrap_or_default();
        let mut app=Self{
            settings:config.settings.clone(),templates:config.templates.clone(),config,history,config_error,history_error,
            page:Page::Work,category:category.clone(),template_category:category,new_category:String::new(),
            date:Local::now().date_naive(),reason:String::new(),output:String::new(),
            models:Vec::new(),model_job:0,model_busy:false,connection:"尚未檢查連線".into(),connected:false,
            busy:false,error:None,notice:String::new(),clear_confirm:false,font_ok,tx,rx,
        };
        if app.config_error.is_none(){app.refresh_models(&cc.egui_ctx);}
        app
    }
    fn fail(&mut self,e:String){self.error=Some(e);self.notice.clear();}
    fn inform(&mut self,s:impl Into<String>){self.notice=s.into();self.error=None;}
    fn commit_config(&mut self,next:Config)->bool{
        if let Some(e)=self.config_error.clone(){self.fail(format!("設定檔已保護，請先修復原檔並重新啟動：{e}"));return false}
        match data::save_config(&next){Ok(())=>{self.config=next;true},Err(e)=>{self.fail(format!("設定儲存失敗：{e}"));false}}
    }
    fn refresh_models(&mut self,ctx:&egui::Context){
        self.model_job+=1;let id=self.model_job;
        self.model_busy=true;self.connected=false;self.connection="正在取得模型清單…".into();
        self.models.clear();
        let s=self.settings.clone();let tx=self.tx.clone();let ctx=ctx.clone();
        thread::spawn(move||send(&ctx,&tx,Event::Models(id,api::models(&s))));
    }
    fn save_settings(&mut self,ctx:&egui::Context){
        let url=match api::base_url(&self.settings.api_url){Ok(u)=>u,Err(e)=>{self.fail(e);return}};
        self.settings.api_url=url;
        self.settings.selected_model=self.settings.selected_model.trim().to_owned();
        self.settings.api_key=self.settings.api_key.trim().to_owned();
        let mut next=self.config.clone();next.settings=self.settings.clone();
        if self.commit_config(next){self.inform("API 設定已儲存");self.refresh_models(ctx);}
    }
    fn start(&mut self,ctx:&egui::Context){
        let Some(t)=self.config.templates.get(&self.category) else{self.fail("請先建立或選擇已儲存的公告類別。".into());return};
        if self.reason.trim().is_empty(){self.fail("請輸入公告事由。".into());return}
        let s=self.config.settings.clone();
        if s.selected_model.trim().is_empty(){self.fail("請先在 API 設定選擇模型並儲存。".into());return}
        if let Err(e)=api::base_url(&s.api_url){self.fail(e);return}
        let mut h=History{date:self.date.format("%Y-%m-%d").to_string(),category:self.category.clone(),reason:self.reason.clone(),result:String::new()};
        let prompt=data::prompt(&h,t);
        self.busy=true;self.output.clear();self.error=None;self.notice="AI 正在撰寫公告…".into();
        let tx=self.tx.clone();let ctx=ctx.clone();
        thread::spawn(move||{
            match api::generate(&s,&prompt,|t|send(&ctx,&tx,Event::Token(t.to_owned()))){
                Ok(result)=>{h.result=result;send(&ctx,&tx,Event::Done(h));}
                Err(e)=>send(&ctx,&tx,Event::Failed(e)),
            }
        });
    }
    fn events(&mut self){
        while let Ok(event)=self.rx.try_recv(){
            match event{
                Event::Models(id,result) if id==self.model_job=>{
                    self.model_busy=false;
                    match result{
                        Ok(models)=>{
                            self.connected=true;self.connection=format!("API 已連線 · {} 個模型",models.len());
                            if self.settings.selected_model.is_empty(){
                                if let Some(m)=models.first(){
                                    self.settings.selected_model=m.clone();
                                    // Initial auto-selection is usable immediately only for the saved endpoint.
                                    if self.config.settings.selected_model.is_empty()
                                        && self.config.settings.api_url==self.settings.api_url
                                        && self.config.settings.api_key==self.settings.api_key{
                                        self.config.settings.selected_model=m.clone();
                                    }
                                }
                            }
                            self.models=models;
                        }
                        Err(e)=>{self.connected=false;self.connection=format!("模型清單取得失敗：{e}");}
                    }
                }
                Event::Models(..)=>{}
                Event::Token(t)=>self.output.push_str(&t),
                Event::Done(h)=>{
                    self.busy=false;self.output=h.result.clone();
                    if let Some(e)=self.history_error.clone(){self.fail(format!("公告已完成，但原歷史檔無法讀取，未覆寫：{e}"));continue}
                    let mut next=self.history.clone();next.insert(0,h);next.truncate(50);
                    match data::save_history(&next){Ok(())=>{self.history=next;self.inform("公告完成 · 已加入歷史紀錄");},Err(e)=>self.fail(format!("公告已完成，但歷史儲存失敗：{e}"))}
                }
                Event::Failed(e)=>{self.busy=false;self.fail(e);}
            }
        }
    }
    fn restore(&mut self,h:History){
        self.category=h.category;
        if let Ok(d)=NaiveDate::parse_from_str(&h.date,"%Y-%m-%d"){self.date=d;}
        self.reason=h.reason;self.output=h.result;self.inform("已還原歷史公告");
    }
    fn export(&mut self){
        if self.output.trim().is_empty(){return}
        if let Some(mut p)=rfd::FileDialog::new().add_filter("Word 文件",&["docx"])
            .set_file_name("公告.docx").save_file(){
            if p.extension().and_then(|e|e.to_str()).map(|e|!e.eq_ignore_ascii_case("docx")).unwrap_or(true){p.set_extension("docx");}
            match export::save(&p,self.output.trim()){Ok(())=>self.inform(format!("Word 已匯出：{}",p.display())),Err(e)=>self.fail(format!("Word 匯出失敗：{e}"))}
        }
    }
    fn history_panel(&mut self,ctx:&egui::Context){
        egui::SidePanel::right("history").default_width(265.0).min_width(200.0).resizable(true).show(ctx,|ui|{
            ui.add_space(12.0);ui.heading("歷史紀錄");
            ui.label(RichText::new(format!("最近 {} 筆 · 雙擊還原",self.history.len())).color(MUTED));
            ui.separator();
            if self.history.is_empty(){ui.label("尚無歷史公告");}
            let mut selected=None;
            ui.add_enabled_ui(!self.busy,|ui|{
                ScrollArea::vertical().id_salt("history_scroll").max_height((ui.available_height()-48.0).max(80.0)).show(ui,|ui|{
                    for (i,h) in self.history.iter().enumerate(){
                        let short:String=h.reason.chars().take(44).collect();
                        let text=format!("{}  ·  {}\n{}",h.date,h.category,short);
                        if ui.selectable_label(false,text).on_hover_text("雙擊還原公告").double_clicked(){selected=Some(i);}
                        ui.separator();
                    }
                });
                if ui.add_enabled(!self.history.is_empty()&&self.history_error.is_none(),egui::Button::new("清除所有歷史紀錄")).clicked(){self.clear_confirm=true;}
            });
            if let Some(i)=selected{self.restore(self.history[i].clone());}
        });
    }
    fn work(&mut self,ui:&mut egui::Ui,ctx:&egui::Context){
        heading(ui,"公告工作區","輸入事由，讓 AI 依照你的規定與範本撰寫正式公告。");
        let names:Vec<_>=self.config.templates.keys().cloned().collect();
        card(ui,|ui|{
            ui.add_enabled_ui(!self.busy,|ui|{
                ui.horizontal_wrapped(|ui|{
                    ui.label("公告類別");choose(ui,"work_category",&mut self.category,&names);
                    ui.label("發文日期");ui.add(egui_extras::DatePickerButton::new(&mut self.date));
                });
                ui.label(RichText::new("公告事由").strong());
                ui.add(TextEdit::multiline(&mut self.reason).desired_width(f32::INFINITY).desired_rows(5).hint_text("請描述人事時地物、發文目的與其他必要資訊…"));
            });
            ui.horizontal_wrapped(|ui|{
                if ui.add_enabled(!self.busy,primary(if self.busy{"正在撰寫…"}else{"產生公文／公告"})).clicked(){self.start(ctx);}
                if self.busy{ui.spinner();}
                if names.is_empty(){if ui.link("先建立範本類別").clicked(){self.page=Page::Templates;}}
                else{ui.label(RichText::new(format!("模型：{}",if self.config.settings.selected_model.is_empty(){"未選擇"}else{&self.config.settings.selected_model})).color(MUTED));}
            });
        });
        ui.add_space(5.0);
        card(ui,|ui|{
            ui.horizontal_wrapped(|ui|{
                ui.heading("公告內容");
                if ui.add_enabled(!self.busy&&!self.output.is_empty(),egui::Button::new("複製")).clicked(){ui.ctx().copy_text(self.output.clone());self.inform("已複製公告");}
                if ui.add_enabled(!self.busy&&!self.output.trim().is_empty(),egui::Button::new("匯出 Word")).clicked(){self.export();}
            });
            let height=(ui.available_height()-22.0).max(180.0);
            ScrollArea::vertical().id_salt("output_scroll").stick_to_bottom(self.busy).max_height(height).show(ui,|ui|{
                ui.add_enabled(!self.busy,TextEdit::multiline(&mut self.output).desired_width(f32::INFINITY)
                    .desired_rows((height/21.0).max(8.0) as usize).hint_text("生成的公告會在此即時顯示，可直接編輯。"));
            });
        });
    }
    fn template_page(&mut self,ui:&mut egui::Ui){
        heading(ui,"範本管理","每個公告類別可保留專屬規定，以及不限數量的參考公告。");
        let names:Vec<_>=self.templates.keys().cloned().collect();
        card(ui,|ui|{
            ui.horizontal_wrapped(|ui|{
                ui.label("範本類別");choose(ui,"template_category",&mut self.template_category,&names);
                ui.add(TextEdit::singleline(&mut self.new_category).desired_width(145.0).hint_text("新類別名稱"));
                if ui.button("＋ 新增類別").clicked(){
                    let name=self.new_category.trim().to_owned();
                    if name.is_empty(){self.fail("請輸入類別名稱".into());}
                    else if self.templates.contains_key(&name){self.fail("此類別已存在".into());}
                    else{
                        let mut next=self.config.clone();next.templates.insert(name.clone(),Template::default());
                        if self.commit_config(next){self.templates.insert(name.clone(),Template::default());self.template_category=name.clone();if self.category.is_empty(){self.category=name;}self.new_category.clear();self.inform("已新增類別");}
                    }
                }
            });
        });
        let name=self.template_category.clone();
        let mut save=false;
        if let Some(t)=self.templates.get_mut(&name){
            ui.horizontal(|ui|{
                if ui.add(primary("儲存此類別範本")).clicked(){save=true;}
                ui.label(RichText::new("切換類別不會丟失本次未儲存的草稿").color(MUTED));
            });
            ScrollArea::vertical().id_salt("templates_scroll").show(ui,|ui|{
                card(ui,|ui|{
                    ui.label(RichText::new("相關規定／辦法").strong());
                    ui.add(TextEdit::multiline(&mut t.rules).desired_width(f32::INFINITY).desired_rows(5).hint_text("貼上適用規定或撰寫原則"));
                });
                ui.horizontal(|ui|{
                    ui.heading(format!("參考範本（{}）",t.ref_templates.len()));
                    if ui.button("＋ 新增一組範本").clicked(){t.ref_templates.push(String::new());}
                });
                let mut remove=None;
                for (i,reference) in t.ref_templates.iter_mut().enumerate(){
                    ui.push_id(i,|ui|card(ui,|ui|{
                        ui.horizontal(|ui|{
                            ui.label(RichText::new(format!("範本 {:02}",i+1)).strong());
                            if ui.button("刪除此範本").clicked(){remove=Some(i);}
                        });
                        ui.add(TextEdit::multiline(reference).desired_width(f32::INFINITY).desired_rows(6).hint_text("貼上完整的公文或公告範本"));
                    }));
                }
                if let Some(i)=remove{t.ref_templates.remove(i);}
            });
        }else{ui.label("請先新增一個公告類別。");}
        if save{
            if let Some(t)=self.templates.get(&name).cloned(){
                let mut next=self.config.clone();next.templates.insert(name.clone(),t);
                if self.commit_config(next){self.category=name;self.inform("此類別的規定及範本已儲存");}
            }
        }
    }
    fn settings_page(&mut self,ui:&mut egui::Ui,ctx:&egui::Context){
        heading(ui,"API 設定","所有模型服務使用 OpenAI 相容 API，不需要切換供應商模式。");
        ScrollArea::vertical().id_salt("settings_scroll").show(ui,|ui|{
            card(ui,|ui|{
                ui.label(RichText::new("API Base URL").strong());
                let changed_url=ui.add(TextEdit::singleline(&mut self.settings.api_url).desired_width(f32::INFINITY).hint_text("http://localhost:11434/v1")).changed();
                ui.label(RichText::new("Ollama / LM Studio / llama.cpp / OpenAI 等相容服務").color(MUTED));
                ui.label(RichText::new("API Key（本機服務可留空）").strong());
                let changed_key=ui.add(TextEdit::singleline(&mut self.settings.api_key).password(true).desired_width(f32::INFINITY)).changed();
                if changed_url||changed_key{
                    self.model_job+=1;self.model_busy=false;self.models.clear();self.connected=false;self.connection="設定已變更，請重新取得模型".into();
                }
                ui.horizontal_wrapped(|ui|{
                    if ui.add_enabled(!self.model_busy,egui::Button::new("自動取得模型／測試連線")).clicked(){self.refresh_models(ctx);}
                    if self.model_busy{ui.spinner();}
                });
                ui.label(RichText::new(&self.connection).color(if self.connected{ACCENT}else{MUTED}));
                ui.label(RichText::new("模型名稱").strong());
                ui.horizontal_wrapped(|ui|{
                    ui.add(TextEdit::singleline(&mut self.settings.selected_model).desired_width(300.0).hint_text("可手動輸入模型 ID"));
                    egui::ComboBox::from_id_salt("model_list").selected_text("從模型清單選擇").width(180.0).show_ui(ui,|ui|{
                        for m in &self.models{ui.selectable_value(&mut self.settings.selected_model,m.clone(),m);}
                    });
                });
                ui.label(RichText::new("金鑰沿用舊版 Base64 格式，並非加密。遠端服務請使用 HTTPS。").color(MUTED));
            });
            card(ui,|ui|{
                ui.heading("系統提示詞");
                ui.add(TextEdit::multiline(&mut self.settings.system_prompt).desired_width(f32::INFINITY).desired_rows(7));
                if ui.add(primary("儲存 API 設定")).clicked(){self.save_settings(ctx);}
            });
        });
    }
}
impl eframe::App for App{
    fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){
        self.events();
        egui::TopBottomPanel::top("header").show(ctx,|ui|{
            ui.add_space(7.0);
            ui.horizontal_wrapped(|ui|{
                ui.label(RichText::new("OmniNotice").size(23.0).strong().color(ACCENT));
                ui.label(RichText::new("公告產生器").color(MUTED));
                ui.separator();
                for (p,label) in [(Page::Work,"工作區"),(Page::Templates,"範本管理"),(Page::Settings,"API 設定")]{
                    ui.selectable_value(&mut self.page,p,label);
                }
            });
            ui.add_space(5.0);
        });
        egui::TopBottomPanel::bottom("status").show(ctx,|ui|{
            if !self.font_ok{ui.label("CJK font not found. Install Noto Sans CJK or Microsoft JhengHei.");}
            if let Some(e)=&self.config_error{ui.colored_label(ERROR,format!("設定檔保護：{e}"));}
            if let Some(e)=&self.history_error{ui.colored_label(ERROR,format!("歷史檔保護：{e}"));}
            if let Some(e)=&self.error{ui.colored_label(ERROR,e);}
            else if !self.notice.is_empty(){ui.label(RichText::new(&self.notice).color(ACCENT));}
            ui.horizontal_wrapped(|ui|{
                // Model check reflects the current settings draft; generation uses saved settings.
                ui.label(RichText::new(if self.connected{"● API 已連線"}else{"○ API 狀態"}).color(if self.connected{ACCENT}else{MUTED}));
                if !self.connected{ui.label(RichText::new(&self.connection).color(MUTED));}
                ui.label(RichText::new("· 公告與範本儲存在本機").color(MUTED));
            });
        });
        if self.page==Page::Work{self.history_panel(ctx);}
        egui::CentralPanel::default().show(ctx,|ui|{
            ui.add_space(8.0);
            match self.page{Page::Work=>self.work(ui,ctx),Page::Templates=>self.template_page(ui),Page::Settings=>self.settings_page(ui,ctx)}
        });
        if self.clear_confirm{
            let mut confirmed=false;let mut canceled=false;
            egui::Window::new("清除歷史紀錄").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER,[0.0,0.0]).show(ctx,|ui|{
                ui.label("確定清除所有歷史公告？此操作無法復原。");
                ui.horizontal(|ui|{if ui.button("取消").clicked(){canceled=true;}if ui.button("確認清除").clicked(){confirmed=true;}});
            });
            if canceled{self.clear_confirm=false;}
            if confirmed{
                self.clear_confirm=false;
                if self.busy{self.fail("生成期間無法清除歷史".into());}
                else if self.history_error.is_none(){match data::save_history(&[]){Ok(())=>{self.history.clear();self.inform("歷史紀錄已清除");},Err(e)=>self.fail(e)}}
            }
        }
    }
}
