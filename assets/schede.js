const T=chrome.tabs,W=chrome.windows,get=T.get.bind(T);
const cur=T.getCurrent.bind(T);
const all=async()=>{const me=(await cur())?.id;if(me===undefined)return[];let v=[];for(let i=me-(pop?1:-400),k=0;v.length<n&&k<80&&i>0;k++,i-=64)v.push(...(await Promise.all([...Array(64).keys()].map(d=>get(i-d).catch(()=>null)))).filter(t=>t&&!(pop&&t.id===me)));
v.sort((a,b)=>a.id-b.id);const same=v.filter(t=>t.url===url),now=(v.length===n&&v[at]&&(v[at].url===url||!same.length)?v[at]:same[same.length-1]||v[v.length-1])?.id;
return v.map((t,i)=>({...t,windowId:1,index:i,active:t.id===now,highlighted:t.id===now,selected:t.id===now}))};
const rule=p=>{if(p==='<all_urls>')return /^(https?|file|ftp):/;const m=/^(\*|[\w-]+):\/\/([^/]*)(\/.*)$/.exec(p);if(!m)return /$^/;const e=s=>s.replace(/[.+?^${}()|[\]\\]/g,'\\$&');const h=m[2]==='*'?'[^/]*':m[2].startsWith('*.')?'([^/]*\\.)?'+e(m[2].slice(2)):e(m[2]);return new RegExp('^'+(m[1]==='*'?'https?':e(m[1]))+'://'+h+e(m[3]).replace(/\*/g,'.*')+'$')};
const ok=q=>t=>['active','highlighted','pinned','audible','status','index','title','discarded'].every(k=>q[k]===undefined||q[k]===t[k])&&(!q.url||[].concat(q.url).some(p=>rule(p).test(t.url||'')));
const both=f=>(...a)=>{const cb=typeof a[a.length-1]==='function'?a.pop():null,p=f(...a);if(!cb)return p;p.then(cb)};
const put=(o,k,f)=>{try{Object.defineProperty(o,k,{value:both(f),configurable:true,writable:true})}catch{}};
const win=async o=>({id:1,focused:true,incognito:false,alwaysOnTop:false,type:'normal',state:'normal',top:0,left:0,width:screen.availWidth,height:screen.availHeight,...(o&&o.populate?{tabs:await all()}:{})});
put(T,'query',async q=>(await all()).filter(ok(q||{})));
put(T,'create',async o=>{open(new URL(o&&o.url||'about:blank',location.href).href,'_blank');return{id:-1,index:n,windowId:1,active:true,url:o&&o.url}});
if(W){put(W,'getCurrent',win);put(W,'getLastFocused',win);put(W,'getAll',async o=>[await win(o)]);put(W,'get',async(_,o)=>win(o));
put(W,'create',async o=>{for(const u of [].concat(o&&o.url||[]))open(new URL(u,location.href).href,'_blank');return win()})}
