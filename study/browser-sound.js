// Offline previews only. The app's WebView hands the host just the packaged cue name.
;(()=>{
  const bank=/*CUES*/,root=document.createElement('details')
  root.id='feedback-demo'
  root.style.cssText='padding:9px 14px;margin:12px 0;border-radius:14px;background:var(--paper);border:1px solid var(--line);font-size:14px'
  const target=document.getElementById('content')||document.querySelector('main')
  target.before(root)
  const status=document.createElement('summary')
  status.style.cssText='cursor:pointer;font-weight:600;color:var(--brand,var(--violet))'
  root.append(status)
  const key='kimi.cues.preview.1',cache=new Map()
  let ctx,last=-Infinity
  const settings={on:true,level:25,1:true,2:true,3:true,mini:false}
  try{
    const old=JSON.parse(localStorage.getItem(key))
    if(old)for(const name in settings)if(typeof old[name]===typeof settings[name])settings[name]=old[name]
  }catch(_){}
  settings.level=Math.max(0,Math.min(100,settings.level))
  const controls=[],players=new Set()
  function update(){
    status.textContent='交互音效　'+(settings.on?settings.level+'%':'已关闭')+'　·　试听与设置'
    for(const [input,k] of controls)input.disabled=k!=='on'&&!settings.on
    for(const source of players)source.stop()
    try{localStorage.setItem(key,JSON.stringify(settings))}catch(_){}
  }
  function line(){
    const d=document.createElement('div')
    d.style.cssText='display:flex;align-items:center;gap:9px;flex-wrap:wrap;margin-top:9px'
    root.append(d);return d
  }
  function toggle(row,k,title){
    const label=document.createElement('label'),input=document.createElement('input')
    input.type='checkbox';input.checked=settings[k]
    input.onchange=()=>{settings[k]=input.checked;update()}
    label.append(input,' '+title);row.append(label);controls.push([input,k])
  }
  const bar=line(),range=document.createElement('input')
  toggle(bar,'on','开启音效')
  range.type='range';range.min=0;range.max=100;range.value=settings.level
  range.setAttribute('aria-label','音效音量')
  range.oninput=()=>{settings.level=+range.value;update()}
  controls.push([range,'level']);bar.append(range)
  toggle(bar,'mini','极简模式')
  const groups=[
    ['数学与代码',['点选','glass'],['累加','sum2'],['写入','write'],['换行','swap'],['单步','step'],['完成','finish'],['错误','error']],
    ['界面操作',['展开','paper'],['刻度','tick'],['吸附','snap'],['追问','open'],['确认','confirm'],['撤销','undo']],
    ['角色提示',['基米奈完成','kimi-ready'],['基米奈追问','kimi-aside'],['基米奈切换','kimi-switch'],['Claude 完成','claude-ready'],['Claude 追问','claude-aside'],['Claude 切换','claude-switch']]
  ]
  groups.forEach(([title,...samples],i)=>{
    const row=line()
    toggle(row,i+1,title)
    for(const [label,id] of samples){
      const button=document.createElement('button')
      button.textContent=label;button.type='button'
      button.style.cssText='font-size:13px;min-height:29px;padding:2px 6px'
      button.onclick=()=>window.playFeedback(id,true)
      row.append(button);controls.push([button,i+1])
    }
  })
  const note=line()
  note.style.color='var(--dim,var(--muted))'
  note.textContent='此页独立设置。极简模式仅在完成、确认、出错或追问返回时提示。'
  update()
  window.playFeedback=async(name,preview=false)=>{
    if(document.hidden||!settings.on||!settings.level||!Object.hasOwn(bank,name))return
    const [group,important,data]=bank[name]
    if(!settings[group]||(!preview&&settings.mini&&!important))return
    const now=performance.now()
    if(!preview&&now-last<(name==='tick'?115:70))return
    last=now
    try{
      ctx??=new AudioContext({latencyHint:'interactive'})
      if(ctx.state==='suspended')await ctx.resume()
      if(!cache.has(name))cache.set(name,ctx.decodeAudioData(Uint8Array.from(atob(data),c=>c.charCodeAt(0)).buffer))
      const buffer=await cache.get(name)
      if(document.hidden||!settings.on||!settings[group]||last!==now||performance.now()-now>300)return
      const source=ctx.createBufferSource(),gain=ctx.createGain()
      source.buffer=buffer;gain.gain.value=settings.level/100
      source.connect(gain);gain.connect(ctx.destination)
      players.add(source)
      source.onended=()=>{players.delete(source);source.disconnect();gain.disconnect()}
      source.start()
    }catch(_){note.textContent='浏览器未能播放音效，请检查当前页面的声音权限。'}
  }
})()
