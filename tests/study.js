// node tests/study.js
const assert=require('node:assert/strict')
const fs=require('node:fs')
const vm=require('node:vm')
const tracer=require('../study/trace.js')
function load(file,keys){
  const text=fs.readFileSync(__dirname+'/../study/'+file+'.js','utf8')
  return vm.runInNewContext(text+'\n;({'+keys+'})')
}
const {snippets,variants}=load('program','snippets,variants')
const {labs,descent,riemann,fourier}=load('experiments','labs,descent,riemann,fourier')
const answers=['10','24','2\n4\n6','[[1, 9], [3, 4]]\n[[1, 9], [3, 4]]','1\n2\n3','1\n2\n3','[1, 2, 4, 5]']
for(const [i,[name,src]] of snippets.entries()){
  const frames=tracer.run(src)
  assert.ok(frames.every(f=>!f.error),name+' '+frames.at(-1).note)
  assert.equal(frames.at(-1).out,answers[i],name)
  if(i===1)assert.equal(Math.max(...frames.map(x=>x.stack.length)),5)
}
const change=i=>tracer.run(snippets[i][1].replace(variants[i][1],variants[i][2])).at(-1)
assert.match(change(1).note,/递归/)
assert.match(change(2).note,/IndexError/)
assert.equal(change(3).out,'[[1, 2], [3, 4]]\n[[1, 9], [3, 4]]')
const src=snippets[0][1]
assert.equal(tracer.run(src,[null,{s:10}]).at(-1).out,'20')
assert.equal(tracer.run(src).at(-1).out,'10')
assert.equal(tracer.run('print(-2**2, -3//2, -3%2, 2**3**2)').at(-1).out,'-4 -2 1 512')
assert.equal(tracer.run('a = [1,2,3]\nb = a\nb[1] = 4\nprint(a[-1], sum(a[1:]))').at(-1).out,'3 7')
for(const code of ['import sys','for a in [1]:\nprint(a)','def f():','1\n'.repeat(161),'x'.repeat(6001)]){
  assert.throws(()=>tracer.run(code))
}
for(const code of ['x=1/0','while True:\n    x=1','x = [0]\nx[0] = x','range(1000000)','open("x")','x = [1]\nx.value = 2','3**1000']){
  assert.equal(tracer.run(code).at(-1).error,true,code)
}
assert.equal(labs.length,8)
assert.equal(descent(.5,1,3).at(-1),0)
assert.equal(descent(1,3,3).at(-1),-3)
assert.ok(descent(1.1,2,3).at(-1)>3)
assert.equal(riemann(0,1,2),.125)
assert.ok(Math.abs(riemann(0,1,100)-1/3)<.006)
assert.ok(Math.abs(riemann(1,0,100)+1/3)<.006)
assert.ok(Math.abs(fourier(Math.PI/2,50)-1)<.01)
assert.equal(fourier(0,40),0)
assert.equal(tracer.run(src,[{'xs[0]':13}]).at(-1).out,'20')
assert.equal(tracer.run(snippets[5][1]).find(f=>f.vars[0]?.name==='root').vars[0].diagram.left.text,'1')
assert.equal(tracer.run('print("🍀a"[0])').at(-1).out,'🍀')
console.log('学习室测试通过，覆盖 7 段示例、3 个对照版本、重算、错误处理和实验数值')
