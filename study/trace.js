// 教学用的 Python 子集。只解释下面列出的语法，不调用系统 Python 或 JS 求值器。
const Tracer = (() => {
  'use strict'
  function fail(msg) { throw new Error(msg) }
  const id = /^[a-zA-Z][a-zA-Z_0-9]*$/
  const keywords = new Set('import from with class lambda pass try except raise global nonlocal yield del async await'.split(' '))
  function tokens(line) {
    const re = /\s+|#[^\n]*|(?:\d+\.?\d*|\.\d+)|"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|[A-Za-z][A-Za-z_0-9]*|==|!=|<=|>=|\/\/|\*\*|[-+*/%]=|[-+*/%<>()[\].,:=]/gy
    const out = []
    let j = 0
    while (j < line.length) {
      const hit = re.exec(line)
      if (!hit) fail('不认识这里的写法：' + line.slice(j,j+18))
      const t = hit[0]
      if (keywords.has(t)) fail('练习环境不支持 ' + t)
      if (!/^[\s#]/.test(t)) out.push(t)
      j = re.lastIndex
    }
    return out
  }
  function parse(source) {
    if (source.length > 6000) fail('代码限 6000 字')
    const raw = source.replace(/\r/g,'').split('\n')
    if (raw.length > 160) fail('最多 160 行')
    let lines=[], line=0, pos=0
    try {
      raw.forEach((s,n)=>{
        line=n+1
        if (s.includes('\t')) fail('请用空格缩进')
        const t=tokens(s)
        if (t.length>120) fail('这一行太长了')
        if (t.length) lines.push({t,n,indent:s.length-s.trimStart().length})
      })
      function block(indent,depth) {
        if (depth>16) fail('嵌套太深了')
        const out=[]
        while (pos<lines.length&&lines[pos].indent>=indent) {
          const item=lines[pos++], t=item.t.slice()
          line=item.n+1
          if (item.indent!==indent) fail('请检查缩进')
          const take=v=>{if (t[0]===v){t.shift();return true}return false}
          const want=v=>{if (!take(v)) fail('这里需要 '+v)}
          const name=()=>{const a=t.shift();if (!a||!id.test(a)) fail('需要变量名');return a}
          function seq(end,read) {
            const list=[]
            while(!take(end)){
              list.push(read())
              if (take(end)) break
              want(',')
            }
            return list
          }
          function expr(min=0){
            let a
            if (take('(')){a=expr();want(')')}
            else if(take('['))a=['list',seq(']',()=>expr())]
            else if (take('-'))a=['neg',expr(7)]
            else if (take('not'))a=['not',expr(3)]
            else if(t[0]&&/^['"]/.test(t[0]))a=['val',t.shift().slice(1,-1).replace(/\\n/g,'\n').replace(/\\(['"\\])/g,'$1')]
            else if(t[0]&&!isNaN(+t[0]))a=['val',+t.shift()]
            else if(take('True'))a=['val',true]
            else if(take('False'))a=['val',false]
            else if(take('None'))a=['val',null]
            else a=['var',name()]
            while(t.length){
              if(take('[')){
                const index=t[0]===':'?null:expr()
                if(take(':'))a=['slice',a,index,t[0]===']'?null:expr()]
                else a=['index',a,index]
                want(']')
              }else if(take('.'))a=['field',a,name()]
              else if(take('('))a=['call',a,seq(')',()=>expr())]
              else {
                const op=t[0],prec=[['or'],['and'],[],['==','!=','>','<','>=','<='],['+','-'],['*','%','/','//'],[],['**']].findIndex(g=>g.includes(op))+1
                if (!prec||prec<min) break
                if(prec===4&&a[0]==='op'&&['==','!=','>','<','>=','<='].includes(a[1])) fail('请把连续比较拆成两个条件')
                t.shift()
                a=['op',op,a,expr(prec+(op==='**'?0:1))]
              }
            }
            return a
          }
          let kind=t[0],body=false
          if(['if','elif','while','else','for','def'].includes(kind)){
            t.shift();body=true
            if(kind==='def'){item.key=name();want('(');item.params=seq(')',name)}
            else if(kind!=='else'){if(kind==='for'){item.key=name();want('in')}item.value=expr()}
            want(':')
          }else if(take('return'))item.value=t.length?expr():['val',null]
          else if(!take('break')&&!take('continue')){
            const lhs=expr()
            if(['=','+=','-=','*=','/=','%='].includes(t[0])){
              item.target=lhs;item.op=t.shift();kind='set';item.value=expr()
            }else{kind='expr';item.value=lhs}
          }
          if(t.length)fail('暂不支持这里的语法：'+t.join(' ').slice(0,32))
          if(body){
            if(pos===lines.length||lines[pos].indent<=indent)fail('下一行需要缩进')
            item.body=block(lines[pos].indent,depth+1)
          }
          item.kind=kind
          if(kind==='else'||kind==='elif'){
            const head=out[out.length-1]
            if(!head||head.kind!=='if'||head.tail?.at(-1)?.kind==='else')fail('这里缺少 if')
            ;(head.tail||(head.tail=[])).push(item)
          }else out.push(item)
        }
        return out
      }
      return block(0,0)
    }catch(e){fail('第 '+line+' 行 · '+e.message)}
  }
  const numeric=x=>{if(typeof x!=='number'||!Number.isFinite(x)||Math.abs(x)>Number.MAX_SAFE_INTEGER)fail('仅支持有限数和安全范围内的整数');return x}
  const numInt=x=>{if(!Number.isInteger(numeric(x)))fail('需要整数');return x}
  const array=a=>{if(!Array.isArray(a))fail('需要列表');return a}
  const truth=x=>Array.isArray(x)?x.length>0:!!x
  function binary(op,x,y){
    if(op==='=='||op==='!='){
      const equal=Array.isArray(x)&&Array.isArray(y)?display(x)===display(y):x===y
      return op==='=='?equal:!equal
    }
    if(op==='+'&&typeof x==='string'&&typeof y==='string'){
      if(x.length+y.length>500)fail('字符串过长')
      return x+y
    }
    if(op==='+'&&Array.isArray(x)&&Array.isArray(y)){
      if(x.length+y.length>60)fail('列表最多 60 项')
      return x.concat(y)
    }
    numeric(x);numeric(y)
    if(['%','/','//'].includes(op)&&!y)fail('不能除以 0')
    switch(op){
      case '>':return x>y
      case '<':return x<y
      case '>=':return x>=y
      case '<=':return x<=y
      case '+':return numeric(x+y)
      case '-':return numeric(x-y)
      case '*':return numeric(x*y)
      case '/':return numeric(x/y)
      case '//':return numeric(Math.floor(x/y))
      case '%':return numeric(x-Math.floor(x/y)*y)
      case '**':return numeric(Math.pow(x,y))
    }
    fail('未知运算符')
  }
  class Cell {
    constructor(tree,args){
      if(args.length<1||args.length>(tree?3:2)) fail('节点参数数量不对')
      this.value=args[0]
      if(tree){this.left=args[1]??null;this.right=args[2]??null}
      else this.next=args[1]??null
    }
  }
  function display(x){
    let room=120
    function repr(v,d){
      if(--room<0||d>14)fail('数据过大、嵌套太深或存在循环引用')
      if(Array.isArray(v))return '['+v.map(n=>repr(n,d+1)).join(', ')+']'
      if(v instanceof Cell)return 'left' in v?'('+repr(v.left,d+1)+' ← '+repr(v.value,d+1)+' → '+repr(v.right,d+1)+')':repr(v.value,d+1)+' → '+repr(v.next,d+1)
      return v===null?'None':v===true?'True':v===false?'False':typeof v==='string'?JSON.stringify(v):String(v)
    }
    const result=repr(x,0)
    if(result.length>1200)fail('对象太大，试着缩小输入')
    return result
  }
  function run(source,edits=[]){
    let frames=[],output=[],stack=[],ops=0,bytes=0,at=0
    const functions=new Map(),globalEnv=new Map()
    const tick=()=>{if(++ops>20000)fail('操作过多，试着减小输入')}
    function index(a,i){
      if(typeof a!=='string')array(a)
      const n=numInt(i)<0?a.length+i:i
      if(n<0||n>=a.length)fail('IndexError · 下标 '+i+' 超出长度 '+a.length)
      return n
    }
    function frame(node,note,env){
      at=node.n
      if(frames.length>=500)fail('达到 500 步上限，检查循环条件')
      const patches=edits[frames.length]
      if(patches)for(const [k,v] of Object.entries(patches)){
        if(typeof v!=='number')continue
        const member=/^([a-zA-Z][a-zA-Z_0-9]*)\[(\d+)\]$/.exec(k)
        if(member){
          const a=env.get(member[1]),i=+member[2]
          if(Array.isArray(a)&&typeof a[i]==='number')a[i]=numeric(v)
        }else if(typeof env.get(k)==='number')env.set(k,numeric(v))
      }
      const ref=new Map()
      function group(v){
        if(!v||typeof v!=='object')return null
        if(!ref.has(v))ref.set(v,ref.size+1)
        return ref.get(v)
      }
      function diagram(v){
        if(!(v instanceof Cell))return null
        const d={id:group(v),text:display(v.value)}
        if('left' in v){d.left=diagram(v.left);d.right=diagram(v.right)}
        else d.next=diagram(v.next)
        return d
      }
      const vars=Array.from(env,([name,v])=>{
        const label=display(v)
        return {name,label,group:group(v),diagram:diagram(v),number:typeof v==='number'?v:null,values:Array.isArray(v)?v.map(display):null}
      })
      const f={line:node.n,note,vars,stack:stack.slice(),out:output.join('\n')}
      bytes+=JSON.stringify(f).length
      if(bytes>1200000)fail('记录太长，试着缩小输入')
      frames.push(f)
    }
    function call(target,args,env,node){
      if(target[0]==='field'){
        const a=array(evaluate(target[1],env,node))
        if(target[2]==='append'&&args.length===1){if(a.length>=60)fail('列表最多 60 项');a.push(args[0]);return null}
        if(target[2]==='pop'&&args.length<=1)return a.splice(index(a,args.length?args[0]:-1),1)[0]
        if(target[2]==='copy'&&!args.length)return a.slice()
        fail('列表只支持 append、pop、copy')
      }
      if(target[0]!=='var')fail('不能调用这个对象')
      const name=target[1]
      if(name==='range'&&args.length>0&&args.length<4){
        args.forEach(numInt)
        let [start,end,step=1]=args.length===1?[0,args[0]]:args
        if(!step)fail('步长不能是 0')
        const xs=[]
        for(let i=start;step>0?i<end:i>end;i+=step){
          if(xs.length>=60)fail('range 最多 60 项')
          xs.push(i)
        }
        return xs
      }
      if(name==='len'&&args.length===1)return typeof args[0]==='string'?Array.from(args[0]).length:array(args[0]).length
      if(name==='print'){
        output.push(args.map(v=>typeof v==='string'?v:display(v)).join(' '))
        if(output.join('\n').length>4000)fail('输出超过 4000 字')
        return null
      }
      if(name==='Node'||name==='Tree')return new Cell(name==='Tree',args)
      if(name==='abs'&&args.length===1)return Math.abs(numeric(args[0]))
      if(name==='sum'&&args.length===1)return array(args[0]).reduce((a,b)=>binary('+',a,b),0)
      const fn=functions.get(name)
      if(!fn||fn.params.length!==args.length)fail('不支持的函数或参数不匹配：'+name)
      if(stack.length>=20)fail('达到 20 层调用上限，检查递归出口')
      const local=new Map(fn.params.map((p,i)=>[p,args[i]]))
      stack.push(name+'('+args.map(display).join(', ').slice(0,80)+')')
      frame(fn,'进入 '+name,local)
      const res=execute(fn.body,local,0)
      stack.pop();at=node.n
      return res?res.value:null
    }
    function field(o,k){
      if(!(o instanceof Cell)||!Object.prototype.hasOwnProperty.call(o,k))fail('只能读取节点的 value、next、left 或 right')
      return o[k]
    }
    function evaluate(t,env,node){
      tick()
      const [kind,a,b,c]=t
      const ev=x=>evaluate(x,env,node)
      switch(kind){
        case 'var':
          if(env.has(a))return env.get(a)
          if(globalEnv.has(a))return globalEnv.get(a)
          fail('变量未定义：'+a)
        case 'val':return typeof a==='number'?numeric(a):a
        case 'list':return a.map(ev)
        case 'index':{let v=ev(a);if(typeof v==='string')v=Array.from(v);return v[index(v,ev(b))]}
        case 'slice':return array(ev(a)).slice(b?numInt(ev(b)):0,c?numInt(ev(c)):undefined)
        case 'field':return field(ev(a),b)
        case 'neg':return -numeric(ev(a))
        case 'not':return !truth(ev(a))
        case 'call':return call(a,b.map(ev),env,node)
        case 'op':{
          const x=ev(b)
          if(a==='and')return truth(x)?ev(c):x
          if(a==='or')return truth(x)?x:ev(c)
          return binary(a,x,ev(c))
        }
      }
    }
    function execute(body,env,loop){
      for(const node of body){
        tick();at=node.n
        const ev=v=>evaluate(v,env,node)
        const stamp=note=>frame(node,note,env)
        switch(node.kind){
          case 'def':{
            if(env!==globalEnv)fail('请把函数放到最外层')
            functions.set(node.key,node);stamp('定义 '+node.key);break
          }
          case 'expr':ev(node.value);stamp('执行');break
          case 'set':{
            const [kind,a,b]=node.target
            const v=node.op==='='?ev(node.value):binary(node.op[0],ev(node.target),ev(node.value))
            if(kind==='var')env.set(a,v)
            else if(kind==='index'){const arr=array(ev(a));arr[index(arr,ev(b))]=v}
            else if(kind==='field'){const o=ev(a);field(o,b);o[b]=v}
            else fail('不能给这里赋值')
            stamp(kind==='var'?a+' ← '+display(v).slice(0,80):'更新元素')
            break
          }
          case 'if':{
            for(const clause of [node,...(node.tail||[])]){
              at=clause.n
              const yes=clause.kind==='else'||truth(evaluate(clause.value,env,clause))
              frame(clause,yes?'条件成立，进入分支':'条件不成立',env)
              if(yes){const r=execute(clause.body,env,loop);if(r)return r;break}
            }
            break
          }
          case 'for':
          case 'while':{
            const seq=node.kind==='for'?array(ev(node.value)):null
            let j=0
            for(;;){
              at=node.n;tick()
              if(seq?j>=seq.length:!truth(ev(node.value))){stamp('循环结束');break}
              if(seq)env.set(node.key,seq[j])
              stamp('第 '+(++j)+' 轮')
              const r=execute(node.body,env,loop+1)
              if(r?.kind==='return')return r
              if(r?.kind==='break')break
            }
            break
          }
          case 'return':{
            if(!stack.length)fail('return 需要写在函数里')
            const value=ev(node.value);stamp('返回 '+display(value).slice(0,80));return {kind:'return',value}
          }
          case 'break':case 'continue':
            if(!loop)fail('应在循环内使用')
            stamp(node.kind);return {kind:node.kind}
        }
      }
    }
    const body=parse(source)
    try{execute(body,globalEnv,0)}
    catch(e){frames.push({line:at,error:true,note:e.message,stack:stack.slice(),vars:frames.at(-1)?.vars||[],out:output.join('\n')})}
    if(!frames.length)fail('请先写一行代码')
    return frames
  }
  return {run,parse}
})()
if(typeof module!=='undefined')module.exports=Tracer
