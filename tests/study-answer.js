const get=id=>document.getElementById(id)
for(let n=0;n<60&&!get('graph').contentDocument?.querySelector('.insight');n++)await new Promise(r=>setTimeout(r,50))
get('fast').click()
if(!get('graph').contentDocument?.body.innerText.includes('发散'))throw Error('学习率未联动')
const proof=get('proof').contentDocument
proof.querySelector('.why button').click()
if(!proof.body.innerText.includes('更新式'))throw Error('等号展开失败')
const code=get('code').contentDocument
code.querySelector('.stepper button:last-child').click()
if(!code.body.innerText.includes('第 2 行'))throw Error('单步回放失败')
const tap=title=>[...code.querySelectorAll('button')].find(b=>b.textContent===title).click()
tap('问这一行')
tap('放到聊天输入框')
if(!get('draft').value.includes('rate = 1.1'))throw Error('草稿内容不对')
return '独立回答的学习率、推导、时间轴和草稿通过'
