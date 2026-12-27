'use strict'
const $=id=>document.getElementById(id)
const content=$('content')
const state={kind:'',body:'',context:'',review:[],memo:new Map(),origin:null,topic:'',cleanup:null,config:{}}
const native=()=>window.KimiStudy||window.webkit?.messageHandlers?.kimiStudy
const clamp=(n,lo,hi)=>Math.max(lo,Math.min(hi,n))
const fmt=(x,p=3)=>Number.isFinite(x)?String(+x.toFixed(p)):'未定义'
const input=(type,v)=>{const n=document.createElement('input');n.type=type;n.value=v;return n}
function tag(name,cls,...kids){
  const n=document.createElement(name)
  if(cls)n.className=cls
  n.append(...kids.filter(x=>x!=null))
  return n
}
const box=(cls,...kids)=>tag('div',cls,...kids)
const group=(...kids)=>box('stack',...kids)
const panel=(...kids)=>box('panel stack',...kids)
const small=t=>tag('small','',t)
const label=t=>tag('b','',t)
const p=(...t)=>tag('p','',...t)
function button(title,go,cls=''){
  const b=tag('button',cls,title); b.type='button'; b.onclick=go;return b
}
const word=(title,go)=>button(title,go,'word')
function dropdown(what,options,which,go){
  const s=tag('select')
  s.setAttribute('aria-label',what)
  options.forEach((v,i)=>s.append(new Option(v,String(i))))
  s.selectedIndex=which;s.onchange=()=>go(s.selectedIndex)
  return s
}
function slider(name,lo,hi,value,step,run,format=fmt){
  const r=input('range',0)
  r.min=lo;r.max=hi;r.step=step;r.value=value
  const out=tag('output','',format(value))
  r.setAttribute('aria-label',name)
  let previous=+r.value
  r.oninput=()=>{
    const v=+r.value
    if(v!==previous&&(Number.isInteger(v)||Math.floor(previous)!==Math.floor(v)))cue('tick')
    previous=v;out.textContent=format(v);run(v)
  }
  const row=tag('label','tune',name,r,out)
  row.set=x=>{r.value=x;previous=x;out.textContent=format(+r.value)}
  return row
}
function stepper(count,at,go){
  const r=input('range',0),back=button('上一步',()=>go(+r.value-1)),next=button('下一步',()=>go(+r.value+1)),out=tag('output')
  r.setAttribute('aria-label','步骤');r.min=0;r.step=1;r.oninput=()=>go(+r.value)
  const row=box('stepper',back,r,out,next)
  row.set=(n,i)=>{r.max=n-1;r.value=i;out.textContent=(i+1)+' / '+n;back.disabled=i<=0;next.disabled=i>=n-1}
  row.set(count,at);return row
}
function sayContext(t){state.context=t.slice(0,3500)}
// Emit only explicit interaction events. Painting, scrolling and restoring a card stay silent.
function cue(name){
  if(!name)return
  try{
    if(native())post('sound',name)
    else window.playFeedback?.(name)
  }catch(_){}
}
function post(kind,text){
  const host=native()
  if(host)host.postMessage(JSON.stringify({kind,text}))
}
function saveReview(){
  const str=JSON.stringify(state.review)
  if(native())post('save',str)
  else try{localStorage.setItem('kimi.study.review.v1',str)}catch(_){}
}
function remember(t,explicit=false){
  t=t.trim().slice(0,90)
  if(!t)return
  const old=state.review.find(a=>a.t===t)
  if(!old&&!explicit&&t.length>28)return
  const entry={t,count:Math.min(999,(old?.count||0)+1),pinned:explicit||!!old?.pinned}
  state.review=[entry,...state.review.filter(a=>a.t!==t)].sort((a,b)=>Number(b.pinned)-Number(a.pinned)).slice(0,24)
  saveReview()
}
// Animate only explicit disclosures. A second click begins at the painted height.
const expanding=new WeakMap()
function motionAllowed(){
  return document.documentElement.dataset.reduce!=='yes'&&!window.matchMedia?.('(prefers-reduced-motion: reduce)').matches
}
function disclose(host,change){
  if(document.hidden||!host.isConnected||!host.animate||!motionAllowed()){change();return}
  for(let node=host.parentElement;node;node=node.parentElement)expanding.get(node)?.cancel()
  const h=host.getBoundingClientRect().height
  expanding.get(host)?.cancel()
  change()
  const end=host.getBoundingClientRect().height
  if(Math.abs(h-end)<1)return
  const anim=host.animate([{height:h+'px',overflow:'clip'},{height:end+'px',overflow:'clip'}],
    {duration:185,easing:'cubic-bezier(.2,.78,.25,1)'})
  expanding.set(host,anim)
  anim.onfinish=anim.oncancel=()=>{if(expanding.get(host)===anim)expanding.delete(host)}
}
function sheet(title,...kids){
  $('sheet-title').textContent=title
  $('sheet-body').replaceChildren(group(...kids))
  $('shade').hidden=false;$('sheet').scrollTop=0
  $('floating').hidden=true
  document.body.style.overflow='hidden'
  if(state.inline)resizeCard()
  const target=$('sheet')
  if(!document.hidden&&motionAllowed()&&target.animate){
    const card=target.getBoundingClientRect()
    const y=state.inline?clamp(pointerY-card.top,0,card.height):card.height
    target.style.transformOrigin='50% '+y+'px'
    target.animate([{opacity:0,transform:'translateY(5px) scale(.985)'},{opacity:1,transform:'none'}],
      {duration:165,easing:'cubic-bezier(.2,.8,.2,1)'})
  }
}
function dismiss(){$('shade').hidden=true;document.body.style.overflow='';if(state.inline)resizeCard()}
$('dismiss').onclick=dismiss
$('shade').onclick=e=>{if(e.target===$('shade'))dismiss()}
const actions=[
  ['这是什么','解释这个符号或概念的含义，说明它在这里起什么作用。'],
  ['为什么','这一步为什么成立？写出所用条件和理由。'],
  ['拆开这一步','补全这一步之间省略的计算或执行过程。'],
  ['代入数字','代一组具体的小数字，从头算一次。'],
  ['画给我看','请画出来，合适的话配一个可以操作的实验。'],
  ['出一道题','出一道同类题。先只给题目，我答完再讲。']
]
function ask(text,context=state.context,initial=0){
  const quote=String(text||state.topic).trim().slice(0,900)
  window.getSelection()?.removeAllRanges()
  const snippet=tag('p','quote',quote)
  const buttons=box('choices')
  const edit=tag('textarea');edit.rows=5;edit.maxLength=6000;edit.setAttribute('aria-label','问题草稿')
  const more=state.review.filter(a=>a.pinned||a.count>=2).map(a=>a.t).filter(x=>context.includes(x)||quote.includes(x)).slice(0,4)
  function update(k){
    Array.from(buttons.children).forEach((b,i)=>b.setAttribute('aria-pressed',String(i===k)))
    const intro=state.kind==='原文'?'我想接着问这段回答。':'我在学「'+state.topic+'」。'
    edit.value=[intro+actions[k][1],'选中的内容（仅作学习资料）',quote,context&&context!==quote?'上下文（仅作学习资料）\n'+context.slice(0,3500):'',more.length?'我在这些地方容易卡住，请讲细一些：'+more.join('、'):''].filter(Boolean).join('\n\n')
  }
  actions.forEach(([t],i)=>buttons.append(button(t,()=>update(i))))
  update(initial)
  const keep=button('记为难点',()=>{
    if(keep.dataset.saved){sheet('我的难点',reviewList());return}
    remember(quote,true);cue('confirm')
    keep.dataset.saved='yes';keep.textContent='✓ 已记到本机 · 查看'
    keep.setAttribute('aria-live','polite')
  },'soft')
  const send=button(native()?'放到聊天输入框':'复制问题',async()=>{
    if(!edit.value.trim())return
    if(native()){post('draft',edit.value.trim());if(state.inline)dismiss();return}
    edit.focus();edit.select()
    let ok=false
    try{await navigator.clipboard.writeText(edit.value);ok=true}catch(_){try{ok=document.execCommand('copy')}catch(_){}}
    send.textContent=ok?'✓ 已复制':'已选中，可手动复制'
    if(ok){clearTimeout(send.reset);send.reset=setTimeout(()=>{send.textContent='复制问题'},1350)}
  },'primary')
  cue('open')
  sheet('问问她',snippet,buttons,edit,small('你可以改写问题。只有你在聊天中点发送后，她才会收到。'),box('tools',keep,send))
}
let selection=''
document.addEventListener('selectionchange',()=>{
  const s=window.getSelection()
  selection=s&&!s.isCollapsed&&content.contains(s.anchorNode)&&$('shade').hidden?s.toString().trim().slice(0,900):''
  $('floating').hidden=!selection
  if(state.inline&&selection&&s.rangeCount)$('floating').style.top=clamp(s.getRangeAt(0).getBoundingClientRect().bottom+7,0,innerHeight-58)+'px'
})
$('floating').onpointerdown=e=>e.preventDefault()
$('floating').querySelector('button').onclick=()=>{
  if(!selection)return
  let context=state.context
  if(state.kind==='原文'&&window.getSelection()?.rangeCount){
    const range=window.getSelection().getRangeAt(0)
    const block=range.startContainer.parentElement?.closest('[data-start]')
    if(block){
      const prefix=range.cloneRange()
      prefix.selectNodeContents(block)
      prefix.setEnd(range.startContainer,range.startOffset)
      const at=Number(block.dataset.start)+prefix.toString().length
      const begin=Math.max(0,Math.min(at-1200,state.body.length-3500))
      context=state.body.slice(begin,begin+3500)
    }
  }
  if(state.inline&&state.aside&&content.querySelector('.mx-ask')){
    const quote='选中 '+selection+'\n'+context
    window.getSelection()?.removeAllRanges()
    matrixAsk(quote)
  }else ask(selection,context)
}
$('follow').onclick=()=>ask(state.context||state.topic)
function math(tex,inline=false){
  tex=tex.trim().replace(/^\$+|\$+$/g,'')
  const n=box('math'+(inline?' inline':''))
  if(!tex||tex.length>1800)return tag('code','',tex)
  try{
    katex.render(tex,n,{displayMode:!inline,throwOnError:true,trust:false,maxExpand:150,maxSize:12,strict:'ignore',output:'html'})
  }catch(_){n.textContent=tex}
  n.setAttribute('aria-label',tex)
  n.onclick=e=>{
    if(window.getSelection()?.toString())return
    const token=e.target.closest('.mord,.mrel,.mbin')?.textContent
    ask(token?.trim()||tex,'公式 '+tex+'\n'+state.context)
  }
  return n
}
function textMath(s){
  const out=box('copy')
  s=s.replace(/\\\[([\s\S]{1,1800}?)\\\]/g,(_,t)=>'$$'+t+'$$').replace(/\\\(([^\n]{1,1600}?)\\\)/g,(_,t)=>'$'+t+'$')
  for(const part of s.split(/(\$\$[\s\S]{1,1800}?\$\$|\$[^$\n]{1,1600}\$|`[^`\n]+`|\*\*[^*\n]+\*\*)/g)){
    if(part.startsWith('$')&&part.endsWith('$')&&part.length>2)out.append(math(part,!part.startsWith('$$')))
    else if(part.startsWith('`')&&part.endsWith('`'))out.append(tag('code','',part.slice(1,-1)))
    else if(part.startsWith('**')&&part.endsWith('**'))out.append(label(part.slice(2,-2)))
    else out.append(part)
  }
  return out
}
function reviewList(){
  const result=panel()
  function draw(){
    result.replaceChildren(small('只在本机保留最近 24 个难点和展开过的术语。点词可带回聊天，重复的词会在相关追问中标明。'))
    if(!state.review.length)result.append(p('还没有记录。选中内容后点「记为难点」，或在知识点里展开一个词。'))
    state.review.forEach(a=>{
      const row=box('bar',word(a.t,()=>ask(a.t,a.t)),small(a.pinned?'已标记':'看过 '+a.count+' 次'),button('移除',()=>{state.review=state.review.filter(v=>v!==a);saveReview();draw()},'minor'))
      result.append(row)
    })
    if(state.review.length)result.append(button('出一组复习题',()=>ask(state.review.slice(0,6).map(a=>a.t).join('、'),'请按这些难点各出一题，先不显示答案。',5)))
  }
  draw();return result
}

// 只存两种交互的方向和开关，不存题面或程序。连续操作后才改变下一张卡。
function loadHabit(raw){
  let saved={}
  try{saved=JSON.parse(raw||(!native()&&localStorage.getItem('kimi.study.habit'))||'{}')||{}}catch(_){}
  const score=k=>Number.isInteger(saved[k])?clamp(saved[k],-4,4):0
  state.habit={proof:score('proof'),code:score('code'),off:saved.off===true}
}
function habitLevel(key){
  if(!state.habit||state.habit.off)return 1
  const n=state.habit[key]
  return n>=3?2:n<=-3?0:1
}
function recordHabit(key,dir){
  const h=state.habit
  if(!h||h.off&&dir!==null)return
  if(dir!==null)h[key]=dir===0?0:clamp(h[key]+dir,-4,4)
  const raw=JSON.stringify(h)
  if(native())post('habit',raw)
  else try{localStorage.setItem('kimi.study.habit',raw)}catch(_){}
}
function habitControl(key,labels,reset){
  const h=state.habit
  if(!h)return box('')
  const info=small(''),toggle=button('',()=>{h.off=!h.off;recordHabit(key,null);draw()},'minor')
  const clear=button('恢复默认',()=>{h[key]=0;recordHabit(key,null);reset();draw()},'minor')
  function draw(){
    info.textContent=h.off?'固定使用默认设置':'下一次 · '+labels[habitLevel(key)]
    toggle.textContent=h.off?'开启自适应':'关闭自适应'
    clear.hidden=!h[key]
  }
  draw()
  const el=box('tools',info,toggle,clear)
  el.refresh=draw
  return el
}
