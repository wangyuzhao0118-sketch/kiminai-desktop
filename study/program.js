const snippets=[
 ['列表求和','xs = [3, 1, 4, 2]\ns = 0\nfor i in range(len(xs)):\n    s += xs[i]\nprint(s)'],
 ['递归阶乘','def fact(n):\n    if n == 0:\n        return 1\n    return n * fact(n - 1)\n\nx = 4\nprint(fact(x))'],
 ['循环边界','a = [2, 4, 6]\ni = 0\nwhile i < len(a):\n    print(a[i])\n    i += 1'],
 ['浅拷贝','a = [[1, 2], [3, 4]]\nb = a.copy()\nb[0][1] = 9\nprint(a)\nprint(b)'],
 ['遍历链表','head = Node(1, Node(2, Node(3)))\np = head\nwhile p != None:\n    print(p.value)\n    p = p.next'],
 ['二叉树中序','def walk(t):\n    if t == None:\n        return\n    walk(t.left)\n    print(t.value)\n    walk(t.right)\n\nroot = Tree(2, Tree(1), Tree(3))\nwalk(root)'],
 ['插入排序','a = [5, 2, 4, 1]\nfor i in range(1, len(a)):\n    v = a[i]\n    j = i - 1\n    while j >= 0 and a[j] > v:\n        a[j+1] = a[j]\n        j -= 1\n    a[j+1] = v\nprint(a)']
]
const variants={
  1:['去掉递归出口','    if n == 0:\n        return 1\n',''],
  2:['把 < 换成 ≤','i < len(a)','i <= len(a)'],
  3:['连内层一起复制','a.copy()','[a[0].copy(), a[1].copy()]']
}
function cellDiagram(d){
  const chip=box('node',small('#'+d.id),label(d.text))
  if('next' in d)return box('chain',chip,'→',d.next?cellDiagram(d.next):small('None'))
  const child=(side,node)=>box('twig',small(side),node?cellDiagram(node):small('None'))
  return box('tree',chip,d.left||d.right?box('fork',child('↙ 左',d.left),child('右 ↘',d.right)):null)
}
function program(raw){
  let index=raw?-1:0,source=raw||snippets[0][1],edits=[],frames=[],pos=0,running=null,alt=false
  const status=box(''),code=box('strip'),display=group(),vars=group(),output=tag('pre','note wrap'),stack=box(''),diagnostic=box('bad')
  const editor=tag('textarea','code');editor.spellcheck=false;editor.maxLength=6000;editor.autocapitalize='off';editor.setAttribute('aria-label','修改 Python 练习')
  const buttons=box('tools')
  const callTrace=box('bar calls',small('调用栈'),stack)
  const adapt=habitControl('code',['先看输出','从头执行','从头执行'],()=>{stop();jump(0)})
  const step=stepper(1,0,i=>{
    if(Math.abs(i-pos)===1)recordHabit('code',1)
    else if(i===frames.length-1&&i-pos>2)recordHabit('code',-1)
    adapt.refresh?.();stop();jump(i)
  })
  const end=button('看结果',()=>{stop();if(pos<frames.length-1)recordHabit('code',-1);adapt.refresh?.();jump(frames.length-1)},'minor')
  const play=button('播放',()=>{
    if(running){stop();return}
    if(pos===frames.length-1)jump(0,true)
    play.textContent='暂停'
    running=setInterval(()=>{if(pos+1>=frames.length){stop();return}jump(pos+1)},560)
  },'soft')
  function stop(){clearInterval(running);running=null;play.textContent='播放'}
  state.cleanup=stop
  const select=dropdown('代码示例',[...snippets.map(x=>x[0]),'自己的代码'],raw?snippets.length:0,n=>{
    stop()
    if(n===snippets.length){edit();return}
    index=n;alt=false;source=snippets[n][1];compile()
  })
  const runButton=button('生成时间轴',()=>{source=editor.value;index=-1;alt=false;select.selectedIndex=snippets.length;compile();cue(diagnostic.hidden&&!frames[0]?.error?'step':'error')},'primary')
  const change=button('修改代码',edit)
  const test=button('',()=>{
    alt=!alt
    const [,a,b]=variants[index]
    source=alt?snippets[index][1].replace(a,b):snippets[index][1]
    compile()
    if(alt&&frames.length)jump(frames.length-1)
  })
  const editPanel=group(editor,small('仅支持教学子集。每次最多 160 行、500 步、20 层调用，不支持导入模块、文件和网络。'),box('tools',button('取消',()=>{if(frames.length){editPanel.hidden=true;display.hidden=false;buttons.hidden=false;select.selectedIndex=index<0?snippets.length:index;diagnostic.hidden=true}else show('代码','')}),runButton))
  function edit(){
    stop();editor.value=source;display.hidden=true;editPanel.hidden=false;buttons.hidden=true
  }
  const restart=button('还原变量',()=>{const old=pos;compile();jump(old)})
  function compile(saved={}){
    stop();edits=saved.edits||[];frames=[];diagnostic.hidden=true
    test.hidden=!variants[index]
    if(variants[index])test.textContent=alt?'恢复原代码':variants[index][0]
    try{frames=Tracer.run(source,edits)}catch(e){
      diagnostic.hidden=false;diagnostic.textContent=e.message;edit()
      sayContext('未能解析的代码\n'+source.slice(0,2000)+'\n'+e.message)
      return
    }
    editPanel.hidden=true;buttons.hidden=false;display.hidden=false
    code.replaceChildren()
    source.split('\n').forEach((s,i)=>{
      const line=button('',()=>{
        stop()
        const matches=frames.flatMap((f,n)=>f.line===i?[n]:[])
        if(!matches.length){ask(s,source);return}
        jump(matches.find(n=>n>pos)??matches[0])
      },'line')
      line.append(tag('span','gutter',String(i+1)),s||' ')
      line.setAttribute('aria-label','第 '+(i+1)+' 行 '+s)
      code.append(line)
    })
    jump(saved.pos??(frames.length>3&&habitLevel('code')===0?frames.length-1:0),true)
  }
  function tweak(v){
    stop()
    const value=input('number',v.number);value.step='any';value.setAttribute('aria-label','新值')
    const warning=small('')
    const apply=button('从这里重跑',()=>{
      if(!value.value.trim()||!Number.isFinite(+value.value)||Math.abs(+value.value)>1e9){warning.textContent='请输入绝对值不超过十亿的数字';return}
      edits=edits.slice(0,pos+1)
      edits[pos]={...edits[pos],[v.name]:+value.value}
      frames=Tracer.run(source,edits)
      dismiss()
      jump(pos+1)
    },'primary')
    sheet('修改 '+v.name,small('在本行执行完后修改这个数。后续步骤会重算，之前的记录保留。'),value,warning,apply)
  }
  function jump(i,quiet=false){
    if(!frames.length)return
    const old=pos
    pos=clamp(i,0,frames.length-1)
    rememberStep({pos,edits,source:source===raw?undefined:source})
    const f=frames[pos],before=frames[pos-1]
    if(!quiet&&old!==pos)cue(f.error?'error':pos<old?'undo':pos===frames.length-1?'finish':'step')
    step.set(frames.length,pos)
    Array.from(code.children).forEach((l,n)=>{
      l.classList.toggle('live',n===f.line);l.classList.toggle('error',n===f.line&&!!f.error)
    })
    const live=code.children[f.line]
    if(live)code.scrollTop=Math.max(0,live.offsetTop-code.offsetTop-code.clientHeight/2)
    restart.hidden=!edits.some(Boolean)
    status.className=f.error?'bad':'note'
    status.textContent='第 '+(f.line+1)+' 行 · '+f.note+(edits[pos]?'，随后修改了 '+Object.entries(edits[pos]).map(([k,v])=>k+' = '+v).join('、'):'')
    vars.replaceChildren()
    f.vars.forEach(v=>{
      const last=before?.vars.find(x=>x.name===v.name),changed=v.label!==last?.label
      const row=box('var'+(changed?' changed':''))
      const editable=!f.error&&pos<frames.length-1&&!f.note.startsWith('返回 ')
      const control=v.number!==null&&editable?word(v.label,()=>tweak(v)):tag('span','mono',v.label)
      row.append(tag('b','mono',v.name),v.group?'　#'+v.group:'')
      if(v.values&&v.values.length){
        const arr=box('values')
        v.values.forEach((t,k)=>{
          const cell=editable&&Number.isFinite(Number(t))?word(t,()=>tweak({number:+t,name:v.name+'['+k+']'})):t
          arr.append(tag('span',last?.values?.[k]===t?'':'changed',small(k),cell))
        })
        row.append(arr)
      }else if(v.diagram){
        const picture=box('structure',cellDiagram(v.diagram))
        picture.setAttribute('aria-label',v.label);row.append(picture)
      }else row.append(' = ',control)
      vars.append(row)
    })
    if(!f.vars.length)vars.append(small('当前作用域还没有变量'))
    output.textContent=f.out||'还没有输出'
    stack.textContent=['主程序',...f.stack].join(' → ')
    callTrace.hidden=!f.stack.length
    const current=source.split('\n')[f.line]
    sayContext('Python 第 '+(f.line+1)+' 行 '+current+'\n'+f.note+'\n变量 '+f.vars.map(x=>x.name+'='+x.label).join(', ').slice(0,500)+'\n调用栈 '+stack.textContent.slice(0,240)+'\n'+source)
    if(pos===frames.length-1)stop()
  }
  const explain=button('问这一行',()=>{stop();ask(source.split('\n')[frames[pos].line])},'minor')
  code.style.maxHeight='285px';code.style.position='relative'
  display.append(code,step,box('tools',play,button('回到开头',()=>{stop();jump(0)}),restart,explain),status,
    label('当前变量'),vars,small('点带下划线的数字可以改值。# 编号相同表示指向同一对象。'),label('调用栈'),stack,label('输出'),output)
  buttons.append(change,test)
  const result=panel(box('bar',label('Python · 分步执行'),select),buttons,diagnostic,editPanel,display,
    accordion('支持哪些写法？',()=>textMath('整数和小数、简单字符串、列表和切片、赋值、比较、if / elif / else、for / while、break / continue、def 和递归、return、range、len、sum、abs、print、append、copy、pop。节点示例使用内置的 Node 和 Tree。\n\n这是一个教学解释器。数字使用双精度，列表最多 60 项。未覆盖完整 Python 的语法、类型、作用域和异常语义。')))
  if(state.saved.source)source=state.saved.source
  if(state.inline&&raw){
    select.hidden=true
    const header=result.firstChild
    header.append(buttons)
    header.classList.add('codehead')
    buttons.className='bar'
    code.style.maxHeight='222px'
    const controls=box('bar',play,restart,explain)
    const memory=box('summary',box('stack',small('变量 · 点数字可改'),vars),box('stack',small('输出'),output))
    display.replaceChildren(code,step,controls,status,memory,callTrace)
    result.lastChild.remove()
    result.append(accordion('查看原始代码',()=>tag('pre','note',raw)))
    try{Tracer.parse(source)}catch(_){return readCode('Python\n'+source)}
  }
  display.append(box("bar",end,adapt))
  compile(state.saved)
  return result
}
