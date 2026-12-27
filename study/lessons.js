const proofExample=String.raw`f'(x)
(x^2)'\sin x+x^2(\sin x)' | 乘积法则 | 令 $u=x^2$，$v=\sin x$。两者都可导，两个因子轮流求导，另一个不变。 | u'v+uv' | 也可以从差商出发，加减 $x^2\sin(x+h)$ 后分成两项。
2x\sin x+x^2\cos x | 幂法则与正弦求导 | $x^2$ 求导得 $2x$，$\sin x$ 求导得 $\cos x$。 | 2x^{2-1}\sin x+x^2\cos x | 正弦的导数也能用和角公式和两个基本极限证明。
x(2\sin x+x\cos x) | 提取公因式 | 两项都含有一个 $x$。只提取因子，不需要除以 $x$，因此零点仍然有效。 | x\cdot2\sin x+x\cdot x\cos x | 如果要继续对结果求导，保留展开式也很方便。`
const dictExample=String.raw`梯度下降 | 沿着损失函数下降的方向反复调整参数。每一步走多远由学习率和梯度共同决定。
梯度 | 把对每个变量的偏导数按顺序组成向量。它指向函数在该点上升最快的方向（梯度非零时）。
损失函数 | 用一个数表示预测与目标的差距。例如平方误差 $L=(y-\hat y)^2$。模型的参数会通过复合函数影响它。
学习率 | 更新时给梯度乘上的系数。太大可能越过最低点，甚至发散。
偏导数 | 固定其余自变量，只对当前变量求导数。
导数 | 局部变化率。对一元函数，它等于切线的斜率。
复合函数 | 把一个函数的输出送进另一个函数，例如 $f(g(x))$。求导时用链式法则。
链式法则 | 先求外层导数，再乘内层导数。$[f(g(x))]'=f'(g(x))g'(x)$。
递归 | 函数调用自己，把任务化成更小的问题。要考虑递归出口和调用栈。
调用栈 | 每一次函数调用都保留自己的一份局部状态。返回时回到上一层。
递归出口 | 可以直接得到答案、不再继续调用自己的情况。`
const counterExample=String.raw`在非空紧区间上连续的实值函数一定取得最大值和最小值。
连续 | 在 $[0,1]$ 上，$x<1$ 时 $f(x)=x$，但 $f(1)=0$。 | 函数值能无限接近 1，却永远取不到 1。
区间闭合 | 取 $(0,1)$ 上的 $f(x)=x$。它连续，区间有界。 | 区间不包含端点，两个极值都取不到。
区间有界 | 取 $[0,+\infty)$ 上的 $f(x)=x$。它连续，区间闭合。 | 函数无上界，所以没有最大值。`
const readRows=raw=>raw.trim().split(/\r?\n/).filter(t=>t.trim()).map(t=>t.split(/\s+[|｜]\s+/).map(v=>v.trim()))
function invalid(raw,why){
  return panel(box('bad',why),tag('pre','wrap',raw))
}
function proof(raw){
  const rows=readRows(raw||proofExample)
  const [initial,...steps]=rows
  if(!steps.length||steps.length>15||initial.length!==1||steps.some(a=>a.length<3||a.length>5||!a[0]||!a[1]||!a[2]))return invalid(raw,'推导格式不完整，下面是原文。')
  const opened=new Set(state.saved.opened),collapsed=new Set(state.saved.collapsed),lineBox=group()
  let detail=state.saved.detail??habitLevel('proof')
  const mode=slider('详细程度',0,2,detail,1,n=>{recordHabit('proof',n-1);detail=n;opened.clear();collapsed.clear();disclose(lineBox,draw)},n=>['结果','逐步','展开'][n])
  function draw(){
    adapt.refresh?.()
    rememberStep({opened:[...opened],collapsed:[...collapsed],detail})
    const full=[initial[0],...steps.map(s=>s[0])]
    lineBox.replaceChildren(math(initial[0]))
    steps.forEach(([term,rule,reason,extra,alt],i)=>{
      if(detail===0&&i<steps.length-1)return
      const context=full[i]+' = '+term+'，'+rule+'。'+reason
      const expanded=opened.has(i)||detail===2&&!collapsed.has(i)
      const eq=button('=',()=>{
        cue(expanded?'undo':'paper')
        recordHabit('proof',expanded?-1:1)
        if(expanded){opened.delete(i);collapsed.add(i)}
        else{if(detail===0)detail=1;mode.set(detail);opened.add(i);collapsed.delete(i);remember(rule);sayContext(context)}
        disclose(lineBox,draw)
      })
      eq.setAttribute('aria-label','第 '+(i+1)+' 步，'+rule);eq.setAttribute('aria-expanded',String(expanded))
      lineBox.append(box('why',eq,math(term)))
      if(expanded){
        const details=box('note stack',label(rule),textMath(reason))
        if(extra&&extra!=='-')details.append(small('中间一步'),math(full[i]+' = '+extra),math('= '+term))
        if(alt&&alt!=='-')details.append(accordion('换个角度',()=>textMath(alt)))
        details.append(button('追问这一步',()=>ask(full[i]+' = '+term,context),'soft'))
        lineBox.append(details)
      }
    })
  }
  const adapt=habitControl('proof',['先看结果','逐步推导','展开依据'],()=>{detail=1;mode.set(1);opened.clear();collapsed.clear();draw()})
  draw()
  const settings=panel(raw?label('逐步推导'):math('f(x)=x^2\\sin x'),mode,small('点等号展开依据和中间式。点式子里的符号可以单独提问。'),lineBox,adapt)
  return settings
}
function accordion(title,build){
  const body=box('');body.hidden=true
  const toggle=button(title+'　＋',()=>{
    if(!body.firstChild)body.append(build())
    cue(body.hidden?'paper':'undo')
    disclose(toggle.parentElement,()=>{body.hidden=!body.hidden})
    toggle.textContent=title+(body.hidden?'　＋':'　－')
    toggle.setAttribute('aria-expanded',String(!body.hidden))
  },'soft')
  return group(toggle,body)
}
function concepts(raw){
  const rows=readRows(raw||dictExample)
  if(!rows.length||rows.length>40||rows.some(a=>a.length!==2||!a[0]||a[0].length>32||!a[1]))return invalid(raw,'知识点格式不完整，下面是原文。')
  const defs=new Map(rows),keys=[...defs.keys()].sort((a,b)=>b.length-a.length)
  const termPattern=new RegExp('('+keys.map(k=>k.replace(/[.*+?^${}()|[\]\\]/g,'\\$&')).join('|')+')','g')
  const restored=state.saved.path||[]
  let loading=true
  function entry(key,parents){
    const sentence=p(),child=box(''),node=group(sentence,child)
    let expanded=''
    const path=[...parents,key]
    function reveal(term,btn,automatic=false){
      if(automatic)showTerm(term,btn,true)
      else disclose(child,()=>showTerm(term,btn,false))
    }
    function showTerm(term,btn,automatic){
      if(!automatic)cue('paper')
      sentence.querySelectorAll('button').forEach(x=>x.classList.remove('on'))
      child.replaceChildren()
      if(expanded===term){expanded='';rememberStep({path});sayContext(key+' · '+defs.get(key));return}
      if(path.includes(term)||path.length>=10){ask(term,path.join(' → ')+'\n'+defs.get(term));return}
      expanded=term;btn.classList.add('on');if(!automatic){remember(term);rememberStep({path:[...path,term]})}
      sayContext(path.join(' → ')+' → '+term+'\n'+defs.get(term))
      const head=box('bar',label(term),button('收起',()=>{disclose(child,()=>child.replaceChildren());btn.classList.remove('on');expanded='';rememberStep({path});sayContext(key+' · '+defs.get(key))},'minor'))
      child.append(box('branch stack',head,entry(term,path)))
    }
    for(const part of defs.get(key).split(/(\$[^$\n]+\$)/g)){
      if(part.startsWith('$')&&part.endsWith('$')&&part.length>2){sentence.append(math(part,true));continue}
      for(const t of part.split(termPattern)){
        if(!t)continue
        if(!defs.has(t)||t===key){sentence.append(t);continue}
        const b=word(t,()=>reveal(t,b));sentence.append(b)
        if(!expanded&&((loading&&restored[path.length]===t)||(!parents.length&&(!loading||!restored.length)&&state.review.some(a=>a.t===t&&(a.count>=2||a.pinned)))))reveal(t,b,true)
      }
    }
    if(parents.length)node.append(button('再问「'+key+'」',()=>ask(key,defs.get(key)),'minor'))
    return node
  }
  const body=box('')
  function select(i){
    const name=rows[i][0]
    if(!loading)rememberStep({path:[name]})
    sayContext(name+' · '+defs.get(name))
    body.replaceChildren(entry(name,[]))
  }
  const start=Math.max(0,rows.findIndex(r=>r[0]===restored[0]))
  const selectTerm=dropdown('从哪个词开始',rows.map(r=>r[0]),start,select)
  select(start);loading=false
  return panel(box('bar',label('知识点'),selectTerm),body,small('点带下划线的术语继续往下读。已经看过两次的词会优先展开。'))
}
function counter(raw){
  const rows=readRows(raw||counterExample),statement=rows.shift()
  if(statement?.length!==1||!rows.length||rows.length>10||rows.some(a=>a.length!==3||a.some(v=>!v)))return invalid(raw,'反例条件不完整，下面是原文。')
  const conditions=box('tools'),detail=group()
  let off=state.saved.off??-1
  function draw(){
    rememberStep({off})
    Array.from(conditions.children).forEach((b,i)=>{
      b.style.textDecoration=off===i?'line-through':'none'
      b.setAttribute('aria-pressed',String(off===i))
      b.setAttribute('aria-label',(off===i?'恢复':'去掉')+rows[i][0])
    })
    detail.replaceChildren()
    if(off<0)detail.append(box('insight','保留全部条件。点一个条件把它划掉，再点一次恢复。'))
    else{
      const [key,example,why]=rows[off]
      detail.append(label('去掉「'+key+'」'),textMath(example),box('bad',textMath(why)))
    }
    if(!raw){
      const figure=graph(()=>[-.25,1.55,-.25,1.6,true],({line,dot,text})=>{
        const end=off===2?1.5:1
        line(0,0,end,end)
        for(const [x,y,open] of [[0,0,off===1],[end,end,off===0||off===1]]){
          if(x===1.5)continue
          dot(x,y);if(open)dot(x,y,'bg',3)
        }
        if(off===0){dot(1,0,'burn');text(1,0,'f(1) = 0','burn')}
        if(off===2)text(1,1.3,'继续上升 ↗')
      })
      detail.append(figure,small('实心点可以取到，空心点不能取到。'))
      requestAnimationFrame(figure.paint)
    }
    sayContext(statement[0]+'\n'+(off<0?'保留全部条件':rows[off].join(' · ')))
  }
  rows.forEach(([key],i)=>conditions.append(button(key,()=>{state.cleanup?.();state.cleanup=null;off=off===i?-1:i;draw()})))
  draw()
  return panel(textMath(statement[0]),conditions,detail)
}
