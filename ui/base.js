// Collegamento al motore, stato, finestre, avvisi e controlli comuni.
'use strict';
const $=(s,r=document)=>r.querySelector(s),$$=(s,r=document)=>[...r.querySelectorAll(s)];
const esc=s=>String(s??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const T=window.__TAURI__;
const EVENTI=['tick','nota','job','job-end','audio-error','update','tv'];
const Api=T?{
  call:(cmd,args)=>T.core.invoke('call',{cmd,args:args||{}}),
  listen:f=>Promise.all(EVENTI.map(e=>T.event.listen(e,x=>f(e,x.payload)))),
  open:(title,name,ext)=>T.dialog.open({title,multiple:false,filters:ext?[{name,extensions:ext}]:undefined}),
  folder:title=>T.dialog.open({title,directory:true}),
  save:(title,defaultPath,filters)=>T.dialog.save({title,defaultPath,filters}),
  film:b=>T.core.invoke('film',b),
  show:path=>T.core.invoke('show',{path}),
  update:()=>T.core.invoke('update_install'),
  tv:(what,i)=>T.core.invoke('tv',{what,i:i??-1}),
  win:T.window.getCurrentWindow(),
}:{
  // Nel browser, con il banco di prova
  call:async(cmd,args)=>{const r=await(await fetch('/call',{method:'POST',body:JSON.stringify({cmd,args:args||{}})})).json();if('error'in r)throw r.error;return r.ok},
  listen:async f=>{new EventSource('/events').onmessage=e=>f(...JSON.parse(e.data))},
  film:async b=>{const r=await(await fetch('/film',{method:'POST',body:b})).json();if('error'in r)throw r.error},
  open:async t=>prompt(t),folder:async t=>prompt(t),save:async(t,d)=>prompt(t,d),show:async()=>{},update:async()=>{},
  tv:async w=>{if(w==='schermi')return[{w:1920,h:1080,qui:true},{w:3840,h:2160}];if(w==='apri')Api.t=window.open('tv.html');else{Api.t?.close();call('tv',{chiusa:true})}},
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
/** «a Marco», ma «ad Anna». */
const aChi=n=>(/^[aàá]/i.test(n)?'ad ':'a ')+n;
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
  d.innerHTML=`<form method="dialog">${html}<div class="piede">${no?`<button type="button" class="tasto" data-no>${esc(no)}</button>`:''}${ok?`<button class="tasto ${rosso?'rosso':'primo'}" value="ok">${esc(ok)}</button>`:''}</div></form>`;
  return new Promise(r=>{
    const f=$('form',d);let out=null;
    f.onsubmit=()=>{out=Object.fromEntries(new FormData(f))};
    const n=$('[data-no]',d);if(n)n.onclick=()=>d.close();
    d.fine=()=>{d.fine=null;r(out)};
    // L'evento arriva in ritardo: se intanto si è aperta un'altra finestra non la riguarda
    d.onclose=()=>{if(!d.open)d.fine?.()};
    d.showModal();$$('input[type=range]',d).forEach(riempi);dopo?.(d);
  });
}
const chiedi=(titolo,testo,ok,rosso)=>finestra(`<h2>${esc(titolo)}</h2><p>${esc(testo)}</p>`,{ok,rosso});

/** Cursore con nome e valore. Doppio clic per tornare al valore iniziale. */
function pot({id,nome,v,min=0,max=1,def=v,step=(max-min)/100}){
  return `<label class="pot" data-pot="${id}" data-def="${def}"><span>${esc(nome)}<output></output></span><input type="range" min="${min}" max="${max}" step="${step}" value="${v}"></label>`;
}
const potF={};
const riempi=i=>i.style.setProperty('--k',(i.value-i.min)/(i.max-i.min)*100+'%');
function mostraPot(p){const i=$('input',p),t=(potF[p.dataset.pot]||(x=>Math.round(x*100)+'%'))(+i.value);$('output',p).textContent=t;i.setAttribute('aria-valuetext',t);riempi(i)}
/** `cb(id, valore, fine)`: `fine` è vero quando si lascia il cursore. */
function pots(root,cb){
  $$('.pot',root).forEach(p=>{const i=$('input',p),va=fine=>{mostraPot(p);cb(p.dataset.pot,+i.value,fine)};
    i.oninput=()=>va(false);i.onchange=()=>va(true);i.ondblclick=()=>{i.value=p.dataset.def;va(true)};mostraPot(p)});
}
document.addEventListener('input',e=>{if(e.target.type==='range')riempi(e.target)});
