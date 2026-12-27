//! 右边的工作区：论文、笔记、图片和放大的卡片，像浏览器那样一页一页开着。
use crate::{past::Past, cards, chat::{Page, Part, part_texts, parts}, pdf::{Pdf, Picked}, rich::{Grab, Rich, frame}, store::{FileInfo, picture}, theme::theme, ui::{self, Icon, icon}};
use gpui::{prelude::*, *};
use std::sync::Arc;

pub enum Kind { Past(Past), Book(AnyView, Icon, Option<ListState>), Card(cards::View), Pdf(Entity<Pdf>), Doc(Vec<Part>, ListState), Raw(Vec<Entity<Rich>>, ListState), Pic(Arc<Image>), Wait, Bad(String) }
pub struct Tab { pub key: String, pub name: String, pub kind: Kind, pub file: Option<FileInfo> }
pub struct Work { pub tabs: Vec<Tab>, pub at: usize, pub hidden: bool, pub side: bool, pub split: f32, pub dragging: bool, strip: ScrollHandle, pub cover: bool, pub edge: f32, lit: Vec<Entity<Rich>> }
impl Default for Work { fn default() -> Self { Work { tabs: vec![], at: 0, hidden: false, side: true, split: 0.54, dragging: false, strip: ScrollHandle::new(), cover: false, edge: 0., lit: vec![] } } }
impl Work {
    pub fn open(&self) -> bool { !self.hidden && !self.tabs.is_empty() }
    pub fn has(&self, key: &str) -> bool { self.tabs.iter().any(|t| t.key == key) }
    pub fn renew(&mut self, key: &str, v: &cards::View, cx: &mut App) { if let Some(t) = self.tabs.iter_mut().find(|t| t.key == key) { v.big(true, cx); t.kind = Kind::Card(v.clone()) } }
    pub fn put(&mut self, t: Tab) { self.tabs.push(t); self.at = self.tabs.len() - 1; self.hidden = false; self.strip.scroll_to_item(self.at) }
    pub fn go(&mut self, key: &str) -> bool { if let Some(k) = self.tabs.iter().position(|t| t.key == key) { self.at = k; self.hidden = false; self.strip.scroll_to_item(k); true } else { false } }
}
/// 能在右边看的；其他的交给电脑上的软件
#[derive(Clone, Copy, PartialEq, Debug)]
enum Way { Pdf, Doc, Raw, Pic }
fn way(name: &str) -> Option<Way> {
    Some(match name.rsplit_once('.')?.1.to_lowercase().as_str() {
        "pdf" => Way::Pdf, "md" | "markdown" => Way::Doc, "png" | "jpg" | "jpeg" | "gif" | "webp" => Way::Pic,
        "txt" | "log" | "csv" | "tsv" | "json" | "py" | "rs" | "js" | "ts" | "c" | "h" | "cpp" | "java" | "kt" | "swift" | "sh" | "tex" | "bib" | "yaml" | "yml" | "toml" | "xml" | "html" | "css" | "sql" | "r" | "m" => Way::Raw, _ => return None,
    })
}
impl Page {
    pub fn show_card(&mut self, key: &str, name: &str, v: &cards::View, cx: &mut Context<Self>) {
        if !self.work.go(key) { v.big(true, cx); self.work.put(Tab { key: key.into(), name: name.into(), kind: Kind::Card(v.clone()), file: None }) }
        cx.notify()
    }
    /// 只读定位到被引用的问答，原文不生成可执行卡片。
    pub fn show_peer(&mut self, id: &str, cx: &mut Context<Self>) {
        let key = format!("peer:{id}");
        if self.work.go(&key) { return cx.notify(); }
        self.work.put(Tab { key:key.clone(), name:format!("和 {} 的对话",self.owner.other().name()), kind:Kind::Wait, file:None });
        cx.notify();
        let ask = self.store.read(cx).get(format!("/v1/peer?ref={id}"));
        cx.spawn(async move |me, cx| {
            let got = ask.await;
            me.update(cx, |p, cx| {
                let Some(tab) = p.work.tabs.iter_mut().find(|tab| tab.key == key) else { return; };
                tab.kind = match got {
                    Err(e) => Kind::Bad(e.text),
                    Ok(v) => {
                        let mut blocks = vec![];
                        for x in v["items"].as_array().into_iter().flatten() {
                            let (d,m) = crate::day::local(x["at"].as_f64().unwrap_or_default());
                            let header = format!("{}  {:02}:{:02}   ·   你", crate::day::day_text(d), m/60, m%60);
                            blocks.push(cx.new(|cx| Rich::new(&header, 14., false, cx).bold()));
                            blocks.extend(chunks(&crate::store::s(&x["question"])).into_iter().map(|s| cx.new(|cx| Rich::new(&s,15.,false,cx))));
                            blocks.push(cx.new(|cx| Rich::new(p.owner.other().name(), 14., false, cx).bold()));
                            blocks.extend(chunks(&crate::store::s(&x["answer"])).into_iter().map(|s| cx.new(|cx| Rich::new(&s,15.,false,cx))));
                        }
                        let n = blocks.len();
                        Kind::Raw(blocks, ListState::new(n, ListAlignment::Top, px(500.)))
                    }
                };
                cx.notify()
            }).ok();
        }).detach();
    }
    pub fn show_file(&mut self, f: &FileInfo, cx: &mut Context<Self>) {
        let Some(way) = way(&f.name).filter(|w| *w == Way::Pdf || f.size.is_some_and(|n| n < if *w == Way::Pic { 60 << 20 } else { 3 << 20 })) else { return self.store.update(cx, |s, cx| s.open_file(f, cx)) };
        let key = format!("{}|{}", f.path, f.mtime);
        if self.work.go(&key) { return cx.notify(); }
        self.work.put(Tab { key: key.clone(), name: f.name.clone(), kind: Kind::Wait, file: Some(f.clone()) }); cx.notify();
        let (me, path) = (cx.weak_entity(), f.path.clone());
        self.store.update(cx, |s, cx| s.fetch(f, cx, move |_, r, cx| {
            // 等这一轮更新完再动页面，免得两边互相等
            cx.spawn(async move |_, cx| {
                let got = match r { Err(e) => Err(e), Ok(p) if way == Way::Pdf => Ok((p, vec![])), Ok(p) => cx.background_executor().spawn(async move { std::fs::read(&p).map(|b| (p, b)).map_err(|_| "读不出这个文件".to_string()) }).await };
                me.update(cx, |page: &mut Page, cx| {
                    let kind = match got {
                        Err(e) => Kind::Bad(e),
                        Ok((p, b)) => match way {
                            Way::Pdf => { let p = cx.new(|cx| Pdf::new(p, cx)); cx.observe(&p, |_, _, cx| cx.notify()).detach();
                                let path = path.clone();
                                cx.subscribe(&p, move |page, _, e: &Picked, cx| if e.blank { page.store.update(cx, |s, cx| s.tell("这一页是图片，里面的字选不了", cx)) } else { let (a, b) = e.pages; page.picked(&e.text, if a == b { format!(" {path} 第 {a} 页") } else { format!(" {path} 第 {a} 到 {b} 页") }, e.at, cx) }).detach();
                                Kind::Pdf(p) } // 底下的页码跟着翻页走
                            Way::Pic => picture(b).map_or(Kind::Bad("这张图打不开".into()), |i| Kind::Pic(Arc::new(i))),
                            Way::Doc => { let l = parts(page.owner, &String::from_utf8_lossy(&b).replace("\r\n", "\n"), &Some(format!("file:{key}")), i64::MAX, vec![], cx); let n = l.len(); Kind::Doc(l, ListState::new(n, ListAlignment::Top, px(500.))) }
                            Way::Raw => { let l: Vec<_> = chunks(&String::from_utf8_lossy(&b)).into_iter().map(|c| cx.new(|cx| Rich::new(&c, 13., false, cx).mono())).collect(); let n = l.len(); Kind::Raw(l, ListState::new(n, ListAlignment::Top, px(500.))) }
                        },
                    };
                    if let Some(t) = page.work.tabs.iter_mut().find(|t| t.key == key) { t.kind = kind; cx.notify() }
                }).ok();
            }).detach();
        }));
    }
    pub fn close_tab(&mut self, k: usize, cx: &mut Context<Self>) {
        if k >= self.work.tabs.len() { return; }
        self.tray.pick = None; self.unlight(cx);
        let t = self.work.tabs.remove(k);
        if let Kind::Card(v) = &t.kind { v.big(false, cx) }
        if self.work.at > k || self.work.at >= self.work.tabs.len() { self.work.at = self.work.at.saturating_sub(1) }
        cx.notify()
    }
    fn lines(&self) -> Vec<(&'static str, Entity<Rich>)> { match self.work.tabs.get(self.work.at).map(|t| &t.kind) { Some(Kind::Doc(l, _)) => l.iter().flat_map(part_texts).collect(), Some(Kind::Past(p)) => p.texts(), Some(Kind::Raw(l, _)) => l.iter().map(|r| ("\n", r.clone())).collect(), _ => vec![] } }
    pub fn unlight(&mut self, cx: &mut App) { for r in self.work.lit.drain(..) { r.update(cx, |r, cx| { r.lit = false; r.sel = (0, 0); cx.notify() }) } }
    fn lit_text(&self, cx: &App) -> String { let mut s = String::new(); for (gap, r) in self.lines() { let r = r.read(cx); if r.lit { if !s.is_empty() { s += gap } s += r.picked() } } s }
    pub fn copy_lit(&self, cx: &mut Context<Self>) { let s = self.lit_text(cx); if !s.is_empty() { cx.write_to_clipboard(ClipboardItem::new_string(s)) } }
    /// 在右边选字：拖出一段时把选择接到别的段落；last 是松开了
    pub fn stretch(&mut self, window: &Window, at: Point<Pixels>, last: bool, cx: &mut Context<Self>) {
        let Some((id, source)) = cx.try_global::<Grab>().and_then(|g| g.0.as_ref()) else { return };
        if *id != window.window_handle().window_id() { return }
        let Some(a) = source.upgrade() else { return };
        let (picking, left) = { let r = a.read(cx); (r.picking, f32::from(r.bounds.left())) };
        if last { cx.set_global(Grab(None)) } else if !picking { return; }
        if left < self.work.edge || !self.work.open() {
            if last && self.list_contains(&a,cx) {
                let text=a.read(cx).picked().to_owned();
                self.picked(&text,"本段对话".into(),at,cx);
            }
            return;
        }
        let l = self.lines();
        let from = l.iter().position(|x| x.1 == a);
        if let Some(i) = from && !last {
            let far = |r: &Rich| { let b = r.bounds; let gap = |lo: Pixels, hi: Pixels, v: Pixels| f32::from((lo - v).max(v - hi).max(px(0.))); gap(b.top(), b.bottom(), at.y) * 1000. + gap(b.left(), b.right(), at.x) };
            // 只看现在画出来的，别的位置是旧的
            let to = l.iter().enumerate().filter(|(_, x)| x.1.read(cx).seen + 1 >= frame()).min_by(|x, y| far(x.1.1.read(cx)).total_cmp(&far(y.1.1.read(cx)))).map_or(i, |x| x.0);
            let (lo, hi) = (i.min(to), i.max(to));
            let old = std::mem::take(&mut self.work.lit);
            for r in &old { if !l[lo..=hi].iter().any(|x| x.1 == *r) || lo == hi { let me = *r == a; r.update(cx, |r, cx| { r.lit = false; if !me { r.sel = (0, 0) } cx.notify() }) } }
            if lo < hi { for (k, (_, r)) in l.iter().enumerate().take(hi + 1).skip(lo) {
                r.update(cx, |r, cx| { let n = r.len(); r.lit = true; r.sel = if k == i { (r.sel.0, if to > i { n } else { 0 }) } else if k == to { let j = r.index(at); if to > i { (0, j) } else { (j, n) } } else { (0, n) }; cx.notify() });
                self.work.lit.push(r.clone());
            } }
        }
        if last {
            let text = if self.work.lit.is_empty() { a.read(cx).picked().to_string() } else { self.lit_text(cx) };
            let Some(x) = self.work.tabs.get(self.work.at) else { return };
            let from = if matches!(x.kind, Kind::Past(_)) { format!("以前聊过的（{}）", x.name) } else { x.file.as_ref().map_or_else(|| format!("卡片“{}”", x.name), |f| format!(" {} ", f.path)) };
            self.picked(&text, from, at, cx)
        }
    }
    /// 鼠标在哪边不好猜：右边开着能翻页的东西就翻右边
    pub fn read_answer(&mut self, row:&str, text:&str, cx:&mut Context<Self>) {
        let Some((conv,id))=row.rsplit_once(':') else {return};
        let Ok(id)=id.parse::<i64>() else {return};
        let key=format!("{row}:reading");
        self.tray.pick=None;
        self.unlight(cx);
        if !self.work.go(&key) {
            let parts=self.reading_parts(row,text,conv,id,cx);
            let list=ListState::new(parts.len(),ListAlignment::Top,px(450.));
            let title=parts.iter().find(|p|p.b.kind=="h").map(|p|p.b.text.chars().take(18).collect()).unwrap_or_else(||"专注阅读".to_string());
            self.work.put(Tab{key,name:title,file:None,kind:Kind::Doc(parts,list)});
            self.read_style(0,false,cx);
        }
        cx.notify()
    }
    fn read_style(&mut self, step:i32, toggle:bool, cx:&mut Context<Self>) {
        let s=self.store.read(cx);
        let size=(s.kept("ui:font").and_then(|s|s.parse::<i32>().ok()).unwrap_or(18)+step).clamp(14,28);
        let loose=(s.kept("ui:loose")!=Some("0")) ^ toggle;
        if step!=0 || toggle {
            self.store.update(cx,|s,cx|{
                s.keep("ui:font",Some(size.to_string()),cx);
                s.keep("ui:loose",Some(if loose {"1"} else {"0"}.into()),cx)
            })
        }
        for tab in &self.work.tabs {
            if !tab.key.ends_with(":reading") {continue}
            if let Kind::Doc(l,list)=&tab.kind {
                let at=list.logical_scroll_top();
                for part in l {
                    for (_,r) in part_texts(part) {
                        r.update(cx,|r,cx|{
                            r.zoom=size as f32/15.*if part.b.kind=="math" {1.15} else {1.};
                            r.spacing=if loose {1.13} else {0.93};
                            cx.notify()
                        })
                    }
                }
                list.reset(l.len());
                list.scroll_to(at);
            }
        }
        cx.notify()
    }
    fn reading_toolbar(&self,x:&Tab,cx:&Context<Self>)->Option<Div>{
        if !x.key.ends_with(":reading") {return None}
        let Kind::Doc(parts,list)=&x.kind else {return None};
        let t=theme(cx);
        let s=self.store.read(cx);
        let mut nav=div().id("index").overflow_x_scroll().flex().items_center();
        let mut n=0;
        for (k,part) in parts.iter().enumerate() {
            let label=match part.b.kind {
                "h"=>part.b.text.chars().take(14).collect::<String>(),
                "math"=>"公式".into(),"code"=>"代码".into(),"学习"=>part.b.text.clone(),
                "li" if part.b.mark.starts_with(|c:char|c.is_ascii_digit())=>part.b.mark.clone(),
                _=>continue
            };
            n+=1;
            let target=list.clone();
            nav=nav.child(ui::word(("jump",k),format!("{n}  {label}"),t.soft).text_size(px(13.)).on_click(cx.listener(move|_,_,_,cx|{
                target.scroll_to(ListOffset{item_ix:k,offset_in_item:px(0.)});cx.notify();
            })))
        }
        let bar=div().flex().flex_wrap().items_center().gap(px(6.))
            .child(ui::word("smaller","A−",t.accent).on_click(cx.listener(|p,_,_,cx|p.read_style(-2,false,cx))))
            .child(format!("{} 号",s.kept("ui:font").unwrap_or("18")))
            .child(ui::word("larger","A＋",t.accent).on_click(cx.listener(|p,_,_,cx|p.read_style(2,false,cx))))
            .child(ui::word("spacing",if s.kept("ui:loose")==Some("0") {"行距 · 标准"}else{"行距 · 宽松"},t.accent)
                .on_click(cx.listener(|p,_,_,cx|p.read_style(0,true,cx))));
        Some(div().flex_none().px(px(14.)).py(px(6.)).text_size(px(13.)).text_color(t.soft).border_b_1().border_color(t.line)
             .child(bar).when(n>0,|d|d.child(nav)))
    }
    pub fn turn_work(&mut self, k: f32, cx: &mut Context<Self>) -> bool {
        if !self.work.open() { return false; }
        match &self.work.tabs[self.work.at].kind {
            Kind::Pdf(p) => p.update(cx, |p, cx| p.turn(k, cx)),
            Kind::Past(Past { list: l, .. }) | Kind::Book(_, _, Some(l)) | Kind::Doc(_, l) | Kind::Raw(_, l) => l.scroll_by(l.viewport_bounds().size.height * k),
            _ => return false,
        }
        true
    }
    pub fn work_pane(&mut self, wide: f32, cover: bool, corner: bool, cx: &mut Context<Self>) -> AnyElement {
        let t = theme(cx);
        let at = self.work.at.min(self.work.tabs.len() - 1);
        let tabs = self.work.tabs.iter().enumerate().map(|(k, x)| {
            let on = k == at;
            let i = match (&x.kind, &x.file) { (Kind::Pic(_), _) => Icon::Pic, (Kind::Book(_, i, _), _) => *i, (Kind::Past(_), _) => if x.key == "day" { Icon::Cal } else { Icon::Star }, (_, Some(_)) => Icon::Page, _ => Icon::Side };
            div().id(k).role(Role::Tab).aria_label(x.name.clone()).aria_selected(on).flex_shrink(1.).min_w(px((crate::md::wide(&x.name) * 13.5 + 70.).min(132.))).max_w(px(210.)).h(px(34.)).pl(px(10.)).pr(px(4.)).rounded(px(10.)).flex().items_center().gap(px(7.)).cursor_pointer().text_size(px(13.5)).map(|d| if on { d.bg(t.tint()).text_color(t.text) } else { d.text_color(t.soft).hover(move |s| s.bg(t.accent.opacity(0.06))) })
                .on_click(cx.listener(move |p, _, _, cx| { p.work.at = k; cx.notify() }))
                .child(icon(i, 15., if on { t.accent } else { t.soft })).child(div().flex_1().min_w_0().truncate().child(x.name.clone()))
                .child(div().id("x").role(Role::Button).aria_label(format!("关掉{}", x.name)).flex_none().size(px(22.)).rounded(px(6.)).flex().items_center().justify_center().hover(move |s| s.bg(t.accent.opacity(0.14))).on_click(cx.listener(move |p, _, _, cx| { cx.stop_propagation(); p.close_tab(k, cx) })).child(icon(Icon::Close, 11., t.soft)))
        }).collect::<Vec<_>>();
        let x = &self.work.tabs[at];
        let quiet = |s: String| div().size_full().flex().items_center().justify_center().text_color(t.soft).child(s).into_any_element();
        let body = match &x.kind {
            Kind::Past(p) => self.past_body(p, cx), Kind::Book(v, ..) => v.clone().into_any_element(),
            Kind::Card(v) => div().id("card").size_full().overflow_y_scroll().child(div().px(px(24.)).py(px(20.)).flex().justify_center().child(div().w_full().max_w(px(860.)).child(v.any()))).into_any_element(),
            Kind::Pdf(p) => p.clone().into_any_element(),
            Kind::Pic(i) => div().size_full().p(px(20.)).child(img(i.clone()).size_full().object_fit(ObjectFit::Contain)).into_any_element(),
            Kind::Doc(_, l) => list(l.clone(), cx.processor(|p, k, _, cx| p.doc_row(k, cx))).size_full().into_any_element(),
            Kind::Raw(_, l) => list(l.clone(), cx.processor(|p, k, _, cx| p.doc_row(k, cx))).size_full().into_any_element(),
            Kind::Wait => quiet("正在取…".into()),
            Kind::Bad(e) => quiet(e.clone()),
        };
        // 底下一行：PDF 的页码和大小，文件能换别的软件打开
        let pdf = if let Kind::Pdf(p) = &x.kind { Some(p.clone()) } else { None };
        let foot = x.file.clone().map(|f| div().flex_none().h(px(44.)).pl(px(18.)).pr(px(12.)).border_t_1().border_color(t.line).flex().items_center().gap(px(4.)).text_size(px(13.)).text_color(t.soft)
            .child(div().flex_1().min_w_0().truncate().child(pdf.as_ref().map_or(String::new(), |p| p.read(cx).place())))
            .when_some(pdf, |d, p| { let q = p.clone(); d.child(ui::round("less", "缩小", Icon::Less, cx).on_click(move |_, _, cx| p.update(cx, |p, cx| p.bigger(0.8, cx)))).child(ui::round("more", "放大", Icon::Plus, cx).on_click(move |_, _, cx| q.update(cx, |p, cx| p.bigger(1.25, cx)))) })
            .child(ui::word("out", "用其他软件打开", t.accent).on_click(cx.listener(move |p, _, _, cx| p.store.update(cx, |s, cx| s.open_file(&f, cx))))));
        // 换了会话，右边的卡片还留着：说清楚它是哪来的，也能回去
        let now = self.store.read(cx).conv.clone().unwrap_or_default();
        let foot = if let Kind::Past(p) = &x.kind { self.past_foot(p, cx) } else if let Kind::Book(..) = &x.kind { None } else { foot.or_else(|| x.key.split(':').next().filter(|c| !c.is_empty() && **c != now).map(|c| { let c = c.to_string(); div().flex_none().h(px(44.)).pl(px(18.)).pr(px(12.)).border_t_1().border_color(t.line).flex().items_center().text_size(px(13.)).text_color(t.soft)
            .child(div().flex_1().min_w_0().truncate().child("这张卡来自另一段会话"))
            .child(ui::word("back", "回到那一段", t.accent).on_click(cx.listener(move |p, _, _, cx| p.store.update(cx, |s, cx| s.open(Some(c.clone()), cx))))) })) };
        div().relative().flex_none().w(px(wide)).h_full().bg(t.back).when(!cover, |d| d.border_l_1().border_color(t.line)).flex().flex_col()
            .child(div().flex_none().h(px(60.)).pl(px(if corner { 94. } else { 14. })).pr(px(10.)).flex().items_center().gap(px(6.)).border_b_1().border_color(t.line)
                .when(cover, |d| d.child(ui::word("chat", "回到聊天", t.accent).on_click(cx.listener(|p, _, _, cx| { p.work.hidden = true; cx.notify() }))))
                .when(cover, |d| d.child(self.roles(cx)).child(self.tile_button(cx)))
                .child(div().id("tabs").flex_1().min_w_0().overflow_x_scroll().track_scroll(&self.work.strip).flex().gap(px(4.)).children(tabs))
                .when(!cover, |d| d.child(ui::round("hide", "收起右边", Icon::Side, cx).on_click(cx.listener(|p, _, _, cx| { p.work.hidden = true; cx.notify() })))))
            .children(self.reading_toolbar(x,cx))
            .child(div().flex_1().min_h_0().w_full().child(body))
            // 盖住聊天时，底部的提示挪到这边来
            .children(self.store.read(cx).notice.as_ref().filter(|_| cover).map(|n| div().flex_none().mx(px(16.)).my(px(8.)).px(px(16.)).py(px(9.)).rounded(px(14.)).bg(t.card).border_1().border_color(t.line).text_size(px(14.)).child(n.0.clone()))).children(foot)
            .when(!cover, |d| d.child(div().id("split").absolute().left(px(-4.)).top_0().h_full().w(px(8.)).occlude().cursor(CursorStyle::ResizeLeftRight).on_mouse_down(MouseButton::Left, cx.listener(|p, _, _, cx| { p.work.dragging = true; cx.stop_propagation(); cx.notify() }))))
            .into_any_element()
    }
    fn doc_row(&mut self, k: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(x) = self.work.tabs.get(self.work.at) else { return div().into_any_element() };
        let (row, raw) = match &x.kind { Kind::Doc(l, _) => (l.get(k).map(|p| {
            let raw=self.part(k,p,true,cx);
            if !x.key.ends_with(":reading") || !matches!(p.b.kind,"math"|"code") {return raw}
            let mut blocks=[p.b.clone()];
            crate::inline::enhance(&mut blocks);
            if blocks[0].kind!="学习" {return raw}
            let kind=blocks[0].text.clone();
            let body=blocks[0].rows[0][0].clone();
            div().child(raw).child(ui::word("explore",if kind=="代码" {"分步执行"}else{"交互探索"},theme(cx).accent)
                .on_click(cx.listener(move|p,_,_,cx|crate::study::open(p.owner, &kind,&body,cx)))).into_any_element()
        }), false), Kind::Raw(l, _) => (l.get(k).map(|r| r.clone().into_any_element()), true), _ => (None, false) };
        div().id(k).w_full().px(px(24.)).pt(px(if k == 0 { 20. } else { 0. })).pb(px(if raw { 0. } else { 10. })).child(div().w_full().max_w(px(860.)).mx_auto().children(row)).into_any_element()
    }
}
/// 很长的文本切成小块，只排看得见的
fn chunks(s: &str) -> Vec<String> { let l: Vec<&str> = s.lines().collect(); l.chunks(40).map(|c| c.join("\n")).collect() }

#[cfg(test)]
mod tests {
    use super::*;
    #[core::prelude::v1::test]
    fn ways() {
        assert_eq!([way("综述.PDF"), way("笔记.md"), way("图.webp"), way("a.b.csv"), way("报告.docx"), way("README")], [Some(Way::Pdf), Some(Way::Doc), Some(Way::Pic), Some(Way::Raw), None, None]);
        let s = (0..95).map(|i| i.to_string()).collect::<Vec<_>>().join("\n");
        let c = chunks(&s); assert_eq!((c.len(), c.join("\n") == s), (3, true));
    }
}
