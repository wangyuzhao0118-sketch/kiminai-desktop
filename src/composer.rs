//! Suggestions only. Inserting a template is one normal edit at the selection.
use super::*;

#[derive(Clone,Copy,Default,PartialEq,Debug)]
pub(super) enum Tools { #[default] Auto, Hidden, Choose, Math, Matrix, Code, Language, Plan, File, Quote }
use Tools::*;

pub(super) fn language(s:&str)->Option<&'static str> {
    let lower=s.to_ascii_lowercase();
    let s=lower.as_str();
    let names=[
        ("python",&["python","def ","print(","import numpy","traceback ("] as &[&str]),
        ("rust",&["rust","fn ","let mut ","println!("]),
        ("typescript",&["typescript","interface ",".tsx"]),
        ("javascript",&["javascript","console.log","=>","const ","function "]),
        ("java",&["java","public class ","system.out."]),
        ("cpp",&["c++","#include","std::"]),
        ("sql",&["sql","select "]),
        ("swift",&["swift","func "]),
        ("kotlin",&["kotlin","fun "]),
    ];
    names.into_iter().find(|(_,keys)|keys.iter().any(|k|s.match_indices(k).any(|(i,_)|{
        let special=k.chars().any(|c|!c.is_ascii_alphanumeric());
        let alpha=|c:char|c.is_ascii_alphanumeric()||c=='_';
        (special||!s[i+k.len()..].starts_with(alpha))&&(!k.starts_with(alpha)||!s[..i].ends_with(alpha))
    }))).map(|(n,_)|n)
}
fn detect(s:&str,files:bool,quotes:bool)->Tools{
    if files {return File}
    if quotes {return Quote}
    if s.trim().is_empty(){return Auto}
    let has=|terms:&[&str]| terms.iter().any(|t|s.contains(t));
    if has(&["代码","报错","调试","```","程序","编程","函数调用"])||language(s).is_some(){return Code}
    if has(&["提醒","日程","明天","后天","明早","今晚","下周","安排","预约"]){return Plan}
    if has(&["数学","公式","矩阵","向量","求导","导数","积分","方程","极限","函数","证明","推导","概率","微分","求和","√","∫","∑","\\frac","\\begin","$","^2","="])||s.to_ascii_lowercase().contains("latex"){return Math}
    Auto
}
fn template(label:&str,old:&str,text:&str)->(String,std::ops::Range<usize>) {
    let wrap=|before:&str,sample:&str,after:&str| {
        let body=if old.is_empty(){sample}else{old};
        let end=before.len()+body.len();
        (format!("{before}{body}{after}"),if old.is_empty(){before.len()..end}else{end+after.len()..end+after.len()})
    };
    let plain=|s:&str| (s.to_string(),s.len()..s.len());
    match label {
        "公式"=>wrap("$","x","$"),
        "分式"=>wrap("\\frac{","a","}{b}"),
        "√"=>wrap("\\sqrt{","x","}"),
        "x²"=>wrap("","x","^{2}"),
        "2×2"|"3×3"|"2×3"|"3×2"=>{
            let r=label.as_bytes()[0]-b'0';let c=label.as_bytes()[3]-b'0';
            let values=(0..r).map(|i|(0..c).map(|j|(1+i*c+j).to_string()).collect::<Vec<_>>().join(" & ")).collect::<Vec<_>>().join(" \\\\ ");
            let begin="\\begin{bmatrix}";
            let (v,mut sel)=wrap(begin,&values,"\\end{bmatrix}");
            if old.is_empty(){sel.end=sel.start+1}
            (v,sel)
        }
        "代码块"|"python"|"rust"|"javascript"|"typescript"|"cpp"|"java"|"kotlin"|"swift"|"sql"=>{
            let lang=if label=="代码块"{language(text).unwrap_or("")}else{label};
            let fence="`".repeat(3.max(old.lines().map(|l|l.trim_start().chars().take_while(|c|*c=='`').count()+1).max().unwrap_or(0)));
            wrap(&format!("\n{fence}{lang}\n"),"",&format!("\n{fence}\n"))
        }
        "缩进" if !old.is_empty()=>plain(&format!("    {}",old.replace('\n',"\n    "))),
        "缩进"=>plain("    "),
        "行号"=>wrap("只分析第 ","1–30"," 行。"),
        "页码"=>wrap("请重点讲第 ","1–3"," 页。"),
        "时间"=>wrap(" ","09:00"," "),
        "日期"=>{let (y,m,d)=day::date(day::local(day::now()).0+1);wrap(" ",&format!("{y:04}-{m:02}-{d:02}")," ")},
        "概括"=>plain("请概括附件中的关键内容。"),
        "找错误"=>plain("请定位错误，解释原因并给出最小改动。"),
        "再解释"=>plain("换一种更直观的方式解释这段。"),
        "举例"=>plain("请用一个简单的例子说明这段。"),
        "逐步推导"=>plain("请把这一步的中间推导写出来。"),
        "提前 10 分钟"=>plain("提前 10 分钟提醒我。"),
        "到时提醒"=>plain("到时提醒我。"),
        _=>plain(label)
    }
}

impl Page {
    pub(super) fn tools_kind(&self,cx:&App)->Tools{
        if self.ux.tools!=Auto{return self.ux.tools}
        if self.store.read(cx).kept("ui:suggest")==Some("0"){return Auto}
        let e=&self.input.read(cx).e;
        if e.marked.is_some(){return self.ux.last}
        detect(&e.text,!self.tray.files.is_empty(),!self.tray.quotes.is_empty())
    }
    pub(super) fn toggle_tools(&mut self,w:&mut Window,cx:&mut Context<Self>){
        if self.ux.palette{self.close_commands(w,cx)}
        self.leave_reading();
        self.today=false;
        if self.work.cover {self.work.hidden=true}
        self.ux.tools=if self.ux.tools==Choose {Auto}else{Choose};
        w.focus(&self.input.focus_handle(cx),cx);
        cx.notify()
    }
    fn apply_tool(&mut self,label:&str,w:&mut Window,cx:&mut Context<Self>){
        let switch=match label {
            "数学"=>Some(Math),"矩阵"=>Some(Matrix),"代码"=>Some(Code),"语言"=>Some(Language),
            "日程"=>Some(Plan),"附件"=>Some(File),"引用"=>Some(Quote),"自动"=>Some(Auto),
            "切换"=>Some(Choose),"收起"=>Some(Hidden),_=>None
        };
        if let Some(mode)=switch{self.ux.tools=mode}
        else {
            let changed=self.input.update(cx,|input,cx|{
                let e=&input.e;
                let (fragment,sel)=template(label,&e.text[e.sel.clone()],&e.text);
                input.insert_tool(&fragment,sel,cx)
            });
            if !changed{self.store.update(cx,|s,cx|s.tell("请先完成选字，并检查草稿长度",cx))}
            else if self.ux.tools==Language{self.ux.tools=Code}
        }
        w.focus(&self.input.focus_handle(cx),cx);cx.notify()
    }
    pub(super) fn tool_bar(&mut self,cx:&mut Context<Self>)->Option<AnyElement>{
        let t=theme(cx);
        let mode=self.tools_kind(cx);
        self.ux.last=mode;
        let (name,labels):(&str,&[&'static str])=match mode{
            Auto|Hidden=>return None,
            Choose=>("工具",&["数学","矩阵","代码","日程","附件","引用","自动"]),
            Math=>("数学",&["公式","矩阵","分式","√","x²","∫","∑","π","∞","≤","≥","≠","→"]),
            Matrix=>("矩阵",&["2×2","3×3","2×3","3×2","数学"]),
            Code=> (language(&self.input.read(cx).e.text).unwrap_or("代码"),&["代码块","语言","缩进","找错误"]),
            Language=>("语言",&["python","javascript","rust","cpp","java","typescript","swift","sql","kotlin"]),
            Plan=>("日程",&["明天","日期","时间","到时提醒","提前 10 分钟"]),
            File=>("附件",&["概括","页码","行号","找错误"]),
            Quote=>("引用",&["再解释","举例","逐步推导"]),
        };
        let tools=div().max_w(px(WIDE)).mx_auto().mb(px(6.)).w_full().flex().items_center().gap(px(4.))
            .child(ui::word("tool-name",format!("{name} ⌄"),t.accent).text_size(px(12.5)).bg(t.tint())
                .on_click(cx.listener(|p,_,w,cx|p.apply_tool("切换",w,cx))))
            .child(div().id(("suggestions",mode as usize)).flex_1().min_w_0().overflow_x_scroll().flex().items_center()
                .children(labels.iter().enumerate().map(|(i,&label)|ui::word(("suggest",i),label,t.soft).text_size(px(13.))
                    .on_click(cx.listener(move|p,_,w,cx|p.apply_tool(label,w,cx))))))
            .child(ui::round("dismiss-tools","收起输入工具",Icon::Close,cx).size(px(27.))
                .on_click(cx.listener(|p,_,w,cx|p.apply_tool("收起",w,cx))));
        Some(self.rise(tools,("tools",mode as usize),cx))
    }
}

#[cfg(test)]
mod tests{
    use super::{detect,language,template,Tools::*};
    #[test] fn suggests_only_contextual_tools(){
        for (s,k) in [("矩阵 A",Math),("hello",Auto),("trust me",Auto),("明天去上课",Plan),("def f(x):",Code),("JavaScript",Code)] {assert_eq!(detect(s,false,false),k)}
        assert_eq!(language("JavaScript"),Some("javascript"));
        assert_eq!(detect("",true,true),File);
    }
    #[test] fn unicode_templates_and_undo(){
        let (s,range)=template("2×3","","");assert_eq!(&s[range],"1");assert!(s.contains("4 & 5 & 6"));
        let mut e=crate::edit::Edit::default();e.put(None,"甲🐱乙");e.sel=3..7;
        let (s,_)=template("公式",&e.text[e.sel.clone()],"");e.put(None,&s);
        assert_eq!(e.text,"甲$🐱$乙");e.undo();assert_eq!(e.text,"甲🐱乙");
        assert!(template("代码块","x = 0","python").0.contains("```python\nx = 0\n```"));
    }
}
