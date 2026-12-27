const get=id=>document.getElementById(id)
for(let n=0;n<80&&!get('inverse').contentDocument?.querySelector('.mx');n++)await new Promise(r=>setTimeout(r,50))
const settings=get('feedback-demo')
if(!settings||!window.playFeedback)throw Error('缺少试听区')
const plays=[],decoder=new OfflineAudioContext(2,10000,24000)
Object.defineProperty(document,'hidden',{value:false})
window.AudioContext=class{
  decodeAudioData(bytes){return decoder.decodeAudioData(bytes)}
  createGain(){return {gain:{},connect(){},disconnect(){}}}
  createBufferSource(){return {connect(gain){this.gain=gain},start(){plays.push([this.buffer.duration,this.gain.gain.value])},stop(){}}}
}
await window.playFeedback('glass',true)
if(plays.length!==1||Math.abs(plays[0][0]-.085)>.002||plays[0][1]!==.25)throw Error('试听默认值不对')
const [master,minimal,study,actions,roles]=settings.querySelectorAll('input[type=checkbox]')
const level=settings.querySelector('input[type=range]')
study.click();await window.playFeedback('glass',true)
master.click();await window.playFeedback('kimi-ready',true)
master.click();study.click();level.value='0';level.oninput();await window.playFeedback('confirm',true)
if(plays.length!==1)throw Error('静音时仍然试听')
level.value='35';level.oninput();minimal.click()
await new Promise(r=>setTimeout(r,130))
await window.playFeedback('step')
await window.playFeedback('claude-ready')
if(plays.length!==2||plays[1][1]!==.35)throw Error('极简模式或调音失效')
minimal.click()
const product=get('product').contentDocument,eigen=get('eigen').contentDocument,inverse=get('inverse').contentDocument
if(product.querySelector('.picked')?.textContent!=='10'||!eigen.querySelector('canvas')||!inverse.body.classList.contains('claude'))throw Error('卡片未加载')
product.querySelectorAll('[data-matrix=C] button')[1].click()
if(product.querySelector('.picked')?.textContent!=='7')throw Error('右上角应为 7')
product.querySelector('.mx-bar button').click()
if(!product.querySelector('.mx-live')||!product.body.innerText.includes('j = 1'))throw Error('代码未联动')
inverse.querySelector('.stepper button:last-child').click()
inverse.querySelector('.mx-ask').click()
inverse.querySelector('#sheet .primary').click()
if(!get('draft').value.includes('求逆，第 1 步')||!get('draft').value.includes('1/2'))throw Error('求逆步骤未带入')
return '矩阵回答示例 · 格子、向量、代码下标和追问草稿通过'
