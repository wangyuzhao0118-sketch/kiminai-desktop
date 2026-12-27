// Small exact matrices. No formula, code or value supplied by an answer is evaluated.
const Matrices=(()=>{
  class Q {
    constructor(n,d=1n){
      if(!d)throw Error('分母不能为零')
      if(d<0n){n=-n;d=-d}
      let a=n<0n?-n:n,b=d
      while(b)[a,b]=[b,a%b]
      this.n=n/a;this.d=d/a
    }
    add(x){return new Q(this.n*x.d+x.n*this.d,this.d*x.d)}
    mul(x){return new Q(this.n*x.n,this.d*x.d)}
    neg(){return new Q(-this.n,this.d)}
    inv(){return new Q(this.d,this.n)}
    get zero(){return this.n===0n}
    get one(){return this.n===this.d}
    toString(){return this.d===1n?String(this.n):this.n+'/'+this.d}
    toJSON(){return this.toString()}
    valueOf(){return Number(this.n)/Number(this.d)}
  }
  const O=new Q(0n),I=new Q(1n)
  function parse(x){
    if(x instanceof Q)return x
    const s=String(x).trim().replace('−','-')
    if(!/^[+-]?(?:\d{1,6}\/\d{1,5}|\d{1,3}(?:\.\d{1,4})?|\.\d{1,4})$/.test(s))throw Error('请输入整数、小数（最多四位）或分数，如 −2/3')
    const [p,q='1']=s.split('/'),digits=(p.split('.')[1]||'').length
    const v=new Q(BigInt(p.replace('.','')),BigInt(q)*10n**BigInt(digits))
    if(Math.abs(+v)>99)throw Error('数值需在 −99 到 99 之间')
    return v
  }
  function read(m){
    if(!Array.isArray(m)||!m.length||m.length>5||!m.every(r=>Array.isArray(r)&&r.length&&r.length<=5&&r.length===m[0].length&&r.every(v=>['number','string'].includes(typeof v))))throw Error('每行等长，最多 5 行 5 列')
    return m.map(row=>row.map(parse))
  }
  const identity=n=>Array.from({length:n},(_,i)=>Array.from({length:n},(_,j)=>i===j?I:O))
  const transpose=a=>a[0].map((_,j)=>a.map(row=>row[j]))
  function multiply(a,b){
    if(a[0].length!==b.length)throw Error('A 的列数要等于 B 的行数')
    const columns=transpose(b)
    return a.map(row=>columns.map(col=>row.reduce((sum,x,k)=>sum.add(x.mul(col[k])),O)))
  }
  const minor=(m,i,j)=>m.filter((_,r)=>r!==i).map(row=>row.filter((_,c)=>c!==j))
  const det=m=>!m.length?I:m[0].reduce((s,x,j)=>s.add((j%2?x.neg():x).mul(det(minor(m,0,j)))),O)
  function operate(m,op){
    const {kind,i,j}=op
    if(!m[i]||!m[j]||!['换行','倍乘','加倍行'].includes(kind))throw Error('选择有效的行')
    if(i===j&&kind!=='倍乘')throw Error('请选择两行不同的行')
    const k=kind==='换行'?I:op.auto&&/^-?\d{1,48}\/[1-9]\d{0,47}$/.test(op.k)
      ?new Q(...op.k.split('/').map(BigInt)):parse(op.k)
    if(k.zero)throw Error('倍数不能为零')
    const a=m.slice(),to='R'+(i+1),from='R'+(j+1)
    let title
    if(kind==='换行'){
      a[i]=m[j];a[j]=m[i];title=to+' ↔ '+from
    }else if(kind==='倍乘'){
      a[i]=m[i].map(x=>x.mul(k));title=to+' ← '+k.toString()+' '+to
    }else{
      a[i]=m[i].map((x,c)=>x.add(m[j][c].mul(k)))
      title=to+' ← '+to+(k.n<0n?' − ':' + ')+(k.n<0n?k.neg():k).toString()+' '+from
    }
    return {m:a,i,j:kind==='倍乘'?i:j,title}
  }
  // Preserve the right side throughout. Only search for pivots in the coefficient columns.
  function reduce(a,mode,manual=[],split=a[0].length-1){
    const inverse=mode==='求逆',aug=mode==='增广',cols=aug?split:a[0].length
    const unit=identity(a.length)
    let m=inverse?a.map((row,i)=>row.concat(unit[i])):a
    const steps=[{m,title:inverse?'在 A 右边拼上单位矩阵 I':aug?'竖线右侧随左侧同步变换':'从左向右寻找主元'}]
    function take(op,col=-1,why='手动变换'){
      const step=operate(m,op)
      m=step.m
      const stored=op.k instanceof Q?{...op,k:op.k.n+'/'+op.k.d,auto:true}:op
      steps.push({...step,col,why,op:stored})
    }
    for(const op of manual)take(op)
    let rank=0
    for(let c=0;c<cols&&rank<m.length;c++){
      const i=rank
      let j=m.findIndex((row,r)=>r>=i&&!row[c].zero)
      if(j<0)continue
      if(j!==i)take({kind:'换行',i,j},c,'换入非零主元')
      if(!m[i][c].one)take({kind:'倍乘',i,j:i,k:m[i][c].inv()},c,'把主元变为 1')
      for(let r=0;r<m.length;r++)if(r!==i&&!m[r][c].zero)
        take({kind:'加倍行',i:r,j:i,k:m[r][c].neg()},c,'消去第 '+(c+1)+' 列的这一项')
      rank++
    }
    const inconsistent=aug&&m.some(row=>row.slice(0,cols).every(x=>x.zero)&&row.slice(cols).some(x=>!x.zero))
    const end=inverse?(rank===cols?'左侧已化为 I，右侧就是 A⁻¹。':'左侧缺少主元，A 不可逆。'):
      aug?(inconsistent?'出现矛盾行，方程组无解。':rank===cols?'每个未知数都有主元，解唯一。':'有自由变量，存在无穷多组解。'):'已化至最简行阶梯形。'
    return {steps,rank,cols,end:end+' 秩 = '+rank}
  }
  function spectrum(a){
    const [[u,v],[w,z]]=a,t=u.add(z),disc=t.mul(t).add(det(a).mul(new Q(-4n)))
    const center=+t/2,offset=Math.sqrt(Math.abs(+disc))/2
    if(disc.n<0n)return {center,imag:offset,pairs:[]}
    const all=disc.zero&&v.zero&&w.zero
    const pairs=(disc.zero?[center]:[center+offset,center-offset]).map(lambda=>{
      // A vector perpendicular to the longer row of A − λI.
      const f=[+v,lambda-u],g=[lambda-z,+w]
      const [x,y]=Math.hypot(...f)>=Math.hypot(...g)?f:g
      const norm=Math.hypot(x,y)
      return {lambda,vector:all?[1,0]:[x/norm,y/norm]}
    })
    return {all,pairs}
  }
  return {O,I,parse,read,identity,transpose,multiply,minor,det,operate,reduce,spectrum}
})()
if(typeof module!=='undefined'&&module.exports)module.exports=Matrices
