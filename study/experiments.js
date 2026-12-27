// 每个实验都由固定公式计算。输入只取下面的控件范围，不运行聊天里的程序。
const labs=['导数','积分','极限','线性代数','概率','傅里叶级数','梯度下降','复数']
function descent(rate,count,x0=3){
  const steps=[x0]
  for(let k=0;k<count;k++)steps.push(steps[k]*(1-2*rate))
  return steps
}
function fourier(x,n){
  let y=0
  for(let k=1;k<=n;k++)y+=Math.sin((2*k-1)*x)/(2*k-1)
  return y*4/Math.PI
}
function riemann(a,b,n){
  let h=(b-a)/n,s=0
  for(let i=0;i<n;i++)s+=h*(a+i*h)**2
  return s
}
function graph(view,draw,move){
  const canvas=tag('canvas','graph'+(move?' grab':''))
  canvas.setAttribute('role','img');canvas.setAttribute('aria-label',state.topic+'动态图')
  const g=canvas.getContext('2d')
  let fromPixel
  function render(){
    const w=canvas.clientWidth
    if(w<1)return
    const h=state.inline?clamp(w*.55,174,270):clamp(w*.62,218,365),d=Math.min(3,window.devicePixelRatio||1)
    canvas.style.height=h+'px';canvas.width=w*d;canvas.height=h*d;g.scale(d,d)
    const style=getComputedStyle(document.body),color=k=>style.getPropertyValue('--'+k).trim()
    const [x0,x1,y0,y1,equal]=view()
    let u=(w-40)/(x1-x0),v=(h-36)/(y1-y0)
    if(equal)u=v=Math.min(u,v)
    const X=x=>w/2+(x-(x1+x0)/2)*u,Y=y=>h/2-(y-(y1+y0)/2)*v
    fromPixel=(x,y)=>[(x-w/2)/u+(x1+x0)/2,(h/2-y)/v+(y1+y0)/2]
    function line(x,y,a,b,c='brand',width=2,dash=false){
      g.beginPath();g.moveTo(X(x),Y(y));g.lineTo(X(a),Y(b));g.setLineDash(dash?[5,4]:[]);g.lineWidth=width;g.strokeStyle=color(c);g.stroke();g.setLineDash([])
    }
    function dot(x,y,c='brand',r=5){
      g.beginPath();g.arc(X(x),Y(y),r,0,Math.PI*2);g.fillStyle=color(c);g.fill()
    }
    function rect(x,y,a,b,c='brand',alpha=.16){
      g.save();g.fillStyle=color(c);g.globalAlpha=alpha;g.fillRect(X(x),Y(y),X(a)-X(x),Y(b)-Y(y));g.restore()
    }
    function path(f,c='brand',width=2.4){
      g.beginPath()
      for(let i=0;i<=w*2;i++){
        const x=x0+(x1-x0)*i/(w*2),y=f(x)
        if(i===0)g.moveTo(X(x),Y(y));else g.lineTo(X(x),Y(y))
      }
      g.strokeStyle=color(c);g.lineWidth=width;g.stroke()
    }
    function text(x,y,t,c='dim',dx=6,dy=-8){
      g.fillStyle=color(c);g.font='12px system-ui'
      g.fillText(t,clamp(X(x)+dx,3,w-g.measureText(t).width-4),clamp(Y(y)+dy,14,h-4))
    }
    const tick=(length,size)=>{
      const a=length/Math.max(2,Math.floor(size/65)),ten=10**Math.floor(Math.log10(a))
      return [1,2,5,10].find(n=>n*ten>=a)*ten
    }
    const tx=tick(x1-x0,w),ty=tick(y1-y0,h)
    const axisX=clamp(0,x0,x1),axisY=clamp(0,y0,y1)
    for(let x=Math.ceil(x0/tx)*tx;x<=x1+1e-9;x+=tx){
      line(x,y0,x,y1,'line',1)
      if(Math.abs(x-axisX)>tx*.1)text(x,axisY,fmt(x),'dim',-4,15)
    }
    for(let y=Math.ceil(y0/ty)*ty;y<=y1+1e-9;y+=ty){
      line(x0,y,x1,y,'line',1)
      if(Math.abs(y-axisY)>ty*.1)text(axisX,y,fmt(y),'dim',4,-3)
    }
    line(x0,axisY,x1,axisY,'edge',1.5);line(axisX,y0,axisX,y1,'edge',1.5)
    draw({line,dot,path,rect,text,x0,x1,y0,y1})
  }
  if(move){
    let down=null
    const pick=(e,first)=>{
      if(!fromPixel)return
      const r=canvas.getBoundingClientRect()
      move(...fromPixel(e.clientX-r.left,e.clientY-r.top),first)
    }
    canvas.onpointerdown=e=>{if(!e.isPrimary)return;down=e.pointerId;canvas.setPointerCapture(down);pick(e,true)}
    canvas.onpointermove=e=>{if(e.pointerId===down)pick(e,false)}
    canvas.onlostpointercapture=()=>{down=null}
  }
  const resize=()=>render(),obs=window.ResizeObserver?new ResizeObserver(resize):null
  obs?.observe(canvas);window.addEventListener('resize',resize)
  const media=matchMedia('(prefers-color-scheme:dark)')
  media.addListener(resize)
  state.cleanup=()=>{obs?.disconnect();window.removeEventListener('resize',resize);media.removeListener(resize)}
  canvas.paint=render
  return canvas
}
function experiment(name){
  if(!labs.includes(name))name=labs[0]
  const controls=group(),equation=box(''),reading=box('insight'),info=p()
  const change=dropdown('实验主题',labs,labs.indexOf(name),i=>show('实验',labs[i]))
  let view=()=>[-3,3,-1,9],draw,move,describe,explain
  const values=[],tracks=[],saved=state.saved
  let extra=()=>({})
  function add(label,lo,hi,initial,step){
    const i=values.length
    initial=saved.values?.[i]??initial
    values.push(initial)
    const field=slider(label,lo,hi,initial,step,n=>{values[i]=n;paint()})
    controls.append(field);tracks.push(field)
  }
  function set(i,x){tracks[i].set(x);values[i]=Number(tracks[i].querySelector('input').value)}
  function formula(t){equation.replaceChildren(math(t))}
  function dragX(x){set(0,x);paint()}
  switch(name){
    case '导数':{
      const curves=[['x^2',x=>x*x,x=>2*x],['\\sin x',Math.sin,Math.cos],['x^3-2x',x=>x**3-2*x,x=>3*x*x-2]]
      let index=saved.curve||0
      extra=()=>({curve:index})
      controls.append(dropdown('选择函数',['x²','sin x','x³ − 2x'],index,n=>{index=n;paint()}))
      add('切点 x',-2.35,2.35,1,.01);move=dragX
      view=()=>index===0?[-2.6,2.6,-2,7]:index===1?[-3.2,3.2,-2,2]:[-2.5,2.5,-9,9]
      draw=({path,dot,line,x0,x1})=>{
        const [,f,d]=curves[index],x=values[0],t=a=>f(x)+d(x)*(a-x)
        path(f);line(x0,t(x0),x1,t(x1),'green');dot(x,f(x))
      }
      describe=()=>{const x=values[0],[s,f,d]=curves[index];formula('f(x)='+s);return '切点 ('+fmt(x)+', '+fmt(f(x))+')，切线斜率 '+fmt(d(x))}
      explain='在曲线上左右拖动。绿色切线的斜率就是该点的导数。'
      break
    }
    case '积分':{
      add('起点 a',-2,2,-1,.05);add('终点 b',-2,2,1.8,.05);add('矩形数',1,100,8,1)
      let edge=0
      move=(x,y,first)=>{if(first)edge=Math.abs(values[0]-x)<Math.abs(values[1]-x)?0:1;set(edge,x);paint()}
      view=()=>[-2.3,2.3,-.35,4.7]
      draw=({path,dot,line,rect})=>{
        const [a,b,n]=values,h=(b-a)/n
        for(let k=0;k<n;k++){
          const x=a+h*k
          rect(x,0,x+h,x*x,h<0?'burn':'green',.24)
          line(x,x*x,x+h,x*x,'green',1);line(x,0,x,x*x,'green',.7)
        }
        path(x=>x*x);dot(a,0,'green');dot(b,0)
      }
      describe=()=>{const [a,b,n]=values;formula('\\int_{'+fmt(a)+'}^{'+fmt(b)+'} x^2\\,dx');return '按起点取样的矩形和 '+fmt(riemann(a,b,n),4)+'，精确积分 '+fmt((b**3-a**3)/3,4)}
      explain='拖动横轴上的端点。交换上下限后积分变号，再增加矩形数观察误差。'
      break
    }
    case '极限':{
      add('ε',.05,2,.8,.05);add('δ',.005,.75,.18,.005)
      controls.append(button('取一个刚好够用的 δ',()=>{set(1,Math.floor((Math.sqrt(4+values[0])-2)*200)/200);paint()},'soft'))
      view=()=>[1.15,2.85,1,8.5]
      draw=({rect,line,path,dot,x0,x1,y0,y1})=>{
        const [e,d]=values;rect(x0,4-e,x1,4+e,'green');rect(2-d,y0,2+d,y1)
        for(const sign of [-1,1]){
          line(x0,4+sign*e,x1,4+sign*e,'green',1,true)
          line(2+sign*d,y0,2+sign*d,y1,'brand',1,true)
        }
        path(x=>x*x);dot(2,4,'green')
        if((2+d)**2>4+e+1e-10){const x=(2+d+Math.sqrt(4+e))/2;dot(x,x*x,'bad')}
      }
      describe=()=>{const [e,d]=values,ok=4*d+d*d<=e+1e-10;formula('0<|x-2|<\\delta\\;\\Rightarrow\\; |x^2-4|<\\varepsilon');return ok?'满足。区间内的误差严格小于 '+fmt(4*d+d*d,5)+'，不超过 ε。':'δ 太大。红点在竖带内，却落在绿色误差带外。'}
      explain='先给一个允许的误差 ε，再把 δ 缩到整段曲线都落在绿带内。这里极限点是 x = 2。'
      break
    }
    case '线性代数':{
      add('u₁',-3,3,1.5,.1);add('u₂',-3,3,.5,.1);add('v₁',-3,3,-.5,.1);add('v₂',-3,3,1,.1)
      let base=0
      move=(x,y,first)=>{const [a,b,c,d]=values;if(first)base=Math.hypot(x-a,y-b)<=Math.hypot(x-c,y-d)?0:2;set(base,x);set(base+1,y);paint()}
      view=()=>[-3.6,3.6,-3.6,3.6,true]
      draw=({line,dot,text})=>{
        const [a,b,c,d]=values
        for(let k=-5;k<=5;k++){
          line(k*a-6*c,k*b-6*d,k*a+6*c,k*b+6*d,'edge',1)
          line(k*c-6*a,k*d-6*b,k*c+6*a,k*d+6*b,'edge',1)
        }
        for(const [x,y,name,ink] of [[a,b,'u','brand'],[c,d,'v','green']]){line(0,0,x,y,ink,3);dot(x,y,ink,7);text(x,y,name,ink,9,-7)}
      }
      describe=()=>{const [a,b,c,d]=values,D=a*d-b*c;formula('M=\\begin{bmatrix}'+a+'&'+c+'\\\\'+b+'&'+d+'\\end{bmatrix}');return 'det M = '+fmt(D)+'，'+(Math.abs(D)<1e-8?'网格降维，变换不可逆。':'面积变为 '+fmt(Math.abs(D))+' 倍，方向'+(D<0?'翻转。':'保持。'))}
      explain='拖动紫色和绿色端点。两列分别是原来两个单位基向量的像。试着让它们落在同一条直线上。'
      break
    }
    case '概率':{
      let n=0,hits=0,history=[]
      const toss=m=>{for(let j=0;j<m&&n<50000;j++){n++;if(Math.random()<values[0])hits++;if(n<500||n%20===0)history.push([n,hits/n])}}
      const reset=()=>{n=hits=0;history=[]}
      add('正面概率',0,1,.6,.01)
      const prob=tracks[0].querySelector('input')
      prob.oninput=()=>{reset();values[0]=+prob.value;tracks[0].set(values[0]);paint()}
      controls.append(box('tools',...[1,100,1000].map(m=>button('投 '+m+' 次',()=>{toss(m);paint()})),button('清零',()=>{reset();paint()})))
      if(saved.n!=null){n=saved.n;hits=saved.hits;history=saved.history||[]}else toss(30)
      extra=()=>({n,hits,history:history.filter((_,i)=>i%Math.ceil(history.length/250)===0)})
      view=()=>[0,Math.max(n,30),0,1]
      draw=({line,dot,x1})=>{
        line(0,values[0],x1,values[0],'green',2,true)
        let p=null
        for(const next of history){if(p)line(...p,...next,'brand',1.4);p=next}
        if(n){if(p)line(...p,n,hits/n);dot(n,hits/n)}
      }
      describe=()=>{formula('\\widehat p=\\frac{\\text{正面次数}}{n}');return n?'投了 '+n+' 次，正面 '+hits+' 次，频率 '+fmt(hits/n,4)+(n===50000?'，已到上限。':'。'):'先投几次试试。'}
      explain='绿色虚线是设定概率，紫线是累计频率。改变概率会清空旧样本。频率会波动，误差不一定每次都变小。'
      break
    }
    case '傅里叶级数':{
      add('奇次项数',1,60,5,1)
      view=()=>[-Math.PI*2,Math.PI*2,-1.55,1.55]
      draw=({line,path})=>{for(let k=-2;k<2;k++)line(k*Math.PI,k%2?-1:1,(k+1)*Math.PI,k%2?-1:1,'green',1.6,true);path(x=>fourier(x,values[0]))}
      describe=()=>{formula('S_N(x)=\\frac4\\pi\\sum_{k=1}^{N}\\frac{\\sin((2k-1)x)}{2k-1}');return 'N = '+values[0]+'，最高频率是基频的 '+(2*values[0]-1)+' 倍。'}
      explain='绿色是方波，紫色是奇次正弦波之和。注意跳变处的过冲，增加项数会让过冲区域变窄。'
      break
    }
    case '梯度下降':{
      add('学习率 η',.01,1.35,.25,.01);add('迭代次数',0,25,5,1);add('起点',-4,4,3,.1)
      controls.append(box('tools',...[.25,.75,1,1.1].map(a=>button('η = '+a,()=>{set(0,a);paint()}))))
      const points=()=>descent(...values)
      view=()=>{const z=Math.max(4,...points().map(Math.abs))*1.12;return [-z,z,-z*z*.08,z*z]}
      draw=({path,dot,line})=>{path(x=>x*x);const xs=points();xs.forEach((x,k)=>{const last=xs[k-1];if(k)line(last,last*last,x,x*x,'green',1.4);dot(x,x*x,k===xs.length-1?'burn':'green',k===xs.length-1?6:3)})}
      describe=()=>{const [a,n,x]=values,z=points().at(-1);formula('f(x)=x^2,\\quad x_{k+1}=(1-2\\eta)x_k');return 'x'+n+' = '+fmt(z,5)+'，'+(x===0?'起点已经最优。':a===1?'在两侧等幅振荡。':a>1?'振荡发散，图会自动缩放。':a>.5?'在两侧振荡收敛。':a===.5?'一步到达最小值。':'从同一侧收敛。')}
      explain='橙色点表示当前值。这里学习率的分界来自 |1 − 2η| 与 1 的比较。'
      break
    }
    case '复数':{
      add('实部',-3,3,2,.05);add('虚部',-3,3,1,.05);add('旋转角度',-180,180,90,1)
      move=(x,y)=>{set(0,x);set(1,y);paint()}
      view=()=>[-4.6,4.6,-4.6,4.6,true]
      const result=()=>{const [a,b,t]=values,c=Math.cos(t*Math.PI/180),s=Math.sin(t*Math.PI/180);return [a*c-b*s,b*c+a*s]}
      draw=({line,dot,text})=>{const [a,b]=values,[x,y]=result();line(0,0,a,b,'brand',3);line(0,0,x,y,'green',2);dot(a,b,'brand',7);dot(x,y,'green');text(a,b,'z','brand');text(x,y,'w','green',6,16)}
      describe=()=>{const [a,b]=values,[x,y]=result();formula('w=z e^{i\\theta}');return '|z| = '+fmt(Math.hypot(a,b))+'，'+(a||b?'主辐角 '+fmt(Math.atan2(b,a)*180/Math.PI,1)+'°':'零的辐角无定义')+'，w = '+fmt(x)+(y<0?' − ':' + ')+fmt(Math.abs(y))+'i'}
      explain='拖动紫色的 z，绿色的 w 是它绕原点旋转后的结果。观察两条线段的长度。'
      break
    }
  }
  const plot=graph(view,draw,move)
  function paint(){
    rememberStep({values,...extra()})
    const words=describe()
    reading.textContent=words;plot.paint()
    sayContext(name+'，'+tracks.map((t,i)=>t.firstChild.textContent+' = '+values[i]).join('，')+'。'+words+' '+explain)
  }
  explain=explain.replace(/紫/g,document.body.classList.contains('claude')?'橙':'紫')
  info.textContent=explain;info.className='hint'
  const viewNode=panel(box('bar',label('数学实验室'),change),equation,plot,reading,controls,info)
  paint();requestAnimationFrame(plot.paint)
  return viewNode
}
