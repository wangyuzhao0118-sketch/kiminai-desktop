// Only promote bounded, unambiguous numeric environments. Surrounding equations remain intact.
function matrixFormula(tex){
  const env=/\\begin\{([pbv]?matrix|smallmatrix|array)\}\s*(?:\{([clr| ]+)\})?([\s\S]*?)\\end\{\1\}/g
  try{
    const found=[...tex.matchAll(env)]
    if(!found.length||found.length>2)return
    const values=found.map(([,kind,align,body])=>{
      const rows=body.trim().replace(/\\\\$/,'').split(/\\\\/).map(row=>row.split('&').map(x=>x.trim()
        .replace(/^([+-]?)\\[dt]?frac\{(-?\d+)\}\{(\d+)\}$/,'$1$2/$3')))
      const a=Matrices.read(rows)
      let mode=kind==='vmatrix'?'行列式':'矩阵',cut
      if(align?.includes('|')){
        const parts=align.replace(/\s/g,'').split('|')
        if(parts.length!==2||!parts[0]||!parts[1]||parts.join('').length!==a[0].length)throw Error()
        cut=parts[0].length;mode='增广'
      }
      return {a,mode,cut}
    })
    const first=found[0],after=tex.slice(first.index+first[0].length).trim()
    let {a,mode,cut}=values[0]
    if(values.length===2){
      const between=tex.slice(first.index+first[0].length,found[1].index).trim()
      if(!/^(?:\\times|\\cdot|×)?$/.test(between)||values.some(x=>x.mode!=='矩阵')||a[0].length!==values[1].a.length)return
      return {a,b:values[1].a,mode:'乘法'}
    }
    if(mode==='矩阵'){
      if(/^\^(?:T|\{(?:T|\\top|\\mathrm\{T\})\}|\\top)/.test(after))mode='转置'
      else if(/^\^\{-1\}/.test(after))mode='求逆'
      else if(/\\det\s*$/.test(tex.slice(0,first.index)))mode='行列式'
    }
    if(['求逆','行列式'].includes(mode)&&a.length!==a[0].length)return
    return {a,mode,cut}
  }catch(_){return null}
}

function matrix(raw,source){
  const M=Matrices
  let original=source
  try{
    if(!original){
      const lines=(raw.trim()||'[[1,2,3],[4,5,6]]\n[[2,3],[1,4],[3,2]]').split(/\r?\n/).map(s=>s.trim())
      let mode=lines[0].startsWith('[')?lines.length===2?'乘法':'矩阵':lines.shift()
      if(['特征向量','变换'].includes(mode))mode='特征值'
      if(!lines.length||lines.length>2)throw Error()
      const [a,b]=lines.map(s=>M.read(JSON.parse(s)))
      if(b&&a[0].length!==b.length)throw Error()
      original={a,b,mode}
    }
  }catch(_){return invalid(raw,'请检查矩阵的行列数和相乘顺序。每个矩阵占一行，最多 5 × 5。')}
  let saved=state.saved||{}
  const {a,b}=original,rows=a.length,cols=a[0].length
  const options=['矩阵',...(b?['乘法','代码']:[]),'转置','消元',...(cols>1?['增广']:[]),
    ...(rows===cols?['行列式','求逆']:[]),...(rows===2&&cols===2?['特征值']:[]),...(rows>1&&cols>1?['分块']:[])]
  if(!options.includes(original.mode)||Boolean(b)!==['乘法','代码'].includes(original.mode))return invalid(raw,'请检查操作所需的行列数。求逆与行列式需要方阵，特征值图需要 2 × 2 矩阵。')
  const names={'矩阵':'读矩阵','特征值':'特征值与变换','增广':'增广消元','代码':'代码联动'}
  const int=(v,max,d=0)=>Number.isInteger(v)&&v>=0&&v<max?v:d
  function restore(data,base){
    if(!base)return
    if(data)try{
      const v=M.read(data)
      if(v.length===base.length&&v[0].length===base[0].length)return v
    }catch(_){}
    return base.map(r=>r.slice())
  }
  let A=restore(saved.A,a),B=restore(saved.B,b)
  let mode=options.includes(saved.mode)?saved.mode:original.mode
  let i=int(saved.i,rows,b?Math.min(1,rows-1):0),j=int(saved.j,b?B[0].length:cols)
  let k=int(saved.k,cols,mode==='代码'?0:Math.min(1,cols-1)),swap=saved.swap===true
  let which=b&&mode==='矩阵'&&saved.which==='B'?'B':'A'
  let row=int(saved.row,which==='B'?B.length:rows),col=int(saved.col,which==='B'?B[0].length:cols)
  const split=()=>original.cut||(mode==='增广'?cols-1:Math.max(1,Math.floor(cols/2)))
  let cut=int(saved.cut,cols)||split(),line=int(saved.line,rows)||Math.max(1,Math.floor(rows/2))
  let at=int(saved.at,1000,mode==='特征值'?20:0),manual=Array.isArray(saved.manual)?saved.manual.slice(0,12):[]
  let vector=Array.isArray(saved.vector)&&saved.vector.length===2&&saved.vector.every(x=>Number.isFinite(x)&&Math.abs(x)<=4)?saved.vector:[1.5,1]
  let timer=null,tick=null,playing=null
  const root=panel(),stage=group(),editBox=box('mx-edit'),bar=box('mx-bar')
  root.classList.add('mx')
  const follow=button('局部追问',()=>{stop();matrixAsk(state.context)},'soft mx-ask')
  const edit=button('改数',()=>{
    stop();editBox.hidden=!editBox.hidden;edit.textContent=editBox.hidden?'改数':'收起';editor()
  },'minor')
  const reset=button('还原',()=>{
    cue('undo')
    A=restore(null,a);B=restore(null,b);i=b?Math.min(1,rows-1):0;j=0;k=Math.min(1,cols-1);swap=false
    vector=[1.5,1];row=col=0;at=mode==='特征值'?20:0;which='A';manual=[]
    cut=split();line=Math.max(1,Math.floor(rows/2));render()
  },'minor')
  editBox.hidden=true
  const menu=dropdown('矩阵操作',options.map(x=>names[x]||x),options.indexOf(mode),n=>choose(options[n]))
  const shortcut=button('',()=>choose(b?(mode==='乘法'?'代码':'乘法'):(mode==='消元'?'矩阵':'消元')),'minor')
  bar.append(menu,shortcut,box('grow'),edit,reset)
  root.append(bar,editBox,stage)
  const hint=small('')
  root.append(box('bar mx-caption',hint,follow))
  function stop(){
    clearInterval(timer);timer=null
    if(playing){playing.textContent='播放';playing.setAttribute('aria-pressed','false')}
  }
  const pauseHidden=()=>{if(document.hidden)stop()}
  document.addEventListener('visibilitychange',pauseHidden)
  state.cleanup=()=>{stop();document.removeEventListener('visibilitychange',pauseHidden)}
  function save(detail,tip,picked=null){
    hint.textContent=tip
    sayContext((detail+'\n当前 A='+JSON.stringify(A)+(B?' B='+JSON.stringify(B):'')+(source?'\n公式 '+raw:'')).slice(0,2450))
    rememberStep({mode,i,j,k,swap,row,col,which,cut,line,at,manual,vector,A,B,picked})
  }
  function choose(next){
    if(mode===next)return
    cue('paper')
    if(which==='B'){row=0;col=0}
    mode=next;at=next==='特征值'?20:0;manual=[];swap=false;which='A';cut=split()
    if(mode==='代码')at=(i*B[0].length+j)*(cols+1)+k
    render()
  }
  function editor(){
    if(editBox.hidden)return
    const warning=small('支持整数、小数和分数，如 −2/3')
    const grids=box('matgroup')
    for(const [id,mat] of [['A',A],['B',B]]){
      if(!mat)continue
      const g=box('mat')
      g.style.gridTemplateColumns='repeat('+mat[0].length+',auto)'
      mat.forEach((r,y)=>r.forEach((x,z)=>{
        const field=input('text',String(x))
        field.setAttribute('aria-label','修改 '+pos(id,y,z));field.maxLength=12
        field.onfocus=()=>{stop();field.select()}
        field.oninput=()=>{
          try{
            mat[y][z]=M.parse(field.value);at=mode==='特征值'?20:0;manual=[];swap=false
            field.removeAttribute('aria-invalid')
            warning.textContent='修改已即时生效，点「还原」可回到原题'
            render(false)
          }catch(e){field.setAttribute('aria-invalid','true');warning.textContent=e.message+'，暂用上一次有效值'}
        }
        field.onblur=()=>{field.value=String(mat[y][z]);field.removeAttribute('aria-invalid');warning.textContent='支持整数、小数和分数，如 −2/3'}
        g.append(field)
      }))
      grids.append(box('matbox',small(id),g))
    }
    editBox.replaceChildren(grids,warning)
  }
  function timeline(n,index,select,sound=()=>null){
    function advance(to){
      const before=index
      select(to)
      if(index===before)return
      if(index<before){cue('undo');return}
      const step=sound(index)
      cue(step==='error'?'error':index===n-1&&mode!=='乘法'?'finish':
        step||(mode==='特征值'?null:'step'))
    }
    const go=value=>{stop();advance(clamp(value,0,n-1))}
    const steps=stepper(n,index,go)
    playing=button('播放',()=>{
      if(timer){stop();return}
      if(index===n-1)select(0)
      cue(sound(index)||'step')
      playing.textContent='暂停';playing.setAttribute('aria-pressed','true')
      timer=setInterval(()=>{
        if(!root.isConnected||document.hidden||index>=n-1){stop();return}
        advance(index+1)
        if(index===n-1)stop()
      },mode==='代码'?650:mode==='特征值'?90:1150)
    },'soft')
    playing.disabled=n<2
    steps.prepend(playing)
    tick=(v,total=n)=>{n=total;index=v;steps.set(n,v);playing.disabled=n<2}
    return steps
  }
  const pos=(id,r,c)=>id+' 第 '+(r+1)+' 行第 '+(c+1)+' 列'
  const named=(id,m)=>id+'  ·  '+m.length+' × '+m[0].length
  const num=x=>+x<0?'('+String(x)+')':String(x)
  function grid(m,id,pick,config={}){
    const g=box('mat'),cells=[]
    g.style.gridTemplateColumns='repeat('+m[0].length+',auto)'
    if(config.det)g.classList.add('mx-det')
    m.forEach((rr,r)=>rr.forEach((v,c)=>{
      const act=()=>{stop();cue('glass');pick?.(r,c)}
      const cell=pick?button('',act):tag('span')
      if(config.preview){
        cell.onpointerenter=e=>{if(e.pointerType==='mouse'&&!timer)pick(r,c)}
        cell.onfocus=()=>{stop();pick(r,c)}
      }
      if(c===config.cut)cell.dataset.cut='yes'
      if(r===config.line)cell.dataset.line='yes'
      cells.push({cell,r,c});g.append(cell)
    }))
    const el=box('matbox',small(config.name||named(id,m)),g)
    el.dataset.matrix=id
    el.paint=(style=()=>'',value=(r,c)=>m[r][c])=>{
      for(const {cell,r,c} of cells){
        const text=String(value(r,c)),cls=style(r,c)
        if(cell.textContent!==text){cell.textContent=text;cell.setAttribute('aria-label',pos(id,r,c)+' '+text)}
        if(cell.className!==cls)cell.className=cls
        if(pick)cell.setAttribute('aria-pressed',String(cls.includes('picked')||cls.includes('focus')))
      }
    }
    el.paint()
    return el
  }
  function render(redrawInputs=true){
    stop();stage.replaceChildren();tick=playing=null
    if(redrawInputs)editor()
    menu.selectedIndex=options.indexOf(mode)
    shortcut.textContent=b?(mode==='乘法'?'代码联动':'乘法'):(mode==='消元'?'读矩阵':'消元')
    if(mode==='乘法'||mode==='代码')product(mode==='代码')
    else if(mode==='增广'||mode==='消元'||mode==='求逆')eliminate()
    else if(mode==='转置')transpose()
    else if(mode==='行列式')determinant()
    else if(mode==='特征值')geometry()
    else inspect()
  }
  function inspect(){
    const blocks=mode==='分块'
    const pick=id=>(r,c)=>{which=id;row=r;col=c;draw()}
    const left=grid(A,'A',pick('A'))
    const right=!blocks&&B?grid(B,'B',pick('B')):null
    if(!right)which='A'
    const mats=box('matgroup',left,right),desc=box('note')
    if(!(which==='A'?A:B)[row]?.[col])row=col=0
    function draw(){
      const block=(r,c)=>1+Number(r>=line)*2+Number(c>=cut)
      const show=id=>(r,c)=>which!==id?'':r===row&&c===col?'picked':blocks?block(r,c)===block(row,col)?'row':'':r===row?'row':c===col?'col':''
      left.paint(show('A'));right?.paint(show('B'))
      if(blocks)left.querySelectorAll('.mat button').forEach((e,n)=>{
        e.toggleAttribute('data-cut',n%cols===cut)
        e.toggleAttribute('data-line',Math.floor(n/cols)===line)
      })
      const mat=which==='A'?A:B
      const detail=pos(which,row,col)+' = '+String(mat[row][col])+(blocks?'，位于'+['','左上','右上','左下','右下'][block(row,col)]+'块，分界在第 '+line+' 行、第 '+cut+' 列后。':'，代码下标为 '+which+'['+row+']['+col+']。')
      desc.textContent=detail
      save(detail,blocks?'移动分界，点格子看它属于哪一块':'点一个元素，查看行列和代码下标')
    }
    stage.append(mats,desc)
    if(blocks)stage.append(slider('行分界',1,rows-1,line,1,v=>{line=v;draw()}),slider('列分界',1,cols-1,cut,1,v=>{cut=v;draw()}))
    draw()
  }
  function product(trace){
    const C=M.multiply(A,B),width=C[0].length,stride=cols+1
    const left=grid(A,'A',(r,c)=>jump(r,j,c))
    const right=grid(B,'B',(r,c)=>jump(i,c,r))
    const result=grid(C,'C',(r,c)=>jump(r,c,k),{preview:!trace})
    const factors=box('factor'),running=box('insight'),explain=p(),desc=box('mx-desc')
    const access=word('',()=>{stop();swap=!swap;draw();cue(swap?'error':'undo')})
    const script=box('mx-code'),program=[
      'C = [[0] * '+width+' for _ in range('+rows+')]',
      'for i in range('+rows+'):',
      '    for j in range('+width+'):',
      '        s = 0',
      '        for k in range('+cols+'):',
      '            s += A[i][k] * B[k][j]',
      '        C[i][j] = s'
    ]
    if(trace){
      swap=false
      program.forEach((line,n)=>{
        const el=button(line,()=>{stop();cue('step');seek(n<=1?0:n===2?i*width*stride:n===3?(i*width+j)*stride:n===6?(i*width+j)*stride+cols:(i*width+j)*stride+k)})
        el.title=n===6?'跳到写入结果':'定位这段循环'
        script.append(el)
      })
    }else script.append(p('s += A[i][k] * ',access))
    const total=rows*width*stride
    function jump(r,c,l){
      i=r;j=c;k=l
      if(trace)seek((i*width+j)*stride+k);else draw()
    }
    function seek(n){
      if(trace){
        at=clamp(n,0,total-1);i=Math.floor(at/stride/width);j=Math.floor(at/stride)%width;k=Math.min(at%stride,cols-1)
      }else k=n
      draw()
    }
    function productCue(n){
      if(trace&&n%stride===cols)return 'write'
      if(swap&&(!B[j]||k>=B[j].length))return 'error'
      return !trace&&k===cols-1?'write':'sum'+k
    }
    const steps=timeline(trace?total:cols,trace?int(at,total):k,seek,productCue)
    function draw(){
      const write=trace&&at%stride===cols
      tick(trace?at:k)
      let sum=M.O,before=M.O,err=-1
      for(let l=0;l<=k;l++){
        const term=swap?B[j]?.[l]:B[l][j]
        if(!term){err=l;break}
        before=sum;sum=sum.add(A[i][l].mul(term))
      }
      left.paint((r,c)=>r!==i?'':c===k&&!write?'row focus':'row')
      right.paint((r,c)=>swap&&j!==k&&r===j&&c===k?'miss':c!==j?'':r===k&&!write?'col focus':'col')
      const current=i*width+j
      result.paint((r,c)=>r===i&&c===j?'picked':trace&&r*width+c>=current?'mx-future':'',
        (r,c)=>!trace||r*width+c<current||(r*width+c===current&&write)?C[r][c]:'·')
      desc.replaceChildren(label('C['+i+']['+j+']'),tag('span','mx-a',' A 第 '+(i+1)+' 行 '),' × ',tag('span','mx-b',' B 第 '+(j+1)+' 列'))
      factors.replaceChildren()
      B.forEach((row,l)=>{
        if(l)factors.append('+')
        const term=button('',()=>{stop();jump(i,j,l);cue(productCue(at))},!write&&k===l?'on':'')
        term.append(tag('span','a',num(A[i][l])),'×',tag('span','b',num(row[j])))
        factors.append(term)
      })
      factors.append('= ',label(String(C[i][j])))
      const read=swap?'B[j][k]':'B[k][j]'
      access.textContent=read
      running.className=swap?'bad':'insight'
      running.textContent=err>=0?'IndexError · 第 '+(err+1)+' 轮访问 B['+j+']['+err+'] 越界，无法写入 C。':
        write?'C['+i+']['+j+'] ← '+String(sum)+'　写入结果'+(at===total-1?'，计算完成。':''):
        'k = '+k+'　s = '+String(before)+' + '+num(A[i][k])+' × '+num(swap?B[j][k]:B[k][j])+' = '+String(sum)
      if(trace){
        Array.from(script.children).forEach((node,n)=>node.classList.toggle('mx-live',n===(write?6:5)))
        explain.textContent='i = '+i+'　 j = '+j+'　 k = '+k+'　 · 表示尚未写入'
      }else explain.textContent=swap?'正在试错。算式保留正确结果，点 B[j][k] 恢复。':'点 B[k][j] 交换下标，试试看会发生什么。'
      save('矩阵'+mode+'，'+pos('C',i,j)+'，i='+i+' j='+j+' k='+k+'，'+(write?'C[i][j] = s':'s += A[i][k] * '+read)+'。'+running.textContent+
        '\n正确点积 '+B.map((r,l)=>num(A[i][l])+' × '+num(r[j])).join(' + ')+' = '+String(C[i][j])+
        (trace?'\n当前 C = '+JSON.stringify(C.map((row,r)=>row.map((x,c)=>r*width+c<current||write&&r*width+c===current?x:'待写入'))):''),
        trace?'每轮累加一次，最后写入 C':'选 C 看行与列，点乘积看对应项')
    }
    stage.append(desc,box('matgroup',left,'×',right,'=',result),factors)
    if(trace)stage.append(script,explain,running,steps)
    else stage.append(running,steps,script,explain)
    explain.className='hint'
    seek(trace?int(at,total):k)
  }
  function transpose(){
    const T=M.transpose(A),total=rows*cols
    const left=grid(A,'A',(r,c)=>draw(r*cols+c))
    const right=grid(T,'Aᵀ',(r,c)=>draw(c*cols+r))
    const desc=box('insight')
    function draw(n){
      tick(at=n)
      const r=Math.floor(n/cols),c=n%cols
      left.paint((y,x)=>y===r?x===c?'picked':'row':'')
      right.paint((y,x)=>x===r?y===c?'picked':'col':'',(y,x)=>x*cols+y<=at?T[y][x]:'·')
      desc.textContent=pos('A',r,c)+' → '+pos('Aᵀ',c,r)+'，值为 '+String(A[r][c])
      save('转置。'+desc.textContent+'。已移动 '+(at+1)+' 个元素。','点任一格，看行和列如何互换')
    }
    stage.append(box('matgroup',left,'→',right),desc,timeline(total,int(at,total),draw))
    draw(int(at,total))
  }
  function eliminate(){
    let plan
    try{plan=M.reduce(A,mode,manual,cut)}catch(_){manual=[];plan=M.reduce(A,mode,manual,cut)}
    const inverse=mode==='求逆',aug=mode==='增广'
    const title=box('mx-desc'),desc=box('insight'),history=box('matgroup'),detail=small('')
    let picked=saved.mode===mode&&Array.isArray(saved.picked)&&saved.picked.length===2&&
      saved.picked.every(Number.isInteger)&&plan.steps[at]?.m[saved.picked[0]]?.[saved.picked[1]]?saved.picked:null
    const steps=timeline(plan.steps.length,int(at,plan.steps.length),n=>{picked=null;draw(n)},n=>{
      if(n===plan.steps.length-1&&/无解|不可逆/.test(plan.end))return 'error'
      return plan.steps[n]?.op?.kind==='换行'?'swap':'row'
    })
    function draw(n){
      const step=plan.steps[n],before=plan.steps[Math.max(0,n-1)]
      tick(at=n,plan.steps.length)
      const config={cut:inverse||aug?plan.cols:null}
      const after=grid(step.m,'当前矩阵',(r,c)=>{picked=[r,c];draw(at)},{...config,name:inverse?'[ A  |  I ]  ·  第 '+n+' 步':n?'变换后':'初始矩阵'})
      history.replaceChildren()
      if(n){
        const last=grid(before.m,'上一步',null,{...config,name:'变换前'})
        last.paint((r,c)=>r===step.i?'row':r===step.j?'col':'')
        history.append(last,'→')
      }
      after.paint((r,c)=>picked&&picked[0]===r&&picked[1]===c?'picked':r===step.i?(c===step.col?'row focus':'row'):r===step.j?'col':'')
      history.append(after)
      title.textContent=step.title
      desc.textContent=(step.why||'')+(n===plan.steps.length-1?'　'+plan.end:n?'':'选择下一步，观察哪一行发生变化。')
      detail.textContent=picked?pos('当前矩阵',...picked)+' = '+String(step.m[picked[0]][picked[1]]):''
      detail.hidden=!picked
      save(mode+'，第 '+n+' 步，'+step.title+'。'+desc.textContent+' '+detail.textContent+
        '\n变换前 '+JSON.stringify(before.m)+'\n变换后 '+JSON.stringify(step.m)+(aug||inverse?'，第 '+plan.cols+' 列后是分界线。':''),'点格子可带着当前行变换追问',picked)
    }
    const rowsList=A.map((_,i)=>'R'+(i+1))
    let kind=rows>1?'加倍行':'倍乘',dest=rows>1?1:0,src=0
    const factor=input('text','-1');factor.maxLength=12;factor.setAttribute('aria-label','行变换倍数')
    const warning=small(''),opChoices=['加倍行','换行','倍乘']
    const change=dropdown('行变换',opChoices,opChoices.indexOf(kind),n=>{kind=opChoices[n];toggle()})
    const to=dropdown('目标行',rowsList,dest,n=>dest=n),from=dropdown('来源行',rowsList,src,n=>src=n)
    const sample=small('')
    function toggle(){
      from.hidden=kind==='倍乘';factor.hidden=kind==='换行'
      sample.textContent=kind==='加倍行'?'目标行 ← 目标行 ＋ 倍数 × 来源行':kind==='换行'?'交换这两行':'目标行乘以指定倍数'
    }
    toggle()
    function update(ops){
      const next=M.reduce(A,mode,ops,cut)
      if(next.steps.some(x=>x.m.some(rr=>rr.some(v=>String(v).length>48))))throw Error('分数过长，试试更小的倍数')
      manual=ops;plan=next;picked=null;draw(ops.length)
      warning.textContent=ops.length?'已手动操作 '+ops.length+' 次。接下来可以继续单步演算。':'已回到初始矩阵'
    }
    const apply=button('执行',()=>{
      stop()
      try{
        if(at>=12)throw Error('手动推导最多 12 步，请从更早一步开始')
        const prefix=plan.steps.slice(1,at+1).map(s=>s.op)
        update([...prefix,{kind,i:dest,j:src,k:factor.value}])
        cue(kind==='换行'?'swap':'row')
      }catch(e){cue('error');warning.textContent=e.message}
    },'soft')
    const undo=button('撤销',()=>{stop();if(manual.length)cue('undo');update(manual.slice(0,-1))})
    const tools=tag('details','mx-manual',tag('summary','','自己做行变换'),sample,box('choices',change,to,factor,from,apply,undo),warning)
    tools.ontoggle=()=>{if(tools.open)stop()}
    stage.append(title,history,desc,detail,steps,tools)
    draw(int(at,plan.steps.length))
  }
  function determinant(){
    const view=box('matgroup'),desc=box('insight'),sum=box('note'),whichRow=box('mx-desc')
    const value=M.det(A)
    const left=grid(A,'A',(r,c)=>{row=r;draw(c)},{det:true,name:'det A'})
    const steps=timeline(rows,col,draw)
    function draw(c){
      tick(at=col=c)
      left.paint((y,x)=>y===row&&x===c?'picked':y===row||x===c?'mx-strike':'')
      const minor=M.minor(A,row,col),d=M.det(minor),cofactor=(row+col)%2?d.neg():d
      view.replaceChildren(left)
      if(minor.length)view.append('→',grid(minor,'余子式',null,{det:true,name:'余子式 M'+(row+1)+(c+1)}))
      const term=A[row][c].mul(cofactor)
      whichRow.textContent='沿第 '+(row+1)+' 行展开　·　det A = '+String(value)
      desc.textContent='去掉第 '+(row+1)+' 行和第 '+(c+1)+' 列，'+(minor.length?'余子式 = ':'空行列式 = ')+String(d)+
        '。代数余子式 = (−1)^'+(row+c+2)+' × '+num(d)+' = '+String(cofactor)
      sum.replaceChildren('det A = ')
      A[row].forEach((x,j)=>{
        const v=M.det(M.minor(A,row,j))
        if(j)sum.append(' + ')
        const t=button(num(x)+' × '+num((row+j)%2?v.neg():v),()=>{stop();cue('glass');draw(j)},j===c?'word on':'word')
        sum.append(t)
      })
      sum.append(' = '+String(value))
      save('行列式，'+pos('A',row,c)+' = '+String(A[row][c])+'。'+desc.textContent+'，这一项为 '+String(term)+'。'+sum.textContent,'点任一元素，划去对应行列，查看余子式')
    }
    stage.append(whichRow,view,desc,sum,steps)
    draw(col)
  }
  function geometry(){
    const spec=M.spectrum(A),size=340,origin=170
    const canvas=tag('canvas','grab mx-plane')
    canvas.setAttribute('aria-label','拖动向量端点或按方向键，查看变换后的向量')
    canvas.tabIndex=0
    const cap=box('mx-desc'),values=box('note'),chips=box('choices'),desc=box('insight')
    const fmtReal=x=>Math.abs(x)>0&&Math.abs(x)<.0001?x.toExponential(2):fmt(x,4)
    function pointText(v){return '('+v.map(fmtReal).join(', ')+')'}
    const apply=v=>A.map(row=>row[0]*v[0]+row[1]*v[1])
    const [u,v]=A
    const tr=u[0].add(v[1]),det=M.det(A)
    cap.textContent='λ² − ('+String(tr)+')λ + ('+String(det)+') = 0'
    const labels=spec.pairs.map(({lambda,vector})=>'λ ≈ '+fmtReal(lambda)+'，单位向量 ≈ '+pointText(vector))
    values.textContent=spec.imag?'λ ≈ '+fmtReal(spec.center)+' ± '+fmtReal(spec.imag)+'i，没有实特征向量。':
      spec.all?'λ = '+String(u[0])+'，所有非零向量都是特征向量。':
      labels.join('　/　')+(labels.length===1?'（重根，只有一个独立特征方向）':'')
    spec.pairs.forEach(({lambda,vector:dir},n)=>chips.append(button('对齐 λ'+(n+1)+' ≈ '+fmtReal(lambda),()=>{stop();cue('snap');vector=dir.map(x=>x*2);draw(20)},'soft')))
    const left=grid(A,'A',(r,c)=>{row=r;col=c;draw(at)})
    let scale=36
    function paint(){
      const px=window.devicePixelRatio||1
      canvas.width=Math.round(size*px);canvas.height=canvas.width
      const g=canvas.getContext('2d')
      g.scale(px,px);g.translate(origin,origin);g.scale(1,-1)
      const colors=getComputedStyle(document.body),color=name=>colors.getPropertyValue('--'+name).trim()
      const t=at/20,w=apply(vector)
      const tween=([x,y])=>{const [s,h]=apply([x,y]);return [x*(1-t)+s*t,y*(1-t)+h*t]}
      scale=145/Math.max(4,...w.map(Math.abs))
      function line(a,b,col,width=1,alpha=1){
        g.beginPath();g.moveTo(a[0]*scale,a[1]*scale);g.lineTo(b[0]*scale,b[1]*scale)
        g.lineWidth=width;g.globalAlpha=alpha;g.strokeStyle=color(col);g.stroke();g.globalAlpha=1
      }
      const extent=Math.ceil(origin/scale),step=Math.max(1,Math.floor(extent/5))
      for(let n=-6;n<=6;n++){
        const d=n*step
        line([d,-extent],[d,extent],'edge',1,.45)
        line([-extent,d],[extent,d],'edge',1,.45)
        line(tween([n,-7]),tween([n,7]),'green',1,.32)
        line(tween([-7,n]),tween([7,n]),'green',1,.32)
      }
      line([-extent,0],[extent,0],'dim');line([0,-extent],[0,extent],'dim')
      g.setLineDash([5,5])
      if(!spec.all)for(const {vector:d} of spec.pairs)line(d.map(x=>-2*extent*x),d.map(x=>2*extent*x),'burn',1.7)
      g.setLineDash([])
      function arrow(tip,col,width){
        line([0,0],tip,col,width)
        const [x,y]=tip.map(x=>x*scale)
        g.save();g.translate(x,y);g.rotate(Math.atan2(y,x))
        g.beginPath();g.fillStyle=color(col)
        if(Math.hypot(x,y)<6)g.arc(0,0,4,0,2*Math.PI)
        else{g.moveTo(3,0);g.lineTo(-10,6);g.lineTo(-10,-6);g.closePath()}
        g.fill();g.restore()
      }
      arrow(vector,'brand',5);arrow(tween(vector),'green',3)
      g.beginPath();g.arc(vector[0]*scale,vector[1]*scale,7,0,Math.PI*2);g.lineWidth=2;g.strokeStyle=color('brand');g.stroke()
    }
    canvas.paint=paint
    function draw(n){
      tick(at=n)
      left.paint((r,c)=>r===row&&c===col?'picked':'')
      paint()
      const w=apply(vector),norm=Math.hypot(...vector)
      const aligned=norm>1e-8&&Math.abs(vector[0]*w[1]-vector[1]*w[0])<1e-8*norm*norm
      const relation=norm<1e-8?'零向量不能作为特征向量。':aligned?'沿特征方向，缩放系数约为 '+fmtReal((vector[0]*w[0]+vector[1]*w[1])/(norm*norm))+'。':'变换后的向量偏离了原直线。'
      desc.replaceChildren(tag('span','mx-a','v ≈ '+pointText(vector)),' → ',tag('span','mx-b','Av ≈ '+pointText(w)),p(relation))
      if(n<20)desc.append(small('图中正在从 v 过渡到 Av，进度 '+n*5+'%。'))
      save('特征值与变换，'+pos('A',row,col)+'，'+cap.textContent+'。'+values.textContent+' '+desc.textContent+' 图中进度 '+n*5+'%，线性插值。',spec.all||spec.imag?'拖动圆环，观察向量的变化':'拖动圆环，虚线表示实特征方向')
    }
    let dragScale=1,snapped=null
    function move(e){
      if(!canvas.hasPointerCapture(e.pointerId))return
      const rect=canvas.getBoundingClientRect()
      vector=[(e.clientX-rect.left)*size/rect.width-origin,origin-(e.clientY-rect.top)*size/rect.height].map(n=>clamp(n/dragScale,-4,4))
      // A narrow snap zone, only on pointer drag. A zero vector has no direction.
      const len=Math.hypot(...vector)
      const axis=!spec.all&&len>.15&&spec.pairs.find(({vector:[x,y]})=>Math.abs(vector[0]*y-vector[1]*x)<.032*len)
      if(axis){
        const [x,y]=axis.vector,along=vector[0]*x+vector[1]*y
        vector=[x*along,y*along].map(v=>clamp(v,-4,4))
        if(axis!==snapped)cue('snap')
      }
      snapped=axis
      draw(20)
    }
    canvas.onpointerdown=e=>{stop();snapped=null;dragScale=scale;canvas.setPointerCapture(e.pointerId);move(e)}
    canvas.onpointermove=move
    canvas.onkeydown=e=>{
      const d={ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,1],ArrowDown:[0,-1]}[e.key]
      if(d){stop();e.preventDefault();vector=vector.map((x,i)=>clamp(x+.1*d[i],-4,4));draw(20)}
    }
    stage.append(cap,box('mx-geometry',canvas,group(left,values,chips)),desc,timeline(21,at,draw))
    draw(int(at,21,20))
  }
  render()
  saved={}
  return root
}

function matrixAsk(quote){
  if(state.inline&&state.aside&&native())post('aside',quote.slice(0,2450))
  else ask(quote.split('\n')[0],quote,1)
}
