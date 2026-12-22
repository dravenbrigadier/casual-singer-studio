// Le pagine: ognuna ha html(), lega(root) e, se serve, passo(pos, dt).
'use strict';
const song=()=>S.v?.song,ripresa=()=>song()?.takes.find(t=>t.id===song().active);
const COL=['#a83a28','#1f5c86','#4d6b33','#8a5a1c','#5b3f73','#2c6e6a'];
const colore=s=>COL[[...s].reduce((a,c)=>(a*31+c.charCodeAt(0))>>>0,7)%COL.length];
const P={};

// ───────────────────────── Canzoni ─────────────────────────
P.canzoni={
  html(){
    return `<div class="pagina scorre"><div class="scaffale">
    <button class="scatola nuova" data-act="nuova"><span style="color:inherit">Nuova canzone</span><small>Scegli un file audio o MIDI, o trascinalo qui</small></button>
    <button class="scatola nuova" data-act="link"><span style="color:inherit">Da un link</span><small>YouTube e altri siti, o l'indirizzo di un file</small></button>
    ${S.songs.map(s=>{const t=s.takes.filter(t=>t.score).sort((a,b)=>b.score.total-a.score.total)[0];return `<div class="scatola" role="button" tabindex="0" data-song="${esc(s.id)}" style="--col:${colore(s.id)}">
      <b>${esc(s.title)}</b><span>${esc(s.artist||(s.guide?'':'Base già pronta'))}</span>
      <div class="fondo"><span>${mmss(s.dur)}, ${s.takes.length===1?'1 ripresa':s.takes.length+' riprese'}</span>${t?`<span class="punti" title="Il punteggio migliore">${t.score.total}</span>`:''}</div>
      <button class="menu" data-menu="${esc(s.id)}" aria-label="Rinomina o elimina ${esc(s.title)}">⋯</button></div>`}).join('')}
    </div></div>`;
  },
  lega(r){
    r.onclick=e=>{const m=e.target.closest('[data-menu]'),s=e.target.closest('[data-song]');if(m)menuCanzone(m.dataset.menu);else if(s)apri(s.dataset.song)};
    r.onkeydown=e=>{if(e.key==='Enter'&&e.target.dataset.song)apri(e.target.dataset.song)};
  }
};
async function apri(id){
  if(S.rec)return errore('Ferma prima la registrazione.');
  await prova(async()=>{document.body.style.cursor='progress';try{S.v=await call('open',{id});S.live=[];S.pos=0;S.orig=-60;call('fader',{i:1,db:-60})}finally{document.body.style.cursor=''}vai('registra');faders();if(song().takes.length)lavora()});
}
async function menuCanzone(id){
  const s=S.songs.find(x=>x.id===id);
  const r=await finestra(`<h2>${esc(s.title)}</h2><label class="c">Titolo<input type="text" name="title" value="${esc(s.title)}" required></label><label class="c">Artista<input type="text" name="artist" value="${esc(s.artist)}"></label><button type="button" class="link" data-del style="align-self:start;color:var(--rosso-s)">Elimina la canzone e le sue riprese</button>`,{ok:'Salva',dopo:d=>{$('[data-del]',d).onclick=()=>{d.close();elimina(s)}}});
  if(r)prova(async()=>{S.songs=await call('rename',{id,...r});if(song()?.id===id){song().title=r.title;song().artist=r.artist}disegna()});
}
async function elimina(s){
  if(!await chiedi(`Eliminare «${s.title}»?`,`Si cancellano la base e ${s.takes.length===1?'la ripresa registrata':`le ${s.takes.length} riprese registrate`}. Il file originale della canzone e i brani già esportati restano. Non si può annullare.`,'Elimina',true))return;
  prova(async()=>{const o=song()?.id===s.id;S.songs=await call('delete',{id:s.id});if(o)S.v=null;disegna();faders()});
}
const MIDI=['mid','midi','kar','rmi'];
const SCELTE=()=>`<div class="opz">
    <label><input type="radio" name="mode" value="canzone" checked><b>Canzone con la voce</b><small>L'IA toglie il cantante e ne ricava la melodia: serve per il punteggio e per intonarti sull'originale.</small></label>
    <label><input type="radio" name="mode" value="base"><b>Base già pronta</b><small>Non c'è voce da togliere. L'intonazione segue la tonalità del brano.</small></label></div>
    <div data-c style="display:grid;gap:11px">
    <label class="leva"><input type="checkbox" name="high" checked><span>Qualità alta <span class="nota">(due reti invece di una, tempo doppio)</span></span></label>
    <label class="leva"><input type="checkbox" name="choirs"><span>Conserva i cori nella base</span></label>
    <label class="leva"><input type="checkbox" name="lyrics" ${has('testo')?'checked':''}><span>Trascrivi il testo a tempo</span></label></div>
    <p class="nota" data-s></p>`;
const legaScelte=(d,link)=>{const f=$('form',d),upd=()=>{$('[data-c]',d).hidden=f.mode.value==='base';const n=serve(f),t=[];
  if(link&&!S.link)t.push('il componente per i link, circa 60 MB');if(n.length)t.push(`${n.length===1?'un modello IA':n.length+' modelli IA'}, ${mb(n.reduce((a,m)=>a+m.size,0))}`);
  $('[data-s]',d).textContent=t.length?`Prima scarico ${t.join(' e ')}. Succede una volta sola.`:''};f.oninput=upd;upd()};
/** Scarica ciò che manca, un pezzo alla volta, poi importa. */
function importa(r,path,link){
  const o={path,mode:r.mode,high:!!r.high,choirs:!!r.choirs,lyrics:!!r.lyrics},ids=serveId(o).filter(i=>!has(i)),passi=[];
  if(link&&!S.link)passi.push(()=>call('link_install'));if(ids.length)passi.push(()=>call('model_get',{ids}));passi.push(()=>call('import',o));
  const avanti=()=>{const f=passi.shift();S.dopo=passi.length?avanti:null;prova(f)};avanti();
}
async function nuova(path){
  path=path||await Api.open('Scegli una canzone, una base o un MIDI','Audio e MIDI',['mp3','m4a','aac','flac','wav','ogg','aif','aiff','mp4','mka',...MIDI]);
  if(!path)return;
  const f=String(path).split(/[\\/]/).pop();
  if(MIDI.includes(f.split('.').pop().toLowerCase()))return nuovaMidi(path,f);
  const r=await finestra(`<h2>${esc(f)}</h2>${SCELTE()}`,{ok:'Prepara la canzone',dopo:d=>legaScelte(d)});
  if(r)importa(r,path);
}
async function daLink(){
  const r=await finestra(`<h2>Canzone da un link</h2><label class="c">Indirizzo<input type="url" name="url" required pattern="https?://.+" placeholder="https://" autocomplete="off" spellcheck="false"></label>${SCELTE()}
    <p class="nota">Scarica solo ciò che hai il diritto di usare. YouTube, per esempio, non permette di scaricare i contenuti senza autorizzazione.</p>`,{ok:'Prepara la canzone',dopo:d=>legaScelte(d,true)});
  if(r)importa(r,r.url.trim(),true);
}
/** Scelte di un MIDI: quale parte è la melodia, se tenerla nella base, a che velocità suonarlo. */
const partiMidi=(i,x)=>i.voices.map(v=>`<option value="${v.track},${v.ch}" ${x&&x.track===v.track&&x.ch===v.ch?'selected':''}>${esc(v.name)}, ${v.notes} note</option>`).join('');
const campiMidi=(i,o,fermo)=>`<label class="c">Melodia da cantare<select name="melody"><option value="">Nessuna: solo la base</option>${partiMidi(i,o.melody)}</select></label>
  <p class="nota">${i.guess?'È quella che segue meglio le parole. Se non è giusta scegline un\'altra.':'Non ho riconosciuto con sicurezza la melodia: se la conosci, sceglila tu. Serve per il punteggio e per intonarti.'}</p>
  <label class="leva"><input type="checkbox" name="keep" ${o.keep?'checked':''}><span>Lascia la melodia anche nella base</span></label>
  <label class="c">Controcanto<select name="harmony"><option value="">Nessuno</option>${partiMidi(i,o.harmony)}</select></label>
  <p class="nota">È la linea scritta per vocoder e armonizzatore, di solito sul canale 5. ${!i.harmony?'Qui non l\'ho riconosciuta: se c\'è, sceglila tu.':o.harmony?'La tua voce la canterà nei cori.':`L\'ho trovata sul canale ${i.harmony.ch+1}: sceglila per farla cantare alla tua voce nei cori.`}</p>
  <label class="leva"><input type="checkbox" name="keep_harmony" ${o.keep_harmony?'checked':''}><span>Lascia anche quella nella base</span></label>
  <label class="c">Velocità <span style="display:flex;gap:12px;align-items:center"><input type="range" name="speed" min="50" max="150" value="${Math.round(o.speed*100)}" ${fermo?'disabled':''} style="flex:1"><output data-v>${Math.round(o.speed*100)}%</output></span></label>${fermo?'<p class="nota">La velocità si cambia prima di registrare: le riprese fatte andrebbero fuori tempo.</p>':''}`;
const legaMidi=d=>{const v=$('[name=speed]',d);v.oninput=()=>$('[data-v]',d).textContent=v.value+'%'};
const datiMidi=(r,old)=>{const parte=x=>{const[t,c]=(x||'').split(',');return x?{track:+t,ch:+c}:null};return{melody:parte(r.melody),keep:!!r.keep,harmony:parte(r.harmony),keep_harmony:!!r.keep_harmony,speed:r.speed?+r.speed/100:old.speed}};
async function nuovaMidi(path,f){
  const i=await prova(()=>call('midi_info',{path}));if(!i)return;
  const o={melody:i.guess,keep:false,harmony:i.harmony,keep_harmony:false,speed:1};
  const r=await finestra(`<h2>${esc(i.title||f)}</h2><p>${mmss(i.dur)}, ${i.lyrics?`${i.lyrics} righe di testo`:'senza testo'}</p>${campiMidi(i,o)}`,{ok:'Prepara la canzone',dopo:legaMidi});
  if(r)prova(()=>call('import',{path,midi:datiMidi(r,o)}));
}
async function opzioniMidi(){
  const i=await prova(()=>call('midi_now'));if(!i)return;
  const r=await finestra(`<h2>Melodia, controcanto e velocità</h2>${campiMidi(i,i.opts,song().takes.length>0)}`,{ok:'Applica',dopo:legaMidi});
  if(r)prova(()=>call('midi_set',{midi:datiMidi(r,i.opts)}));
}
const serveId=o=>o.mode==='base'?[]:[...(o.choirs?['cori']:['base',...(o.high?['voce']:[])]),...(o.lyrics?['testo']:[])];
const serve=f=>{const ids=serveId({mode:f.mode.value,high:f.high.checked,choirs:f.choirs.checked,lyrics:f.lyrics.checked});return S.models.filter(m=>ids.includes(m.id)&&!m.here)};

// ───────────────────────── Registra ─────────────────────────
P.registra={
  html(){
    const s=song(),l=s.lyrics;
    return `<div class="pagina due"><div class="colonna">
      <div class="foglio leggio"><div class="testata"><b>${esc(s.title)}</b><span class="nota">${esc(s.artist)}</span><button class="link spinta" data-act="testo">${l.length?'Modifica il testo':'Aggiungi il testo'}</button></div>
      ${l.length?`<div class="righe"><ol>${l.map((x,i)=>`<li data-l="${i}">${x.words.map(w=>`<span class="p">${esc(w.text)}</span>`).join(' ')}</li>`).join('')}</ol></div>`
        :`<div class="vuoto"><h2>Il leggio è vuoto</h2><p>${s.guide&&!s.midi?'L\'IA può scrivere le parole ascoltando la canzone, oppure puoi incollare il testo.':'Incolla il testo o importa un file LRC: comparirà qui a tempo.'}</p>${s.guide&&!s.midi?'<button class="tasto carta" data-act="trascrivi">Trascrivi il testo</button>':''}</div>`}</div>
      <div class="foglio registratore"><canvas aria-label="Melodia da seguire e la tua voce"></canvas></div></div>
      <div class="colonna scorre">
      ${P.voto()}
      <div class="pannello viti"><h3>Cuffia e microfono</h3><div class="elenco" style="gap:12px">
        <label class="leva"><input type="checkbox" data-r="orig" ${S.orig>-40?'checked':''} ${s.guide?'':'disabled'}><span>${s.midi?'Senti anche la melodia':'Senti anche il cantante originale'}</span></label>
        <label class="leva"><input type="checkbox" data-r="mon" ${store.get('mon',false)?'checked':''}><span>Senti la tua voce mentre canti</span></label>
        <div data-cuffia style="display:grid;gap:8px" ${store.get('mon',false)?'':'hidden'}>${[['gain','Volume'],['rev','Riverbero']].map(([k,n])=>`<label class="corsoio"><span>${n}</span><input type="range" min="0" max="100" data-h="${k}" value="${Math.round(cuffia()[k]*100)}"><output>${Math.round(cuffia()[k]*100)}%</output></label>`).join('')}
        <div class="scelta" style="justify-self:start">${AMBIENTI.map(([k,n])=>`<button data-amb="${k}" aria-pressed="${cuffia().space===k}" style="padding:5px 8px">${n}</button>`).join('')}</div><p class="nota" data-lag></p></div>
        <label class="leva"><input type="checkbox" data-r="count" ${S.set.s.count?'checked':''}><span>Quattro battiti prima di partire</span></label>
        <div class="riga"><button class="tasto piccolo" data-act="misura">Misura il ritardo</button><span class="nota">${S.set.measured?`${String(S.set.delay).replace('.',',')} ms`:'da fare una volta'}</span></div>${s.midi?'<div><button class="tasto piccolo" data-act="midi">Melodia, controcanto, velocità</button></div>':''}</div></div>
      ${P.riprese()}</div></div>`;
  },
  lega(r){
    this.c=new Carta($('.registratore canvas',r));[this.c.lo,this.c.hi]=this.c.estremi(S.v,[...S.v.guideNotes,...S.v.lines.flat()]);
    this.ol=$('.righe ol',r);this.now=-2;
    if(this.ol)this.ol.onclick=e=>{const l=e.target.closest('li');if(l&&!S.rec)cerca(song().lyrics[l.dataset.l].start-.4)};
    r.onchange=e=>{const k=e.target.dataset.r,on=e.target.checked;
      if(k==='orig'){S.orig=on?-8:-60;call('fader',{i:1,db:S.orig});faders()}
      if(k==='mon'){store.set('mon',on);$('[data-cuffia]',r).hidden=!on;ritorno()}
      if(k==='count')prova(async()=>{S.set=await call('settings_set',{count:on?4:0})})};
    const salva=x=>{store.set('cuffia',{...cuffia(),...x});ritorno()};
    r.oninput=e=>{const k=e.target.dataset.h;if(k){salva({[k]:e.target.value/100});e.target.nextElementSibling.textContent=e.target.value+'%'}};
    $$('[data-amb]',r).forEach(b=>b.onclick=()=>{salva({space:b.dataset.amb});$$('[data-amb]',r).forEach(x=>x.setAttribute('aria-pressed',x===b))});ritardo();
    P.legaRiprese(r);this.passo(S.pos);
  },
  passo(pos){
    const c=this.c;if(!c)return;c.span=9;c.t0=pos-2.6;c.fondo();
    S.v.lines.flat().forEach(n=>{if(n.end>c.t0&&n.start<c.t0+c.span)c.barra(n,n.midi,pos>n.end?'#a8701a40':'#a8701a8c',null,.26)});
    S.v.guideNotes.forEach(n=>{if(n.end<c.t0||n.start>c.t0+c.span)return;const ok=pos>n.end;c.barra(n,n.midi,ok?'#1f5c8655':'#1f5c86cc')});
    if(S.rec||S.live.length){const a=S.live.filter(p=>p.t>=c.t0&&p.t<=c.t0+c.span),g=c.g;g.strokeStyle='#d0301f';g.lineWidth=3;g.lineCap='round';g.lineJoin='round';g.beginPath();let q=null;for(const p of a){const x=c.x(p.t),y=c.y(p.y);q&&p.t-q.t<.12&&Math.abs(p.y-q.y)<3?g.lineTo(x,y):(g.moveTo(x,y),g.lineTo(x+.1,y));q=p}g.stroke()}
    else if(S.v.voice)c.linea(S.v.voice.sung,'#d0301f99',2);
    c.testina(pos);
    if(!S.v.guideNotes.length&&!S.v.voice){const g=c.g;g.fillStyle='#5d6468';g.font='400 16px Targa';g.textAlign='center';g.fillText('Qui comparirà la tua voce mentre canti',c.w/2,c.h/2)}
    const l=song().lyrics;if(!this.ol||!l.length)return;
    let i=l.findIndex(x=>pos<x.end+.15);if(i<0)i=l.length-1;
    // Nelle pause lunghe la riga successiva si prepara in anticipo
    if(i!==this.now){this.now=i;[...this.ol.children].forEach((e,k)=>{e.classList.toggle('ora',k===i);e.classList.toggle('fatta',k<i);if(k!==i)$$('.p',e).forEach(p=>p.style.setProperty('--f',0))});
      const e=this.ol.children[i],box=this.ol.parentElement;requestAnimationFrame(()=>{this.ol.style.transform=`translateY(${box.clientHeight*.42-e.offsetTop-e.offsetHeight/2}px)`})}
    const e=this.ol.children[i];$$('.p',e).forEach((p,k)=>{const w=l[i].words[k];if(w)p.style.setProperty('--f',Math.min(1,Math.max(0,(pos-w.start)/Math.max(.05,w.end-w.start))).toFixed(3))});
  }
};
P.voto=()=>{
  const t=ripresa(),s=t?.score;if(!s)return'';
  const c=Math.round(s.cents),l=Math.round(s.late);
  const dire=[];
  if(s.pitch<70)dire.push('Molte note sono lontane dall\'originale: ascolta la guida e riprova piano.');
  else if(Math.abs(c)>=12)dire.push(c<0?'Tendi a restare un po\' calante.':'Tendi a salire un po\' sopra la nota.');
  if(Math.abs(l)>=45)dire.push(l>0?'Entri spesso in ritardo.':'Entri spesso in anticipo.');
  if(s.cover<75)dire.push('Hai lasciato fuori alcune note.');
  return `<div class="foglio" style="padding:16px 18px"><div class="voto"><span class="n">${s.total}</span>${[['Intonazione',s.pitch],['Tempo',s.timing],['Note cantate',s.cover]].map(([n,v])=>`<div><span>${n}</span><i style="--v:${v}%" title="${v}"></i></div>`).join('')}</div>${dire.length?`<p class="nota" style="margin-top:10px">${dire.join(' ')}</p>`:''}${t.clipped?'<p class="nota" style="margin-top:8px;color:var(--rosso-s)">Il microfono era troppo forte: abbassa il volume di ingresso o allontanati un po\'.</p>':''}</div>`;
};
P.riprese=()=>{
  const s=song();if(!s.takes.length)return`<p class="nota" style="padding:4px 6px">Premi il tasto rosso e canta. Quando fermi, la voce viene intonata, ripulita e mixata da sola.</p>`;
  return `<ul class="riprese">${[...s.takes].reverse().map(t=>`<li class="ripresa ${t.id===s.active?'attiva':''}" data-take="${t.id}" role="button" tabindex="0" aria-pressed="${t.id===s.active}"><b>${esc(t.name)}</b>${t.score?`<span class="v">${t.score.total}</span>`:''}<button data-tm="${t.id}" aria-label="Rinomina o elimina ${esc(t.name)}">⋯</button></li>`).join('')}</ul>
  ${s.guide&&s.takes.filter(t=>t.score&&t.name!=='Il meglio').length>1?'<button class="tasto" data-act="meglio" title="Per ogni frase prende la ripresa cantata meglio">Unisci le frasi migliori</button>':''}`;
};
P.legaRiprese=r=>r.addEventListener('click',async e=>{
  const m=e.target.closest('[data-tm]'),t=e.target.closest('[data-take]');
  if(m){const k=song().takes.find(x=>x.id==m.dataset.tm);
    const o=await finestra(`<h2>${esc(k.name)}</h2><label class="c">Nome<input type="text" name="name" value="${esc(k.name)}" maxlength="40" required></label><button type="button" class="link" data-del style="align-self:start;color:var(--rosso-s)">Elimina la ripresa</button>`,{ok:'Salva',dopo:d=>{$('[data-del]',d).onclick=async()=>{d.close();if(await chiedi(`Eliminare «${k.name}»?`,'La registrazione si cancella dal disco. Non si può annullare.','Elimina',true))prova(async()=>{const v=await call('take_delete',{id:k.id});if(v&&v.song){S.v=v;disegna()}})}}});
    if(o)prova(async()=>{S.v=await call('take_name',{id:k.id,name:o.name});disegna()});
  }else if(t&&+t.dataset.take!==song().active)prova(async()=>{song().active=+t.dataset.take;S.live=[];disegna();await call('take',{id:song().active})});
});

// ───────────────────────── Intonazione ─────────────────────────
potF.speed=v=>v<8?'subito':Math.round(v)+' ms';
P.intonazione={
  html(){
    const s=song(),t=s.tune,v=S.v.voice;
    if(!v)return senzaVoce();
    return `<div class="pagina due"><div class="colonna">
      <div class="foglio grafico"><canvas aria-label="Note cantate. Trascina una nota per spostarla"></canvas></div>
      <div class="foglio panorama"><canvas></canvas></div>
      <div class="riga nota"><span>Trascina una nota per cambiarla, doppio clic per rimetterla com'era. Rotella per ingrandire.</span><button class="link spinta" data-act="note-reset" ${ripresa()?.notes.length?'':'hidden'}>Annulla le modifiche a mano</button></div></div>
      <div class="colonna scorre">
      <div class="pannello viti"><h3>Segui</h3><div class="scelta" data-s="follow">${[['melodia','Originale'],['scala','Tonalità'],['cromatica','Semitoni']].map(([k,n])=>`<button data-v="${k}" aria-pressed="${t.follow===k}" ${k==='melodia'&&!s.guide?'disabled':''}>${n}</button>`).join('')}</div>
      <label class="leva" style="margin:14px 0"><input type="checkbox" data-t="on" ${t.on?'checked':''}><span>Correzione attiva</span></label>
      <div class="pots" style="justify-content:center">${pot({id:'amount',nome:'Precisione',v:t.amount,def:.85})}${pot({id:'speed',nome:'Aggancio',v:t.speed,min:0,max:250,def:60,step:5})}${pot({id:'steady',nome:'Fermezza',v:t.steady,def:.5})}${pot({id:'vibrato',nome:'Vibrato',v:t.vibrato,def:1})}</div>
      <div class="riga" style="margin-top:14px"><button class="tasto piccolo" data-p="naturale">Naturale</button><button class="tasto piccolo" data-p="precisa">Precisa</button><button class="tasto piccolo" data-p="robot">Effetto robot</button></div></div>
      ${P.tonalita()}
      <div class="pannello viti"><h3>Sincronia della ripresa</h3><div class="riga"><button class="tasto piccolo" data-n="-10" title="Sposta la voce più avanti nel tempo">Ritarda</button><output style="min-width:64px;text-align:center">${Math.round(ripresa().nudge)} ms</output><button class="tasto piccolo" data-n="10" title="Sposta la voce più indietro nel tempo">Anticipa</button></div></div>
      </div></div>`;
  },
  lega(r){
    const c=this.c=new Carta($('.grafico canvas',r)),v=S.v;if(!v.voice)return;
    if(!this.vista||this.id!==song().id+song().active){this.vista={t0:Math.max(0,(v.voice.notes[0]?.start??0)-1),span:12};this.id=song().id+song().active}
    Object.assign(c,this.vista);
    const m=[...v.voice.notes.map(n=>n.midi),...v.voice.notes.map(n=>n.to)].sort((a,b)=>a-b);const a=m[Math.floor(m.length*.02)]??50,b=m[Math.ceil(m.length*.98)-1]??70,h=Math.max(7,(b-a)/2+3);c.lo=(a+b)/2-h;c.hi=(a+b)/2+h;
    // L'originale si mostra nell'ottava di chi canta
    this.oct=0;if(v.guideNotes.length){const d=[];v.voice.notes.forEach(n=>{const g=v.melody[Math.round((n.start+n.end)/2/.016)];if(g)d.push(Math.round((n.to-g)/12))});d.sort((a,b)=>a-b);this.oct=12*(d[d.length>>1]||0)}
    const el=c.c;
    const sopra=e=>{const q=el.getBoundingClientRect(),x=e.clientX-q.left,y=e.clientY-q.top,t=c.t(x);const i=v.voice.notes.findIndex(n=>t>=n.start-.01&&t<=n.end+.01&&Math.abs(c.m(y)-n.to)<Math.max(.7,9/c.h*(c.hi-c.lo)));return[i,t,c.m(y)]};
    el.onpointermove=e=>{if(!c.drag)el.style.cursor=sopra(e)[0]>=0?'ns-resize':'crosshair'};
    el.onpointerdown=e=>{const[i,t,m]=sopra(e);if(i<0){cerca(t);return}el.setPointerCapture(e.pointerId);const n=v.voice.notes[i],from=n.to;c.drag={i};
      el.onpointermove=q=>{const y=q.clientY-el.getBoundingClientRect().top,ce=song().key.cents/100;n.to=q.altKey?from+c.m(y)-m:Math.round(from+c.m(y)-m-ce)+ce};
      el.onpointerup=()=>{c.drag=null;el.onpointermove=e=>{el.style.cursor=sopra(e)[0]>=0?'ns-resize':'crosshair'};el.onpointerup=null;if(Math.abs(n.to-from)>.02)prova(()=>call('note',{i,to:n.to}))}};
    el.ondblclick=e=>{const[i]=sopra(e);if(i>=0&&v.voice.notes[i].edited)prova(()=>call('note',{i,to:null}))};
    el.onwheel=e=>{e.preventDefault();const V=this.vista;if(e.shiftKey||Math.abs(e.deltaX)>Math.abs(e.deltaY))V.t0+=(e.deltaX||e.deltaY)/600*V.span;else{const x=e.clientX-el.getBoundingClientRect().left,t=c.t(x),k=Math.exp(e.deltaY*.0012),z=Math.min(song().dur,Math.max(2,V.span*k));V.t0=t-(t-V.t0)*z/V.span;V.span=z}V.t0=Math.min(song().dur-V.span*.5,Math.max(-.5,V.t0));Object.assign(c,V)};
    const p=$('.panorama',r);const vai=e=>{const q=p.getBoundingClientRect();this.vista.t0=Math.max(-.5,(e.clientX-q.left)/q.width*song().dur-this.vista.span/2);Object.assign(c,this.vista)};
    p.onpointerdown=e=>{p.setPointerCapture(e.pointerId);vai(e);p.onpointermove=vai;p.onpointerup=()=>p.onpointermove=null};
    pots(r,(k,x,fine)=>{song().tune[k]=x;if(fine)regola('tune')});
    r.onclick=e=>{const b=e.target.closest('button');if(!b)return;const T=song().tune;
      if(b.dataset.v){T.follow=b.dataset.v;regola('tune');disegna()}
      const pr={naturale:{amount:.7,speed:90,steady:.3,vibrato:1},precisa:{amount:1,speed:45,steady:.7,vibrato:.8},robot:{amount:1,speed:0,steady:1,vibrato:0}}[b.dataset.p];if(pr){Object.assign(T,pr,{on:true});regola('tune');disegna()}
      if(b.dataset.n)prova(()=>call('nudge',{ms:ripresa().nudge+ +b.dataset.n}))};
    P.legaTono(r);r.addEventListener('change',e=>{if(e.target.dataset.t){song().tune.on=e.target.checked;regola('tune')}});
  },
  passo(pos){
    const c=this.c,v=S.v;if(!c||!v?.voice)return;
    if(S.play&&!c.drag&&(pos>c.t0+c.span*.92||pos<c.t0)){this.vista.t0=c.t0=Math.max(-.5,pos-c.span*.1)}
    c.fondo();
    v.guideNotes.forEach(n=>{if(n.end>c.t0&&n.start<c.t0+c.span)c.barra(n,n.midi+this.oct,'#1f5c862b',null,.5)});
    c.linea(v.voice.curve,'#5d646888',1.6,[3,3]);
    v.voice.notes.forEach((n,i)=>{if(n.end<c.t0||n.start>c.t0+c.span)return;const[x,y,w,h]=c.barra(n,n.to,n.edited?'#ffe14dcc':'#d0301f2e',c.drag?.i===i?'#1e2327':'#d0301faa',.36);if(n.edited||c.drag?.i===i){c.g.fillStyle='#4a1610';c.g.font='600 14px Targa';c.g.textAlign='center';c.g.textBaseline='middle';c.g.fillText(nome(n.to),x+w/2,y+h+11)}});
    c.linea(v.voice.sung,'#d0301f',2.4);
    c.testina(pos);
    panorama($('.panorama canvas'),v.guidePeaks||v.peaks,song().dur,pos,[c.t0,c.t0+c.span],v.voice.peaks);
  }
};
P.tonalita=()=>{const s=song(),k=(s.key.tonic+s.transpose+144)%12;return `<div class="pannello viti"><h3>Tonalità</h3><div class="campo" style="grid-template-columns:112px minmax(0,1fr)"><span>Del brano</span><select data-k aria-label="Tonalità del brano">${[0,1].map(m=>NOTE.map((n,i)=>`<option value="${i},${m}" ${i===k&&!!m===s.key.minor?'selected':''}>${n} ${m?'minore':'maggiore'}</option>`).join('')).join('')}</select>
  <span>Sposta la base</span><div class="riga" style="gap:6px"><button class="tasto piccolo" data-tr="-1" aria-label="Abbassa di un semitono">−</button><output style="min-width:30px;text-align:center">${s.transpose>0?'+':''}${s.transpose}</output><button class="tasto piccolo" data-tr="1" aria-label="Alza di un semitono">+</button></div></div><p class="nota" style="margin-top:10px">Se la canzone è troppo alta o troppo bassa per te, sposta la base prima di cantare.</p></div>`};
P.legaTono=r=>{
  r.addEventListener('change',e=>{if('k'in e.target.dataset){const[t,m]=e.target.value.split(',');prova(()=>call('key',{tonic:+t,minor:m==='1'}))}});
  r.addEventListener('click',e=>{const b=e.target.closest('[data-tr]');if(b)prova(()=>call('transpose',{n:song().transpose+ +b.dataset.tr}))});
};
const senzaVoce=()=>`<div class="pagina due"><div class="foglio" style="display:grid"><div class="vuoto">${song().takes.length?'<h2>Preparo la ripresa</h2><p>Ancora un momento: la voce sta passando per pulizia, intonazione e mix.</p>':'<h2>Prima canta</h2><p>Registra una ripresa: qui troverai la tua voce, già lavorata, da ritoccare come vuoi.</p><button class="tasto carta" data-go="registra">Vai alla registrazione</button>'}</div></div><div class="colonna">${P.tonalita()}</div></div>`;

// ───────────────────────── Cori ─────────────────────────
const CORI={midi1:['Controcanto','voce 1'],midi2:['Controcanto','voce 2'],midi3:['Controcanto','voce 3'],'terza+':['Terza','sopra'],'terza-':['Terza','sotto'],'quinta+':['Quinta','sopra'],'sesta-':['Sesta','sotto'],'ottava+':['Ottava','sopra'],'ottava-':['Ottava','sotto'],'doppia':['Voce','doppia']};
P.cori={
  html(){
    if(!S.v.voice)return senzaVoce();
    return `<div class="pagina scorre" style="align-content:start">${S.v.lines.length?'<p style="max-width:76ch">Il controcanto segue le note scritte nel MIDI per l\'armonizzatore. Nasce dalla tua voce, quindi si sente dove quelle note ci sono e tu stai cantando.</p>':''}<p style="max-width:76ch">${S.v.lines.length?'Gli altri canali li calcola il programma':'Ogni canale canta con te su un\'altra linea'}, sempre dentro la tonalità del brano. Accendi quelli che vuoi: per un ritornello pieno bastano spesso terza sopra, terza sotto e voce doppia.</p>
    <div class="canali">${song().choirs.map((c,i)=>`<div class="pannello viti canale"><button class="tasto ${c.on?'acceso':''}" data-c="${i}" aria-pressed="${c.on}">${CORI[c.kind][0]}<br>${CORI[c.kind][1]}</button>${pot({id:'gain'+i,nome:'Livello',v:c.gain,def:.45})}${pot({id:'pan'+i,nome:'Posizione',v:c.pan,min:-1,max:1,def:0,step:.05})}</div>`).join('')}</div>
    <p class="nota">Il volume di tutti i cori insieme è l'ultimo fader del banco.</p></div>`;
  },
  lega(r){if(!S.v.voice)return P.legaTono(r);
    pots(r,(k,v,fine)=>{const c=song().choirs[+k.slice(-1)];c[k.slice(0,-1)]=v;if(fine&&c.on)regola('choirs')});
    r.onclick=e=>{const b=e.target.closest('[data-c]');if(b){const c=song().choirs[b.dataset.c];c.on=!c.on;b.classList.toggle('acceso',c.on);b.setAttribute('aria-pressed',c.on);regola('choirs')}}}
};
for(let i=0;i<10;i++)potF['pan'+i]=v=>Math.abs(v)<.03?'centro':Math.round(Math.abs(v)*100)+(v<0?' sin.':' des.');

// ───────────────────────── Timbro ─────────────────────────
P.timbro={
  html(){
    const V=S.voice,s=song(),t=s?.timbre;
    const lista=V.list.map(x=>`<div class="pannello voce-ia"><h3>${esc(x.name)}</h3><p class="nota">${x.trained?'Modello pronto.':'Da addestrare.'} ${x.secs<1?'Nessuna registrazione.':`${mmss(x.secs)} di registrazioni.`}${x.secs<300&&!x.trained?' Meglio arrivare a 5-10 minuti.':''}</p>
      <div class="az riga">${x.trained&&s?`<button class="tasto ${t.model===x.name?'acceso':''}" data-usa="${esc(x.name)}" aria-pressed="${t.model===x.name}">${t.model===x.name?'In uso':'Usa'}</button>`:''}<button class="tasto" data-voce="${esc(x.name)}">Registrazioni</button><button class="tasto" data-addestra="${esc(x.name)}" ${V.ready&&x.secs>=120?'':'disabled'} title="${V.ready?(x.secs>=120?'':'Servono almeno due minuti di registrazioni'):'Prima installa il componente'}">${x.trained?'Addestra di nuovo':'Addestra'}</button></div></div>`).join('');
    return `<div class="pagina due"><div class="colonna scorre"><p style="max-width:74ch">Un modello impara la tua voce da 5-10 minuti di registrazioni pulite. Poi ricostruisce ogni ripresa con quel suono: meno stanza, meno microfono, più voce. Registra a volume normale, cantando in tutta la tua estensione.</p>
      ${lista}<div><button class="tasto" data-act="voce-nuova">Nuova voce</button></div>
      ${V.list.length?'<p class="nota" style="max-width:74ch">Usa solo la tua voce, o quella di chi ti ha dato il permesso.</p>':''}</div>
      <div class="colonna"><div class="pannello viti"><h3>Componente della voce</h3>${V.ready?`<div class="riga"><i class="spia verde"></i><span>Installato${V.gpu?', '+esc(V.gpu.replace('NVIDIA GeForce ','')):', senza scheda NVIDIA'}</span></div><button class="link nota" data-act="officina-via" style="margin-top:12px">Disinstalla</button>`
        :`<p class="nota">L'addestramento usa PyTorch, che non sta nel programma. Si scaricano circa 4 GB e ne servono 9 liberi. Serve una scheda NVIDIA.</p><button class="tasto acceso" data-act="officina" style="margin-top:14px">Installa</button>`}</div>
      ${s&&t.model?`<div class="pannello viti"><h3>Quanto si sente</h3><div class="pots" style="justify-content:center">${pot({id:'tamount',nome:'Somiglianza',v:t.amount,def:.7})}</div><div style="text-align:center;margin-top:8px"><button class="link nota" data-usa="">Torna alla voce naturale</button></div></div>`:''}</div></div>`;
  },
  lega(r){
    pots(r,(k,v,fine)=>{song().timbre.amount=v;if(fine)regola('timbre')});
    r.onclick=async e=>{const b=e.target.closest('button');if(!b)return;const d=b.dataset;
      if('usa'in d){song().timbre.model=song().timbre.model===d.usa?'':d.usa;disegna();regola('timbre')}
      if(d.voce)campioni(d.voce);
      if(d.addestra){const o=await finestra(`<h2>Addestrare «${esc(d.addestra)}»?</h2><div class="opz"><label><input type="radio" name="e" value="100"><b>Veloce</b><small>100 passaggi, per una prima prova</small></label><label><input type="radio" name="e" value="250" checked><b>Consigliato</b><small>250 passaggi</small></label><label><input type="radio" name="e" value="500"><b>Lungo</b><small>500 passaggi, utile con più di 10 minuti di voce</small></label></div><p class="nota">La durata dipende dalla scheda video e dalla quantità di registrazioni. Il programma deve restare aperto; puoi annullare quando vuoi.</p>`,{ok:'Addestra'});if(o)prova(()=>call('voice_train',{name:d.addestra,epochs:+o.e}))}
    };
  }
};
async function campioni(name){
  const disegnaLista=d=>{const x=S.voice.list.find(v=>v.name===name);$('[data-lista]',d).innerHTML=(x?.samples.length?x.samples.map((f,i)=>`<div style="display:flex;gap:10px;align-items:center"><span style="flex:1">Registrazione ${i+1}</span><button type="button" class="link" data-via="${esc(f)}">Elimina</button></div>`).join(''):'<p class="nota">Ancora nessuna registrazione.</p>');$('[data-tot]',d).textContent=mmss(x?.secs||0)};
  await finestra(`<h2>Registrazioni di ${esc(name)}</h2><p>Totale <b data-tot></b>. L'obiettivo è tra 5 e 10 minuti, senza musica sotto.</p><div class="riga"><button type="button" class="tasto rosso" data-reg>Registra adesso</button><button type="button" class="tasto carta" data-file>Aggiungi un file</button>${song()?.takes.length?'<button type="button" class="tasto carta" data-rip>Usa le riprese di questa canzone</button>':''}</div><div data-lista class="elenco" style="max-height:34vh;overflow:auto;gap:4px"></div><button type="button" class="link" data-del style="align-self:start;color:var(--rosso-s)">Elimina questa voce</button>`,{ok:'',no:'Chiudi',dopo:d=>{
    disegnaLista(d);let on=false;const b=$('[data-reg]',d);S.finestra=()=>d.open&&disegnaLista(d);
    b.onclick=()=>prova(async()=>{if(!on){await call('voice_rec',{name});on=true;b.textContent='Ferma';S.libera=Date.now()}else{on=false;b.textContent='Registra adesso';const r=await call('rec_stop');S.voice=await call('voice');disegnaLista(d);avviso(`Aggiunti ${Math.round(r.secs)} secondi di voce.`,'bene')}});
    $('[data-file]',d).onclick=()=>prova(async()=>{const p=await Api.open('Scegli una registrazione della tua voce','Audio',['wav','mp3','m4a','flac','ogg']);if(p){S.voice=await call('voice_file',{name,path:p});disegnaLista(d)}});
    const t=$('[data-rip]',d);if(t)t.onclick=()=>prova(()=>call('voice_takes',{name}));
    d.onclick=e=>{const f=e.target.dataset?.via;if(f)prova(async()=>{S.voice=await call('voice_drop',{name,file:f});disegnaLista(d)})};
    $('[data-del]',d).onclick=async()=>{d.close();if(await chiedi(`Eliminare la voce «${name}»?`,'Si cancellano le registrazioni e il modello addestrato. Non si può annullare.','Elimina',true))prova(async()=>{S.voice=await call('voice_delete',{name});if(song()?.timbre.model===name)song().timbre.model='';disegna()})};
    d.addEventListener('close',()=>{if(on)call('rec_drop').catch(()=>{});S.finestra=null},{once:true});
  }});
  disegna();
}

// ───────────────────────── Mix ─────────────────────────
potF.loud=v=>v.toFixed(0)+' LUFS';
P.mix={
  html(){
    if(!S.v.voice)return senzaVoce();const m=song().mix;
    const q=(id,n,def)=>pot({id,nome:n,v:m[id],def});
    return `<div class="pagina scorre grandi" style="grid-template-columns:repeat(3,minmax(0,1fr));grid-template-rows:auto auto;align-content:start">
    <div class="pannello viti"><h3>Pulizia</h3><div class="pots">${q('denoise','Rumore',.5)}${q('dereverb','Eco della stanza',0)}</div></div>
    <div class="pannello viti" style="grid-column:span 2"><h3>Suono</h3><div class="pots">${q('tone','Equilibrio',.4)}${q('warm','Calore',.25)}${q('air','Aria',.25)}${q('deess','Sibilanti',.4)}${q('level','Livella le frasi',.6)}${q('comp','Compressore',.5)}</div></div>
    <div class="pannello viti" style="grid-column:span 2"><h3>Ambiente</h3><div class="riga" style="gap:20px"><div class="pots">${q('reverb','Riverbero',.3)}${q('echo','Eco a tempo',.1)}</div><div class="scelta" data-s="space">${AMBIENTI.map(([x,n])=>`<button data-v="${x}" aria-pressed="${m.space===x}">${n}</button>`).join('')}</div><label class="riga">Battiti al minuto <input type="number" data-bpm min="40" max="240" step="0.5" value="${song().bpm}" style="width:86px"></label></div></div>
    <div class="pannello viti"><h3>Master</h3><div class="pots">${pot({id:'loud',nome:'Volume finale',v:m.loud,min:-20,max:-9,def:-14,step:1})}</div></div>
    <div class="riga" style="grid-column:1/-1;gap:12px"><button class="tasto acceso" data-act="ottimizza" style="min-height:46px;padding:6px 24px;font-size:17px" title="Riascolta la ripresa e sceglie da sola intonazione, pulizia e dinamica">Ottimizza tutto</button><span class="spinta"></span><button class="tasto" data-act="esporta-base">Esporta la base</button><button class="tasto" data-act="esporta-voce">Esporta la voce</button><button class="tasto rosso" data-act="esporta" style="min-height:46px;padding:6px 24px;font-size:17px">Esporta la canzone</button></div></div>`;
  },
  lega(r){if(!S.v.voice)return P.legaTono(r);
    pots(r,(k,v,fine)=>{song().mix[k]=v;if(fine){if(k==='dereverb'&&v>0&&!has('eco')){song().mix.dereverb=0;disegna();return serveModello('eco')}regola('mix',k==='loud')}});
    r.onclick=e=>{const b=e.target.closest('button[data-v]');if(b){song().mix.space=b.dataset.v;$$('[data-s=space] button',r).forEach(x=>x.setAttribute('aria-pressed',x===b));regola('mix')}};
    r.onchange=e=>{if('bpm'in e.target.dataset)prova(async()=>{S.v=await call('bpm',{bpm:+e.target.value||100});lavora()})}}
};

// ───────────────────────── Modelli e impostazioni ─────────────────────────
P.modelli={
  html(){
    const v=S.models.filter(m=>!m.here),tot=v.reduce((a,m)=>a+m.size,0);
    return `<div class="pagina scorre" style="align-content:start;max-width:980px;margin:auto;width:100%"><div class="riga"><p style="max-width:66ch">L'IA gira su questo computer: le canzoni e la tua voce non escono da qui. I modelli si scaricano una volta sola.</p>${v.length>1?`<button class="tasto acceso spinta" data-act="modelli-tutti">Scarica tutti, ${mb(tot)}</button>`:''}</div>
    <div class="elenco">${S.models.map(m=>`<div class="pannello voce-ia"><h3 class="riga"><i class="spia ${m.here?'verde':'spenta'}"></i>${esc(m.name)}</h3><p class="nota">${esc(m.what)}. ${mb(m.size)}, ${esc(m.license)}.</p><div class="az">${m.here?`<button class="tasto piccolo" data-via="${m.id}">Elimina</button>`:`<button class="tasto" data-get="${m.id}">Scarica</button>`}</div></div>`).join('')}
    <div class="pannello voce-ia"><h3 class="riga"><i class="spia verde"></i>Intonazione e pulizia della voce</h3><p class="nota">SwiftF0 riconosce le note, DeepFilterNet3 toglie i rumori. Sono già nel programma.</p></div>
    <div class="pannello voce-ia"><h3 class="riga"><i class="spia ${S.link?'verde':'spenta'}"></i>Canzoni da un link</h3><p class="nota">yt-dlp e Deno, programmi liberi a parte: servono solo per aprire gli indirizzi web. Circa 60 MB da scaricare. Si aggiornano da soli quando un sito cambia.</p><div class="az">${S.link?'<button class="tasto piccolo" data-act="link-via">Elimina</button>':'<button class="tasto" data-act="link-metti">Scarica</button>'}</div></div></div></div>`;
  },
  lega(r){r.onclick=async e=>{const d=e.target.dataset;if(d.get)prova(()=>call('model_get',{ids:[d.get]}));if(d.via&&await chiedi('Eliminare il modello?','Libera spazio sul disco. Potrai scaricarlo di nuovo quando serve.','Elimina'))prova(async()=>{S.models=await call('model_remove',{id:d.via});disegna()})}}
};
const serveModello=async id=>{const m=S.models.find(m=>m.id===id);if(await chiedi(`Serve il modello «${m.name}»`,`${m.what}. Si scaricano ${mb(m.size)}, una volta sola.`,'Scarica'))prova(()=>call('model_get',{ids:[id]}))};
P.opzioni={
  html(){
    const x=S.set,s=x.s,sel=(k,l,v,d)=>`<select data-o="${k}"><option value="">Predefinito di Windows${d?`: ${esc(d)}`:''}</option>${l.map(n=>`<option ${n===v?'selected':''}>${esc(n)}</option>`).join('')}${v&&!l.includes(v)?`<option selected value="${esc(v)}">${esc(v)} (scollegato)</option>`:''}</select>`;
    return `<div class="pagina scorre"><div class="griglia">
    <div class="pannello viti"><h3>Cuffia e microfono</h3><div class="campo"><span>Ascolto</span>${sel('out',x.outs,s.out,x.outDefault)}<span>Microfono</span>${sel('mic',x.mics,s.mic,x.micDefault)}<span>Percorso</span><select data-o="path">${[['auto','Automatico (consigliato)'],['esclusiva','Esclusivo, il più rapido'],['normale','Normale di Windows']].map(([k,n])=>`<option value="${k}" ${s.path===k?'selected':''}>${n}</option>`).join('')}</select><span>Ritardo</span><div class="riga"><input type="number" data-o="delay" value="${x.delay}" step="1" style="width:92px"> ms <button class="tasto piccolo" data-act="misura">Misura</button></div></div><p class="nota" style="margin-top:12px">Con il percorso esclusivo la cuffia parla direttamente con il programma, come con ASIO: mentre canti le altre applicazioni restano mute. L'automatico lo usa solo se la scheda non offre di meglio.</p><p class="nota" style="margin-top:8px">Con una cuffia col filo o USB il ritardo è piccolo. Con una Bluetooth è grande e il microfono suona peggio: per cantare meglio il filo.</p></div>
    <div class="pannello viti"><h3>Intelligenza artificiale</h3><label class="leva"><input type="checkbox" data-o="gpu" ${s.gpu?'checked':''}><span>Usa la scheda video</span></label><p class="nota" style="margin-top:12px">${x.engine.error?esc(x.engine.error):x.engine.no.length&&s.gpu?`Sulla scheda video ${x.engine.no.length===1?'un modello dà':x.engine.no.length+' modelli danno'} risultati diversi dal processore, quindi ${x.engine.no.length===1?'gira':'girano'} sul processore.`:x.engine.ok.length?'La scheda video è stata provata e funziona.':'Al primo uso ogni modello viene provato sulla scheda video e confrontato con il processore.'}</p></div>
    <div class="pannello viti"><h3>Cartella delle canzoni</h3><p style="overflow-wrap:anywhere;user-select:text">${esc(x.library)}</p><div class="riga" style="margin-top:12px"><button class="tasto piccolo" data-act="cartella">Cambia cartella</button><button class="tasto piccolo" data-act="mostra-cartella">Apri</button></div></div>
    <div class="pannello viti"><h3>Programma</h3><p>Casual Singer Studio ${esc(S.version)}</p><label class="leva" style="margin:12px 0"><input type="checkbox" data-o="auto_update" ${s.auto_update?'checked':''}><span>Cerca da solo le nuove versioni</span></label><button class="tasto piccolo" data-act="aggiorna">Controlla adesso</button></div></div></div>`;
  },
  lega(r){r.onchange=e=>{const k=e.target.dataset.o;if(!k)return;const v=e.target.type==='checkbox'?e.target.checked:e.target.type==='number'?+e.target.value:e.target.value;prova(async()=>{S.set=await call('settings_set',{[k]:v});if(k==='mic'||k==='path')await call('mic',{on:false});disegna()})}}
};
