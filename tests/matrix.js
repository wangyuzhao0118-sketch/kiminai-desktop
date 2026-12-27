// node tests/matrix.js — deterministic small matrices with exact rational arithmetic.
const assert=require('node:assert/strict')
const M=require('../study/matrix-math.js')
const text=m=>m.map(row=>row.map(String))
const run=(a,mode)=>M.reduce(M.read(a),mode)
assert.throws(()=>M.parse('2/0'))
assert.throws(()=>M.parse('1+2'))
assert.throws(()=>M.read([[2],[2,1]]))
assert.throws(()=>M.multiply(M.read([[1,2]]),M.read([[1]])))
assert.equal(String(M.parse('0.2').add(M.parse('1/3'))),'8/15')
assert.equal(String(M.det(M.read([[2,3,5],[7,11,13],[17,19,23]]))),'-78')
assert.match(run([[0,0],[0,0]],'求逆').end,/不可逆/)
assert.match(run([[1,2,3],[2,4,6]],'增广').end,/无穷/)
assert.match(run([[1,2,3],[2,4,7]],'增广').end,/无解/)
assert.match(run([[0,2,3],[1,1,7]],'增广').end,/唯一/)
assert.equal(M.spectrum(M.read([[0,-1],[1,0]])).imag,1)
assert.equal(M.spectrum(M.read([[1,1],[0,1]])).pairs.length,1)
assert.ok(M.spectrum(M.read([[0,0],[0,0]])).all)
const a=M.read([[1,2],[3,4]])
for(const op of [{kind:'倍乘',i:0,j:0,k:'0'},{kind:'加倍行',i:1,j:1,k:'1'},{kind:'换行',i:0,j:2}])
  assert.throws(()=>M.operate(a,op))
let seed=15,checks=0
const random=()=>{seed=(Math.imul(1664525,seed)+1013904223)>>>0;return seed%11-5}
for(let n=1;n<=5;n++)for(let trial=0;trial<60;trial++){
  const a=M.read(Array.from({length:n},()=>Array.from({length:n},random)))
  const det=M.det(a)
  const {steps,rank}=M.reduce(a,'求逆')
  assert.equal(rank<n,det.zero)
  assert.deepEqual(text(M.transpose(M.transpose(a))),text(a))
  if(n===2)for(const {lambda,vector:[x,y]} of M.spectrum(a).pairs){
    assert.ok(Math.abs(a[0][0]*x+a[0][1]*y-lambda*x)<1e-8)
    assert.ok(Math.abs(a[1][0]*x+a[1][1]*y-lambda*y)<1e-8)
  }
  const ops=JSON.parse(JSON.stringify(steps.slice(1,9).map(s=>s.op)))
  const replay=M.reduce(a,'求逆',ops)
  assert.deepEqual(text(replay.steps.at(-1).m),text(steps.at(-1).m))
  if(det.zero)continue
  const inverse=steps.at(-1).m.map(r=>r.slice(n))
  assert.deepEqual(text(M.multiply(a,inverse)),text(M.identity(n)))
  checks++
}
console.log('300 matrices checked, including',checks,'exact inverses')
