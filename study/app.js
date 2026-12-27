const topics={
  '公式':['ƒ','读公式','点符号提问',formulaCard],
  '读码':['#','逐行读代码','选择代码行',readCode],
  '推导':['＝','把每个等号拆开','从乘积求导到提取公因式',proof],
  '矩阵':['A B','交互矩阵','行列、运算、变换与代码联动',matrix],
  '实验':['∫','数学实验室','导数、积分、极限等 8 个实验',experiment],
  '代码':['</>','代码时间轴','改变量、查看调用栈、回放每一步',program],
  '反例':['≠','拿掉一个条件','比较定理与反例',counter],
  '概念':['↳','展开知识点','从梯度下降追到链式法则',concepts],
  '难点':['☆','我的难点','本机记录和复习题',reviewList],
  '原文':['¶','拆开这条回答','选字、公式和代码都能追问',article]
}
function article(text){
  const chunks=group()
  const re=/^(?:`{3}|~{3})([^\n]*)\n([\s\S]*?)^(?:`{3}|~{3})[ \t]*$/gm
  let pos=0
  function prose(s){
    const t=s.trim()
    if(!t)return
    const lines=t.split(/\n\s*\n/).slice(0,120)
    let offset=0
    for(const line of lines){
      const p=box('stack',textMath(line))
      const start=s.indexOf(line,offset)
      p.dataset.start=pos+start
      offset=start+line.length
      if(line.includes('=')&&line.length<1500)p.append(button('把这一步拆开',()=>ask(line,'请把这一步写成可展开的推导卡。\n'+text.slice(0,2400),2),'minor'))
      chunks.append(p)
    }
  }
  for(const match of text.matchAll(re)){
    prose(text.slice(pos,match.index));pos=match.index+match[0].length
    const info=match[1].trim(),body=match[2].trimEnd()
    const m=/^学习[ ：:]+(代码|推导|矩阵|概念|反例|实验)$/.exec(info)
    if(m){chunks.append(button(topics[m[1]][1]+'　↗',()=>show(m[1],body),'soft'));continue}
    if(['latex','tex','math'].includes(info.toLowerCase())){chunks.append(math(body));continue}
    const code=tag('pre','note',body)
    code.dataset.start=match.index+match[0].indexOf('\n')+1
    chunks.append(code)
    if(['python','py','python3'].includes(info.toLowerCase()))chunks.append(button('逐步执行这段代码',()=>show('代码',body),'soft'))
    else chunks.append(button('问这段代码',()=>ask(body,text),'minor'))
  }
  prose(text.slice(pos))
  const quote=tag('textarea');quote.rows=2;quote.placeholder='也可以在这里写下想问的符号或术语';quote.maxLength=500
  return panel(chunks,tag('hr','divider'),quote,button('带上这段原文提问',()=>ask(quote.value||text.slice(0,350),text),'soft'))
}
function catalog(){
  const cards=box('grid')
  for(const [kind,[symbol,title,sub]] of Object.entries(topics)){
    if(['原文','公式','读码'].includes(kind))continue
    const open=button('',()=>show(kind,kind==='实验'?labs[0]:''),'entrance')
    open.append(tag('span','',symbol),box('grow',label(title),small(kind==='难点'?state.review.length+' 条 · 只保存在这台设备上':sub)))
    cards.append(open)
  }
  const out=group(cards)
  if(state.origin?.kind)out.prepend(button('回到刚才的回答',()=>show(state.origin.kind,state.origin.body),'soft'))
  out.append(label('直接做实验'),box('choices',...labs.map(l=>button(l,()=>show('实验',l)))))
  return out
}
function show(kind,body=''){
  dismiss()
  state.cleanup?.();state.cleanup=null
  if(!Object.prototype.hasOwnProperty.call(topics,kind))kind=''
  if(kind==='实验'&&!labs.includes(body.trim()))body=labs[0]
  if(kind==='实验')body=body.trim()
  state.kind=kind;state.body=body
  state.topic=kind==='实验'?body:kind?topics[kind][1]:'今天想弄懂什么？'
  $('heading').textContent=state.topic
  $('home').hidden=!kind;$('foot').hidden=!kind
  $('floating').hidden=true
  sayContext(body||(kind==='推导'?proofExample:state.topic))
  content.replaceChildren()
  try{content.append(kind?topics[kind][3](body):catalog())}
  catch(e){content.append(invalid(body,'这段内容没能打开。'+String(e.message).slice(0,120)))}
  window.scrollTo(0,0)
}
function goBack(){
  if(!$('shade').hidden){dismiss();return true}
  if(state.inline||!state.kind)return false
  if(state.origin?.kind==='原文'&&state.kind!=='原文'){show('原文',state.origin.body);return true}
  show('');return true
}
$('home').onclick=()=>show('')
document.addEventListener('keydown',e=>{if(e.key==='Escape'&&goBack())e.preventDefault()})
function studyAppearance(theme,reduce){
  const root=document.documentElement
  root.dataset.theme=theme==='dark'||(theme!=='light'&&window.matchMedia?.('(prefers-color-scheme:dark)').matches)?'dark':'light'
  root.dataset.reduce=reduce?'yes':'no'
  document.querySelectorAll('canvas').forEach(c=>c.paint?.())
}
function startStudy(config={}){
  studyAppearance(config.theme,config.reduce)
  if(!config.theme)window.matchMedia?.('(prefers-color-scheme:dark)').addListener(()=>studyAppearance())
  loadHabit(config.habit)
  const who=config.claude?'Claude':'基米奈'
  document.body.classList.toggle('claude',!!config.claude)
  $('by').textContent=who+'　/　学习室'
  let review=[]
  try{review=JSON.parse(config.review||(!native()&&localStorage.getItem('kimi.study.review.v1'))||'[]')}catch(_){}
  state.review=Array.isArray(review)?review.filter(x=>x&&typeof x.t==='string'&&x.t.length<=90&&Number.isInteger(x.count)).slice(0,24):[]
  state.inline=config.inline===true
  state.aside=config.aside===true
  state.lastStep=''
  state.saved={}
  try{state.saved=JSON.parse(config.progress||'{}')||{}}catch(_){}
  state.origin={kind:config.kind||'',body:String(config.body||'').slice(0,30000)}
  document.body.classList.toggle('inline-card',state.inline)
  show(state.origin.kind,state.origin.body)
  state.saved={}
  initInline()
}
if(!native())startStudy()
