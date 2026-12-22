// Collegamento al motore, stato, finestre, avvisi e controlli comuni.
'use strict';
const $=(s,r=document)=>r.querySelector(s),$$=(s,r=document)=>[...r.querySelectorAll(s)];
const esc=s=>String(s??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const T=window.__TAURI__;
const EVENTI=['tick','nota','job','job-end','audio-error','update'];
const Api=T?{
  call:(cmd,args)=>T.core.invoke('call',{cmd,args:args||{}}),
  listen:f=>Promise.all(EVENTI.map(e=>T.event.listen(e,x=>f(e,x.payload)))),
  open:(title,name,ext)=>T.dialog.open({title,multiple:false,filters:ext?[{name,extensions:ext}]:undefined}),
  folder:title=>T.dialog.open({title,directory:true}),
  save:(title,defaultPath,filters)=>T.dialog.save({title,defaultPath,filters}),
  show:path=>T.core.invoke('show',{path}),
  update:()=>T.core.invoke('update_install'),
  win:T.window.getCurrentWindow(),
}:{
  // Nel browser, con il banco di prova
  call:async(cmd,args)=>{const r=await(await fetch('/call',{method:'POST',body:JSON.stringify({cmd,args:args||{}})})).json();if('error'in r)throw r.error;return r.ok},
  listen:async f=>{new EventSource('/events').onmessage=e=>f(...JSON.parse(e.data))},
  open:async t=>prompt(t),folder:async t=>prompt(t),save:async(t,d)=>prompt(t,d),show:async()=>{},update:async()=>{},
  win:{minimize(){},toggleMaximize(){},close(){}},
};
const call=Api.call;
const S={page:'canzoni',v:null,songs:[],models:[],voice:{list:[]},set:null,pos:0,at:0,play:false,rec:false,job:null,live:[],sporco:4,lv:[0,0,0],choirs:[]};
const store={get:(k,d)=>{try{return JSON.parse(localStorage.getItem('css.'+k))??d}catch{return d}},set:(k,v)=>{try{localStorage.setItem('css.'+k,JSON.stringify(v))}catch{}}};
const NOTE=['Do','Do♯','Re','Mi♭','Mi','Fa','Fa♯','Sol','La♭','La','Si♭','Si'];
const AMBIENTI=[['stanza','Stanza'],['piastra','Piastra'],['sala','Sala'],['freeverb','Freeverb']];
const nome=m=>NOTE[((Math.round(m)%12)+12)%12]+(Math.floor(Math.round(m)/12)-2);
const mmss=t=>{t=Math.max(0,t||0);return Math.floor(t/60)+':'+String(Math.floor(t%60)).padStart(2,'0')};
const has=id=>S.models.some(m=>m.id===id&&m.here);
const mb=n=>n>=1e9?(n/1e9).toFixed(1).replace('.',',')+' GB':Math.round(n/1e6)+' MB';

function avviso(t,tipo='',ms=6500){
  const d=document.createElement('div');d.className='avviso '+tipo;d.innerHTML=`<span>${esc(t)}</span><button aria-label="Chiudi">✕</button>`;
  d.lastChild.onclick=()=>d.remove();$('#avvisi').append(d);if(ms)setTimeout(()=>d.remove(),ms);
  while($('#avvisi').children.length>3)$('#avvisi').firstChild.remove();
}
const errore=e=>avviso(String(e?.message||e),'male',11000);
/** Esegue un'azione e mostra l'eventuale errore. */
const prova=async f=>{try{return await f()}catch(e){errore(e)}};

/** Finestra di dialogo: restituisce i dati del modulo, o null se si annulla. */
function finestra(html,{ok='Conferma',no='Annulla',largo=false,rosso=false,dopo}={}){
  const d=$('#dlg');
  // Una finestra può aprirne un'altra: la precedente finisce qui, come annullata
  if(d.open)d.close();
  d.fine?.();
  d.onclick=null;
  d.className=largo?'largo':'';
  d.innerHTML=`<form method="dialog">${html}<div class="piede">${no?`<button type="button" class="tasto carta" data-no>${esc(no)}</button>`:''}${ok?`<button class="tasto ${rosso?'rosso':'acceso'}" value="ok">${esc(ok)}</button>`:''}</div></form>`;
  return new Promise(r=>{
    const f=$('form',d);let out=null;
    f.onsubmit=()=>{out=Object.fromEntries(new FormData(f))};
    const n=$('[data-no]',d);if(n)n.onclick=()=>d.close();
    d.fine=()=>{d.fine=null;r(out)};
    // L'evento arriva in ritardo: se intanto si è aperta un'altra finestra non la riguarda
    d.onclose=()=>{if(!d.open)d.fine?.()};
    d.showModal();dopo?.(d);
  });
}
const chiedi=(titolo,testo,ok,rosso)=>finestra(`<h2>${esc(titolo)}</h2><p>${esc(testo)}</p>`,{ok,rosso});

/** Manopola: trascina in verticale, rotella, frecce, doppio clic per il valore iniziale. */
function pot({id,nome,v,min=0,max=1,def=v,step=(max-min)/50,f=x=>Math.round(x*100)+'%'}){
  return `<div class="pot" data-pot="${id}" data-v="${v}" data-min="${min}" data-max="${max}" data-def="${def}" data-step="${step}">
  <svg viewBox="-32 -32 64 64" tabindex="0" role="slider" aria-label="${esc(nome)}" aria-valuemin="${min}" aria-valuemax="${max}">
  ${Array.from({length:11},(_,i)=>{const a=(-135+27*i)*Math.PI/180;return `<line x1="${Math.sin(a)*26.5}" y1="${-Math.cos(a)*26.5}" x2="${Math.sin(a)*31}" y2="${-Math.cos(a)*31}" stroke="#f3f1e6" stroke-opacity="${i%5?.55:1}" stroke-width="1.6"/>`}).join('')}
  <circle r="23.5" cy="2.5" fill="#0007"/><circle r="23" fill="#17191a"/><circle r="23" fill="none" stroke="#ffffff2e"/>
  <g class="g"><path d="${Array.from({length:24},(_,i)=>{const a=i*Math.PI/12,b=a+.13;return `M${Math.sin(a)*23} ${-Math.cos(a)*23}L${Math.sin(b)*21} ${-Math.cos(b)*21}`}).join('')}" stroke="#4b5153" stroke-width="1.4"/>
  <circle r="15.5" fill="#262a2c"/><circle r="15.5" fill="none" stroke="#ffffff22"/><rect x="-1.6" y="-23" width="3.2" height="14" rx="1" fill="#f3f1e6"/></g></svg>
  <span>${esc(nome)}</span><output></output></div>`;
}
const potF={};
function mostraPot(p){
  const {v,min,max}=p.dataset,k=(v-min)/(max-min);
  $('.g',p).setAttribute('transform',`rotate(${-135+270*k})`);
  const t=(potF[p.dataset.pot]||(x=>Math.round(x*100)+'%'))(+v);$('output',p).textContent=t;
  const s=$('svg',p);s.setAttribute('aria-valuenow',v);s.setAttribute('aria-valuetext',t);
}
function pots(root,cb){
  $$('.pot',root).forEach(p=>{
    const s=$('svg',p),d=p.dataset,[min,max,def,step]=[+d.min,+d.max,+d.def,+d.step];
    const put=(v,fine)=>{v=Math.min(max,Math.max(min,Math.round(v/step)*step));if(v!==+d.v||fine){d.v=+v.toFixed(4);mostraPot(p);cb(d.pot,+d.v,!!fine)}};
    s.onpointerdown=e=>{s.setPointerCapture(e.pointerId);const y=e.clientY,v=+d.v;s.onpointermove=m=>put(v+(y-m.clientY)/(m.shiftKey?600:150)*(max-min));s.onpointerup=s.onpointercancel=()=>{s.onpointermove=s.onpointerup=null;put(+d.v,true)}};
    s.ondblclick=()=>put(def,true);
    let w;s.addEventListener('wheel',e=>{e.preventDefault();put(+d.v-Math.sign(e.deltaY)*step);clearTimeout(w);w=setTimeout(()=>put(+d.v,true),250)},{passive:false});
    s.onkeydown=e=>{const k={ArrowUp:1,ArrowRight:1,ArrowDown:-1,ArrowLeft:-1,PageUp:5,PageDown:-5}[e.key];if(k){e.preventDefault();e.stopPropagation();put(+d.v+k*step,true)}};
    mostraPot(p);
  });
}
