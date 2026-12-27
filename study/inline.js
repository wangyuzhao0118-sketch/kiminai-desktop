// 聊天中的练习共用学习室的组件。消息内容只作为文本和结构化数据传入。
let observer=null,lastHeight=0,pointerY=0
function rememberStep(data){
  if(!state.inline)return
  const value=JSON.stringify(data)
  if(value!==state.lastStep&&value.length<=18000){
    state.lastStep=value
    post('progress',value)
  }
}
function setReview(text){
  let list=[]
  try{list=JSON.parse(text)}catch(_){}
  state.review=Array.isArray(list)?list.filter(x=>x&&typeof x.t==='string'&&x.t.length<=90&&Number.isInteger(x.count)).slice(0,24):[]
}
function resizeCard(){
  if(!state.inline||!observer)return
  const height=Math.ceil(document.querySelector('main').getBoundingClientRect().height)
  const sheet=$('sheet')
  if(!$('shade').hidden){
    const top=clamp(pointerY-90,0,Math.max(0,height-sheet.offsetHeight))
    sheet.style.marginTop=top+'px'
  }
  const h=Math.ceil(Math.max(height,$('shade').hidden?0:sheet.offsetHeight))+2
  if(h!==lastHeight&&h>2){lastHeight=h;post('height',String(h))}
}
function initInline(){
  observer?.disconnect();observer=null
  lastHeight=0
  document.body.classList.toggle('inline-card',state.inline)
  if(!state.inline)return
  $('follow').textContent=content.querySelector('.mx-ask')?'带到主对话':'追问'
  $('expand').hidden=false
  $('expand').onclick=()=>{cue('paper');post('expand',state.lastStep||'{}')}
  observer=new ResizeObserver(resizeCard)
  observer.observe(document.querySelector('main'));observer.observe($('sheet'))
  resizeCard()
}
document.addEventListener('pointerdown',e=>{
  pointerY=e.clientY
  if(!state.inline)return
  const target=e.target.closest('canvas.grab,input[type=range],textarea,.strip,select,.math,.values,.structure,pre')
  if(target&&(target.matches('canvas,input,textarea,select')||target.scrollWidth>target.clientWidth||target.scrollHeight>target.clientHeight))post('gesture','on')
},true)
for(const event of ['pointerup','pointercancel'])document.addEventListener(event,()=>{if(state.inline)post('gesture','off')},true)
document.addEventListener('wheel',e=>{
  if(!state.inline||e.ctrlKey||Math.abs(e.deltaY)<Math.abs(e.deltaX)||!e.deltaY)return
  for(let el=e.target;el&&el!==document.body;el=el.parentElement){
    if(el.scrollHeight>el.clientHeight+1&&/auto|scroll/.test(getComputedStyle(el).overflowY)
       &&(e.deltaY<0?el.scrollTop>0:el.scrollTop+el.clientHeight<el.scrollHeight-1))return
  }
  e.preventDefault()
  post('scroll',String(e.deltaY*(e.deltaMode===1?18:1)))
},{passive:false})
function formulaCard(tex){
  const source=matrixFormula(tex)
  if(source){
    const card=matrix(tex,source)
    // Preserve surrounding equations. Editing the sandbox never alters the answer.
    if(!/^\s*(?:A\s*=\s*)?\\begin\{(?:bmatrix|matrix)\}[\s\S]*?\\end\{(?:bmatrix|matrix)\}\s*$/.test(tex)||source.b||/\\(?:d|t)?frac|\d\.\d/.test(tex))
      card.prepend(math(tex))
    return card
  }
  if(/\\begin\{(?:[bpvBV]?matrix|smallmatrix|array)\}/.test(tex)){
    const f=math(tex),note=small('点矩阵中的元素，带着原式追问')
    // Scope to KaTeX's outer table cells, so fractions and subscripts stay together.
    const tables=[...f.querySelectorAll('.mtable')].filter(t=>!t.parentElement.closest('.mtable'))
    let selected
    function pick(el,location){
      cue('glass')
      selected?.classList.remove('mx-mark')
      selected=el;el.classList.add('mx-mark')
      const text=el.textContent.trim().slice(0,120)
      note.textContent=location+'　'+text
      sayContext('矩阵公式，'+location+'，选中 '+text+'\n'+tex)
    }
    tables.forEach((table,index)=>{
      const cols=[...table.children].filter(el=>el.className.startsWith('col-align-'))
      cols.forEach((col,c)=>{
        const cells=col.querySelectorAll(':scope > .vlist-t > .vlist-r:first-child > .vlist > span')
        cells.forEach((cell,r)=>{
          const value=cell.lastElementChild
          if(!value||value.classList.contains('pstrut'))return
          const location=(tables.length>1?'矩阵 '+(index+1)+' · ':'')+'第 '+(r+1)+' 行第 '+(c+1)+' 列'
          value.tabIndex=0;value.setAttribute('role','button')
          value.setAttribute('aria-label',location+' '+value.textContent)
          value.onclick=e=>{
            e.stopPropagation()
            if(!window.getSelection()?.toString())pick(value,location)
          }
          value.onkeydown=e=>{if(['Enter',' '].includes(e.key)){e.preventDefault();pick(value,location)}}
        })
      })
    })
    f.onclick=e=>{
      if(window.getSelection()?.toString())return
      const tok=e.target.closest('.mord,.mrel,.mbin')
      if(tok)pick(tok,'选中的符号')
    }
    return panel(f,box('bar',note,button('局部追问',()=>matrixAsk(state.context),'soft mx-ask')))
  }
  const result=panel(math(tex),box('bar',small('点符号追问'),button('拆开推导',()=>ask(tex,'请用学习推导卡写出可以逐步展开的等式，并注明每一步的前提。',2),'minor')))
  result.classList.add('just-math')
  return result
}
// 其他语言保留原文，只按行阅读，不运行代码。
function readCode(raw){
  const at=raw.indexOf('\n'),lang=raw.slice(0,at),source=raw.slice(at+1)
  const lines=source.split('\n')
  const listing=box('strip'),count=small('')
  let index=clamp(state.saved.index||0,0,lines.length-1)
  function select(n){
    index=n
    Array.from(listing.children).forEach((b,k)=>b.classList.toggle('live',k===n))
    count.textContent='第 '+(n+1)+' 行'
    sayContext(lang+' 第 '+(n+1)+' 行\n'+source)
    rememberStep({index:n})
  }
  lines.forEach((line,i)=>{
    const b=button('',()=>{cue('step');select(i)},'line')
    b.append(tag('span','gutter',String(i+1)),line||' ')
    listing.append(b)
  })
  select(index)
  const explain=()=>ask(lines[index]||source,state.context,1)
  const original=accordion('查看原始代码',()=>tag('pre','note',source))
  return panel(box('bar',label(lang+' · 逐行读'),small('点一行选中')),listing,
    box('bar',count,button('问这一行',explain,'soft')),original)
}
