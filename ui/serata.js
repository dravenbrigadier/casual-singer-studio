// La serata: la coda delle canzoni, chi canta, la classifica. E il video karaoke.
'use strict';
S.party={queue:[],done:[],names:[]};S.turno=null;S.cantato=null;
LIBERE.push('serata');ALTRE.unshift(['serata','Serata']);
const salvaSerata=()=>call('party_set',{party:S.party}).catch(errore);
const nuovoId=()=>1+Math.max(0,...S.party.queue.map(x=>x.id),...S.party.done.map(x=>x.id));
/** Media dei voti di ognuno, dal migliore. Chi ha cantato solo canzoni senza melodia sta in fondo, senza voto. */
function classifica(){
  const m=new Map();
  for(const d of S.party.done){const k=d.singer.trim().toLowerCase(),x=m.get(k)||{nome:d.singer.trim(),voti:[],n:0};x.n++;if(d.score!=null)x.voti.push(d.score);m.set(k,x)}
  return[...m.values()].map(x=>({nome:x.nome,n:x.n,media:x.voti.length?Math.round(x.voti.reduce((a,b)=>a+b,0)/x.voti.length):null})).sort((a,b)=>(b.media??-1)-(a.media??-1)||b.n-a.n);
}
const canzoni=n=>n===1?'1 canzone':n+' canzoni';
const campoNome=(id,v='')=>`<input type="text" name="${id}" list="nomi" maxlength="40" required placeholder="Nome" autocomplete="off" value="${esc(v)}"><datalist id="nomi">${S.party.names.map(n=>`<option value="${esc(n)}">`).join('')}</datalist>`;
function inCoda(song,singer){
  const s=S.songs.find(x=>x.id===song);singer=singer.trim();if(!s||!singer)return;
  // Chi ha già cantato conserva il nome com'era scritto
  singer=S.party.names.find(n=>n.toLowerCase()===singer.toLowerCase())||singer;
  S.party.queue.push({id:nuovoId(),song,title:s.title,singer,score:null});
  if(!S.party.names.includes(singer))S.party.names=[singer,...S.party.names].slice(0,40);
  salvaSerata();
}
async function metti(id){
  const s=S.songs.find(x=>x.id===id),r=await finestra(`<h2>Metti in coda «${esc(s.title)}»</h2><label class="c">Chi la canta?${campoNome('n')}</label>`,{ok:'Metti in coda'});
  if(r?.n.trim()){inCoda(id,r.n);avviso(`${r.n.trim()} è in coda, al posto ${S.party.queue.length}.`,'bene')}
}
P.serata={
  html(){
    const q=S.party.queue,c=classifica(),vince=c[0]?.media;
    return `<div class="pagina scorre"><div class="serata"><section><div class="cima"><h1>Chi canta</h1>${q.length&&!S.turno?`<button class="tasto primo" data-s3="via">${S.party.done.length?'Prossimo':'Comincia'}: ${esc(q[0].singer)}</button>`:''}</div>
      ${q.length?`<ol class="coda">${q.map((x,i)=>`<li data-q="${x.id}"><b>${esc(x.singer)}</b><span>${esc(x.title)}</span><button data-s3="su" ${i?'':'disabled'} aria-label="Prima">↑</button><button data-s3="giu" ${i<q.length-1?'':'disabled'} aria-label="Dopo">↓</button><button data-s3="togli" aria-label="Togli dalla coda">✕</button></li>`).join('')}</ol>`
        :`<p class="nota">${S.songs.length?'La coda è vuota. Scrivi un nome, scegli una canzone e aggiungila.':'Prima aggiungi qualche canzone alla scaletta.'}</p>`}
      ${S.songs.length?`<form class="aggiungi">${campoNome('n')}<select name="c" aria-label="Canzone">${S.songs.map(s=>`<option value="${esc(s.id)}">${esc(s.title)}${s.artist?', '+esc(s.artist):''}</option>`).join('')}</select><button class="tasto">Metti in coda</button></form>`:''}</section>
      <section><div class="cima"><h1>Classifica</h1></div>
      ${c.length?`<ol class="classifica">${c.map((x,i)=>`<li class="${x.media!=null&&x.media===vince?'primo':''}"><i>${i+1}</i><b>${esc(x.nome)}</b><span>${canzoni(x.n)}</span><strong>${x.media??'–'}</strong></li>`).join('')}</ol><p class="nota">Conta la media dei voti.</p>
      <details><summary>Tutte le esibizioni</summary><ul>${[...S.party.done].reverse().map(d=>`<li><span>${esc(d.singer)}, ${esc(d.title)}</span><b>${d.score??'–'}</b></li>`).join('')}</ul></details>
      <div class="riga">${S.tv?'<button class="tasto" data-s3="tv">Mostra sulla TV</button>':''}<button class="link via" data-s3="nuova">Nuova serata</button></div>`:'<p class="nota">I voti compaiono qui dopo la prima canzone.</p>'}</section></div></div>`;
  },
  lega(r){
    const f=$('.aggiungi',r);if(f)f.onsubmit=e=>{e.preventDefault();const d=Object.fromEntries(new FormData(f));if(!d.n.trim())return;inCoda(d.c,d.n);disegna();$('.aggiungi [name=n]').focus()};
    r.onclick=async e=>{const b=e.target.closest('[data-s3]');if(!b)return;const q=S.party.queue,i=q.findIndex(x=>x.id==b.closest('[data-q]')?.dataset.q),k=b.dataset.s3;
      if(k==='via')return tocca();
      if(k==='tv')return call('tv',{classifica:classifica()});
      if(k==='nuova'){if(!await chiedi('Cominciare una nuova serata?','La coda e la classifica si svuotano. Canzoni e riprese restano.','Nuova serata',true))return;S.party.queue=[];S.party.done=[];S.turno=S.cantato=null}
      if(k==='su')q.splice(i-1,0,q.splice(i,1)[0]);if(k==='giu')q.splice(i+1,0,q.splice(i,1)[0]);if(k==='togli')q.splice(i,1);
      salvaSerata();disegna()};
  }
};
/** Apre la canzone di chi è il primo in coda. Premendo il rosso si canta con il suo nome. */
async function tocca(){
  const x=S.party.queue[0];if(!x||S.rec)return;
  if(!S.songs.some(s=>s.id===x.song)){S.party.queue.shift();salvaSerata();if(S.page==='serata')disegna();return errore(`«${x.title}» non c'è più nella scaletta: l'ho tolta dalla coda.`)}
  S.cantato=null;S.turno=x;await apri(x.song);
  if(song()?.id!==x.song){S.turno=null;return}
  cerca(0);tvTurno();
}
const tvTurno=()=>S.tv&&S.turno&&call('tv',{turno:{nome:S.turno.singer,titolo:S.turno.title}}).catch(()=>{});
/** La ripresa è finita e ha un voto: si segna e si passa al prossimo. */
function haCantato(){
  const t=S.turno;if(!t||song()?.id!==t.song)return;
  const v=ripresa()?.score?.total??null;S.turno=null;S.cantato={...t,score:v,take:song().active};
  S.party.queue=S.party.queue.filter(x=>x.id!==t.id);S.party.done.push({...t,score:v});salvaSerata();
  const n=S.party.queue[0];if(S.tv)call('tv',n?{poi:{nome:n.singer,titolo:n.title}}:{fine:classifica()}).catch(()=>{});
}
/** Non vale: si toglie il voto e si ricanta. */
function ripeti(){
  const t=S.cantato;if(!t)return;S.cantato=null;S.party.done=S.party.done.filter(x=>x.id!==t.id);
  const x={id:t.id,song:t.song,title:t.title,singer:t.singer,score:null};S.party.queue.unshift(x);S.turno=x;salvaSerata();disegna();cerca(0);tvTurno();
}
P.filaSerata=()=>{
  if(S.turno&&song().id===S.turno.song)return `<strong>${S.rec?'Canta '+esc(S.turno.singer):'Tocca '+esc(aChi(S.turno.singer))}</strong>`;
  const c=S.cantato;if(!c||song().id!==c.song)return'';const n=S.party.queue[0];
  return `<strong>${esc(c.singer)}${c.score!=null?`: ${c.score} punti`:' ha cantato'}</strong><button class="tasto piccolo" data-s4="ripeti">Ripeti</button><button class="tasto piccolo oro" data-s4="${n?'avanti':'fine'}">${n?`Prossimo: ${esc(n.singer)}`:'Classifica'}</button>`;
};
document.addEventListener('click',e=>{const k=e.target.closest('[data-s4]')?.dataset.s4;if(k)({ripeti,avanti:tocca,fine:()=>vai('serata')})[k]()});

// ───────────────────────── Video karaoke ─────────────────────────
AZ.video=async()=>{
  const s=song(),voce=!!S.v.voice,t=ripresa();
  const r=await finestra(`<h2>Video karaoke</h2><p>Un file MP4 in Full HD con il testo che scorre a tempo${s.guide?' e le note':''}, da guardare in TV o da mandare a chi vuoi.</p>
    ${s.lyrics.length?'':'<p class="nota" style="color:var(--rosa)">Questa canzone non ha il testo: nel video ci sarebbero solo il titolo e le note.</p>'}
    <div class="opz">${voce?'<label><input type="radio" name="w" value="mix" checked><b>Con la tua voce</b><small>La canzone finita, come la senti nel Mix</small></label>':''}<label><input type="radio" name="w" value="base" ${voce?'':'checked'}><b>Solo la base</b><small>Per farla cantare ad altri</small></label></div>
    <label class="c">Chi canta<input type="text" name="n" maxlength="40" value="${esc(duo()?duo().names.join(' e '):t?.singer||store.get('firma',''))}" placeholder="Facoltativo, compare nel titolo"></label>
    ${voce&&conImmagini()?`<div data-cam><label class="leva"><input type="checkbox" name="cam" checked><span>Con le immagini della webcam</span></label><label class="corsoio" style="margin-top:12px"><span>Sincronia</span><input type="range" name="ms" min="-300" max="300" step="10" value="${S.set.s.cam_ms||0}"><output></output></label><p class="nota">Se nel video le labbra arrivano dopo la voce sposta il cursore a destra, se arrivano prima a sinistra.</p></div>`:''}
    ${t?.score?'<label class="leva"><input type="checkbox" name="v" checked><span>Mostra il voto alla fine</span></label>':''}`,{ok:'Scegli dove salvarlo',dopo:d=>{const f=$('form',d),u=()=>{const b=f.w.value==='base';f.n.closest('label').hidden=b;if(f.v)f.v.closest('label').hidden=b;const c=$('[data-cam]',d);if(c){c.hidden=b;f.ms.closest('label').hidden=!f.cam.checked;c.lastElementChild.hidden=!f.cam.checked;f.ms.nextElementSibling.textContent=(f.ms.value>0?'+':'')+f.ms.value+' ms'}};f.oninput=u;u()}});
  if(!r)return;const base=r.w==='base',n=base?'':(r.n||'').trim();if(!base&&!t?.singer)store.set('firma',n);
  const p=await Api.save('Salva il video',((s.artist?s.artist+' - ':'')+s.title+(base?' (karaoke)':'')).replace(/[\\/:*?"<>|]/g,' ')+'.mp4',[{name:'Video MP4',extensions:['mp4']}]);
  if(p)prova(async()=>{if(r.ms!=null&&+r.ms!==S.set.s.cam_ms)S.set=await call('settings_set',{cam_ms:+r.ms});await call('video',{path:p,what:r.w,vote:!!r.v&&!base,singer:n,face:!!r.cam&&!base})});
};
