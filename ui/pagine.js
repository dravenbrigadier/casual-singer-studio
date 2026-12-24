// Le pagine: ognuna ha html(), lega(root) e, se serve, passo(pos, dt).
'use strict';
const song=()=>S.v?.song,ripresa=()=>song()?.takes.find(t=>t.id===song().active);
const P={};

// ───────────────────────── Canzoni ─────────────────────────
P.canzoni={
  html(){
    const n=S.songs.length;
    return `<div class="pagina scorre"><div class="scaletta">${n?'<div class="cima"><h1>La tua scaletta</h1><button class="tasto" data-act="progressi">I tuoi progressi</button><button class="tasto" data-act="link">Da un link</button><button class="tasto primo" data-act="nuova">Nuova canzone</button></div>':''}
    ${n?S.songs.map(s=>{const t=s.takes.filter(t=>t.score).sort((a,b)=>b.score.total-a.score.total)[0];return `<div class="brano" role="button" tabindex="0" data-song="${esc(s.id)}">
      <div style="min-width:0"><b>${esc(s.title)}</b><small>${esc(s.artist||(s.midi?'Karaoke MIDI':s.guide?'':'Base già pronta'))}</small></div>
      <span>${mmss(s.dur)}</span><span>${s.takes.length===1?'1 ripresa':s.takes.length?s.takes.length+' riprese':'da cantare'}</span><span class="punti" ${t?'title="Il punteggio migliore"':''}>${t?t.score.total:''}</span>
      <button class="menu" data-coda="${esc(s.id)}" title="Metti in coda per la serata" aria-label="Metti in coda ${esc(s.title)}">+</button><button class="menu" data-menu="${esc(s.id)}" aria-label="Rinomina o elimina ${esc(s.title)}">⋯</button></div>`}).join('')
    :'<div class="vuoto"><h2>Con che canzone cominciamo?</h2><p>Scegli un file audio o un karaoke MIDI, oppure trascinalo qui. Puoi anche partire da un link.</p><div class="riga" style="justify-content:center"><button class="tasto primo" data-act="nuova">Scegli una canzone</button><button class="tasto" data-act="link">Da un link</button></div></div>'}
    </div></div>`;
  },
  lega(r){
    r.onclick=e=>{const m=e.target.closest('[data-menu]'),s=e.target.closest('.brano'),q=e.target.closest('[data-coda]');if(q)metti(q.dataset.coda);else if(m)menuCanzone(m.dataset.menu);else if(s)apri(s.dataset.song)};
    r.onkeydown=e=>{if(e.key==='Enter'&&e.target.dataset.song)apri(e.target.dataset.song)};
  }
};
async function apri(id){
  if(S.rec)return errore('Ferma prima la registrazione.');
  await prova(async()=>{document.body.style.cursor='progress';try{S.v=await call('open',{id});S.live=[];S.pos=0;S.orig=-60;call('fader',{i:1,db:-60})}finally{document.body.style.cursor=''}vai('registra');if(song().takes.length)lavora()});
}
async function menuCanzone(id){
  const s=S.songs.find(x=>x.id===id);
  const r=await finestra(`<h2>${esc(s.title)}</h2><label class="c">Titolo<input type="text" name="title" value="${esc(s.title)}" required></label><label class="c">Artista<input type="text" name="artist" value="${esc(s.artist)}"></label><button type="button" class="link via" data-del style="align-self:start;">Elimina la canzone e le sue riprese</button>`,{ok:'Salva',dopo:d=>{$('[data-del]',d).onclick=()=>{d.close();elimina(s)}}});
  if(r)prova(async()=>{S.songs=await call('rename',{id,...r});if(song()?.id===id){song().title=r.title;song().artist=r.artist}disegna()});
}
async function elimina(s){
  if(!await chiedi(`Eliminare «${s.title}»?`,`Si cancellano la base e ${s.takes.length===1?'la ripresa registrata':`le ${s.takes.length} riprese registrate`}. Il file originale della canzone e i brani già esportati restano. Non si può annullare.`,'Elimina',true))return;
  prova(async()=>{const o=song()?.id===s.id;S.songs=await call('delete',{id:s.id});if(S.party.queue.some(x=>x.song===s.id)){S.party.queue=S.party.queue.filter(x=>x.song!==s.id);salvaSerata()}if(o)S.v=null;disegna()});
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

// ───────────────────────── Canta ─────────────────────────
P.registra={
  html(){
    const s=song(),l=s.lyrics,ia=s.guide&&!s.midi,ac=suParole(l,accordi());
    return `<div class="canta ${s.takes.length?'esiti':''}">
      <section class="leggio" aria-label="Testo">${l.length?`<div class="righe ${ac.size?'con-accordi':''}"><ol>${righeTesto(l,ac,!!s.duet)}</ol></div>`
        :`<div class="vuoto"><h2>Manca il testo</h2><p>${ia?'L\'IA può scrivere le parole ascoltando la canzone, oppure puoi incollarle tu.':'Incolla il testo o importa un file LRC: scorrerà qui a tempo.'}</p><div class="riga">${ia?'<button class="tasto primo" data-act="trascrivi">Trascrivi il testo</button>':''}<button class="tasto" data-act="testo">Aggiungi il testo</button></div></div>`}</section>
      ${s.takes.length?`<aside class="esito scorre">${s.duet?P.votoDuo():''}${P.voto()}${P.ripasso()}${P.riprese()}</aside>`:''}
      <div class="pillole ${S.frase||S.rifai||S.fatta||due()?'scelta-frase':''}">${P.fila()}</div>
      <div class="corsia"><canvas aria-label="Melodia da seguire e la tua voce"></canvas></div></div>`;
  },
  lega(r){
    this.c=new Carta($('.corsia canvas',r));[this.c.lo,this.c.hi]=this.c.estremi(S.v,due()?[...S.v.guideNotes,...due().notes]:[...S.v.guideNotes,...S.v.lines.flat()]);
    this.ol=$('.righe ol',r);this.now=-2;
    if(this.ol)this.ol.onclick=e=>{const l=e.target.closest('li');if(l&&!S.rec){const i=+l.dataset.l;scegli(fraseRiga(i),false).then(()=>cerca(song().lyrics[i].start-.4))}};
    P.legaFila(r);P.legaDue(r);P.legaRiprese(r);specchio();fila();document.fonts.ready.then(()=>S.page==='registra'&&stringi());this.passo(S.pos);
  },
  passo(pos){
    const c=this.c;if(!c)return;c.span=9;c.t0=pos-2.6;c.cima=accordi().length?c.px*2.5:0;c.fondo(true);dice();
    const f=S.rifai||S.fatta||S.frase;if(f)c.tratto(f.from,f.to);
    const alta=Math.min(20,Math.max(9,(c.h-c.cima)/(c.hi-c.lo)*.95));
    const d=due();if(d)P.passoDue(c,pos,alta);
    else{S.v.lines.flat().forEach(n=>{if(c.vede(n))c.barra(n,n.midi,pos>n.end?TINTE.controFatto:TINTE.contro,alta*.38)});
    S.v.guideNotes.forEach(n=>{if(c.vede(n))c.barra(n,n.midi,pos>n.end||!mia(n)?TINTE.melodiaFatta:TINTE.melodia,alta)})}
    const io=tintaMia(),D=duo();if(D&&!d&&S.v.duo.sung.length)c.linea(S.v.duo.sung,(D.now?TINTE.voce:TINTE.menta)+'aa',3,null,ottava(S.v.duo.sung,S.v.melody));
    c.accordi(accordi(),pos);
    let ora=null;
    if(S.rec||S.live.length){const a=S.live.filter(p=>p.t>=c.t0&&p.t<=c.t0+c.span),g=c.g;g.strokeStyle=io;g.lineWidth=4;g.lineCap=g.lineJoin='round';g.beginPath();let q=null;for(const p of a){const x=c.x(p.t),y=c.y(p.y);q&&p.t-q.t<.12&&Math.abs(p.y-q.y)<3?g.lineTo(x,y):(g.moveTo(x,y),g.lineTo(x+.1,y));q=p}g.stroke();if(q&&pos-q.t<.18&&(S.rec||S.allena))ora=c.y(q.y)}
    else if(d)d.sung&&c.linea(d.sung,TINTE.voce+'cc',3,null,ottava(d.sung,d.curve.length?d.curve:S.v.melody));
    else if(S.v.voice)c.linea(S.v.voice.sung,io+'cc',3,null,ottava(S.v.voice.sung,S.v.melody));
    c.testina(pos,ora,io);
    if(!S.v.guideNotes.length&&!S.v.voice&&!S.live.length){const g=c.g;g.fillStyle=TINTE.nome;g.font='500 17px Testo';g.textAlign='center';g.fillText('Qui comparirà la tua voce mentre canti',c.w/2,c.h/2)}
    const l=song().lyrics;if(!this.ol||!l.length)return;
    let i=l.findIndex(x=>pos<x.end+.15);if(i<0)i=l.length-1;
    // Nelle pause lunghe la riga successiva si prepara in anticipo
    if(i!==this.now){this.now=i;[...this.ol.children].forEach((e,k)=>{e.classList.toggle('ora',k===i);e.classList.toggle('fatta',k<i);if(k!==i)$$('.p',e).forEach(p=>p.style.setProperty('--f',0))});this.centra()}
    const e=this.ol.children[i];$$('.p',e).forEach((p,k)=>{const w=l[i].words[k];if(w)p.style.setProperty('--f',Math.min(1,Math.max(0,(pos-w.start)/Math.max(.05,w.end-w.start))).toFixed(3))});
  },
  centra(){const e=this.ol?.children[this.now],b=this.ol?.parentElement;if(e)requestAnimationFrame(()=>{this.ol.style.transform=`translateY(${b.clientHeight*.44-e.offsetTop-e.offsetHeight/2}px)`})}
};
addEventListener('resize',()=>{if(S.page==='registra'){P.registra.centra();fila()}});
P.voto=()=>{
  const t=ripresa(),s=t?.score;if(!s)return t?.clipped?FORTE:'';
  const c=Math.round(s.cents),l=Math.round(s.late),dire=[];
  if(s.pitch<70)dire.push('Molte note sono lontane dall\'originale: ascolta la guida e riprova piano.');
  else if(Math.abs(c)>=12)dire.push(c<0?'Tendi a restare un po\' calante.':'Tendi a salire un po\' sopra la nota.');
  if(Math.abs(l)>=45)dire.push(l>0?'Entri spesso in ritardo.':'Entri spesso in anticipo.');
  if(s.cover<75)dire.push('Hai lasciato fuori alcune note.');
  return `<div class="voto">${duo()?`<h2>${esc(duo().names[t.part||0])}</h2>`:`<p class="n" title="Punteggio di ${esc(t.name)}">${s.total}</p>`}${[['Intonazione',s.pitch],['Tempo',s.timing],['Note cantate',s.cover]].map(([n,v])=>`<div><span>${n}</span><i style="--v:${v}%"></i><span>${Math.round(v)}</span></div>`).join('')}${dire.length?`<p class="nota" style="margin-top:12px">${dire.join(' ')}</p>`:''}</div>${t.clipped?FORTE:''}`;
};
const FORTE='<p class="nota" style="color:var(--rosa)">Il microfono era troppo forte: abbassa il volume di ingresso o allontanati un po\'.</p>';
const chiCanta=t=>duo()&&t.part!=null?duo().names[t.part]:t.singer;
P.riprese=()=>{
  const s=song();
  return `<ul class="riprese">${[...s.takes].filter(t=>!(S.fatta?.again&&t.id===S.fatta.prev)).reverse().map(t=>`<li class="ripresa ${t.id===s.active?'attiva':''}" data-take="${t.id}" role="button" tabindex="0" aria-pressed="${t.id===s.active}"><b>${esc(chiCanta(t)?`${chiCanta(t)}, ${t.name.toLowerCase()}`:t.name)}</b>${t.shots?.length?'<svg class="film" width="18" height="12" viewBox="0 0 18 12" role="img" aria-label="Con le immagini della webcam"><rect width="12" height="12" rx="2.5"/><path d="m13 5 5-3.500v9L13 7z"/></svg>':''}${t.score?`<span class="v">${t.score.total}</span>`:''}<button data-tm="${t.id}" aria-label="Rinomina o elimina ${esc(t.name)}">⋯</button></li>`).join('')}</ul>
  ${s.guide&&s.takes.filter(t=>t.score&&t.name!=='Il meglio').length>1?'<button class="tasto" data-act="meglio" title="Per ogni frase prende la ripresa cantata meglio">Unisci le frasi migliori</button>':''}${S.v.voice&&!due()&&!s.duet?`<button class="tasto" data-act="seconda">${s.second?'Riprendi il controcanto':'Canta il controcanto'}</button>`:''}`;
};
P.legaRiprese=r=>r.addEventListener('click',async e=>{
  const m=e.target.closest('[data-tm]'),t=e.target.closest('[data-take]'),p=e.target.closest('[data-rp]');
  if(p)return scegli(S.ripasso[p.dataset.rp]);
  if((m||t)&&(S.fatta||S.allena))await lascia();
  if(m){const k=song().takes.find(x=>x.id==m.dataset.tm);
    const o=await finestra(`<h2>${esc(k.name)}</h2><label class="c">Nome<input type="text" name="name" value="${esc(k.name)}" maxlength="40" required></label><button type="button" class="link via" data-del style="align-self:start">Elimina la ripresa</button>`,{ok:'Salva',dopo:d=>{$('[data-del]',d).onclick=async()=>{d.close();if(await chiedi(`Eliminare «${k.name}»?`,'La registrazione si cancella dal disco. Non si può annullare.','Elimina',true))prova(async()=>{const v=await call('take_delete',{id:k.id});if(v&&v.song){S.v=v;disegna()}})}}});
    if(o)prova(async()=>{S.v=await call('take_name',{id:k.id,name:o.name});disegna()});
  }else if(t&&+t.dataset.take!==song().active)prova(async()=>{song().active=+t.dataset.take;S.live=[];disegna();await call('take',{id:song().active})});
});
/** Le regolazioni che si toccano una volta ogni tanto; volume e riverbero stanno sul banco. */
async function finestraCuffia(){
  const s=song(),c=cuffia();
  await finestra(`<h2>Cuffia e microfono</h2>
    <div class="gruppo"><b>Ambiente del riverbero in cuffia</b><div class="scelta">${AMBIENTI.map(([k,n])=>`<button type="button" data-amb="${k}" aria-pressed="${c.space===k}">${n}</button>`).join('')}</div><p class="nota" data-lag></p></div>
    ${s.guide?`<label class="corsoio"><span>${s.midi?'Melodia':'Cantante originale'}</span><input type="range" min="-40" max="6" data-o value="${Math.max(-40,S.orig)}"><output></output></label>`:''}
    <label class="leva"><input type="checkbox" data-n ${S.set.s.count?'checked':''}><span>Quattro battiti prima di partire</span></label>
    <div class="riga"><span style="flex:1">Ritardo della registrazione<br><span class="nota">${S.set.measured?`Misurato: ${String(S.set.delay).replace('.',',')} ms`:'Da misurare una volta, così la voce cade a tempo con la base'}</span></span><button type="button" class="tasto" data-m>Misura</button></div>`,{ok:'',no:'Chiudi',dopo:d=>{
    const o=$('[data-o]',d),dice=()=>{if(o)o.nextElementSibling.textContent=o.value<=-40?'spento':(o.value>0?'+':'')+o.value+' dB'};dice();ritardo();
    if(o)o.oninput=()=>{originale(o.value<=-40?-60:+o.value);dice()};
    $$('[data-amb]',d).forEach(b=>b.onclick=()=>{salvaCuffia({space:b.dataset.amb});$$('[data-amb]',d).forEach(x=>x.setAttribute('aria-pressed',x===b))});
    $('[data-n]',d).onchange=e=>prova(async()=>{S.set=await call('settings_set',{count:e.target.checked?4:0})});
    $('[data-m]',d).onclick=()=>{d.close();AZ.misura()}}});
  if(S.page==='registra')disegna();
}

// ───────────────────────── Intonazione ─────────────────────────
potF.speed=v=>v<8?'subito':Math.round(v)+' ms';
const STILI={naturale:{amount:.7,speed:90,steady:.3,vibrato:1},precisa:{amount:1,speed:45,steady:.7,vibrato:.8},robot:{amount:1,speed:0,steady:1,vibrato:0}};
P.intonazione={
  html(){
    const s=song(),t=s.tune,v=S.v.voice;
    if(!v)return senzaVoce();
    const sl=(id,n,x)=>pot({id,nome:n,v:t[id],...x});
    return `<div class="pagina due"><div class="colonna" style="gap:12px">
      <div class="grafico"><canvas aria-label="Note cantate. Trascina una nota per spostarla"></canvas></div>
      <div class="riga nota"><span>Trascina una nota per cambiarla, doppio clic per rimetterla com'era. Con la rotella ingrandisci.</span><button class="link spinta" data-act="note-reset" ${ripresa()?.notes.length?'':'hidden'}>Annulla le modifiche a mano</button></div></div>
      <div class="colonna scorre">
      <section class="gruppo"><h2>Correzione</h2><label class="leva"><input type="checkbox" data-t="on" ${t.on?'checked':''}><span>Attiva</span></label>
      <div class="scelta">${[['naturale','Naturale'],['precisa','Precisa'],['robot','Robot']].map(([k,n])=>`<button data-p="${k}" aria-pressed="${Object.entries(STILI[k]).every(([a,b])=>Math.abs(t[a]-b)<.01)}">${n}</button>`).join('')}</div>
      <div class="pots">${sl('amount','Precisione',{def:.85})}${sl('speed','Aggancio',{min:0,max:250,def:60,step:5})}${sl('steady','Fermezza',{def:.5})}${sl('vibrato','Vibrato',{def:1})}</div></section>
      <section class="gruppo"><h2>Che cosa seguire</h2><div class="scelta" data-s="follow">${[['melodia',s.midi?'Melodia':'Originale'],['scala','Tonalità'],['cromatica','Semitoni']].map(([k,n])=>`<button data-v="${k}" aria-pressed="${t.follow===k}" ${k==='melodia'&&!s.guide?'disabled':''}>${n}</button>`).join('')}</div></section>
      ${P.tonalita()}
      <section class="gruppo"><h2>Sincronia della ripresa</h2><div class="riga"><button class="tasto piccolo" data-n="-10" title="Sposta la voce più avanti nel tempo">Ritarda</button><output style="min-width:70px;text-align:center;font-variant-numeric:tabular-nums">${Math.round(ripresa().nudge)} ms</output><button class="tasto piccolo" data-n="10" title="Sposta la voce più indietro nel tempo">Anticipa</button></div></section>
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
    pots(r,(k,x,fine)=>{song().tune[k]=x;if(fine)regola('tune')});
    r.onclick=e=>{const b=e.target.closest('button');if(!b)return;const T=song().tune;
      if(b.dataset.v){T.follow=b.dataset.v;regola('tune');disegna()}
      const pr=STILI[b.dataset.p];if(pr){Object.assign(T,pr,{on:true});regola('tune');disegna()}
      if(b.dataset.n)prova(()=>call('nudge',{ms:ripresa().nudge+ +b.dataset.n}))};
    P.legaTono(r);r.addEventListener('change',e=>{if(e.target.dataset.t){song().tune.on=e.target.checked;regola('tune')}});
  },
  passo(pos){
    const c=this.c,v=S.v;if(!c||!v?.voice)return;
    if(S.play&&!c.drag&&(pos>c.t0+c.span*.92||pos<c.t0)){this.vista.t0=c.t0=Math.max(-.5,pos-c.span*.1)}
    c.fondo();const alta=Math.min(18,Math.max(7,c.h/(c.hi-c.lo)*.8));
    v.guideNotes.forEach(n=>{if(c.vede(n))c.barra(n,n.midi+this.oct,'#b98fd64d',alta*1.35)});
    c.linea(v.voice.curve,'#d0a9b4aa',1.6,[3,4]);
    v.voice.notes.forEach((n,i)=>{if(!c.vede(n))return;const tiene=c.drag?.i===i,[x,y,w,h]=c.barra(n,n.to,n.edited||tiene?'#fff3e8e6':'#ffc65c40',alta,tiene?'#fff3e8':'#ffc65c99');if(n.edited||tiene){c.g.fillStyle='#fff3e8';c.g.font='600 14px Testo';c.g.textAlign='center';c.g.textBaseline='middle';c.g.fillText(nome(n.to),x+w/2,y+h+12)}});
    c.linea(v.voice.sung,TINTE.voce,3);
    c.testina(pos);
  }
};
P.tonalita=()=>{const s=song(),k=(s.key.tonic+s.transpose+144)%12;return `<section class="gruppo"><h2>Tonalità</h2><div class="campo"><span>Del brano</span><select data-k aria-label="Tonalità del brano">${[0,1].map(m=>NOTE.map((n,i)=>`<option value="${i},${m}" ${i===k&&!!m===s.key.minor?'selected':''}>${n} ${m?'minore':'maggiore'}</option>`).join('')).join('')}</select>
  <span>Sposta la base</span><div class="riga"><button class="tasto piccolo" data-tr="-1" aria-label="Abbassa di un semitono">−</button><output style="min-width:30px;text-align:center;font-weight:600">${s.transpose>0?'+':''}${s.transpose}</output><button class="tasto piccolo" data-tr="1" aria-label="Alza di un semitono">+</button></div></div><p class="nota">Se la canzone è troppo alta o troppo bassa per te, sposta la base prima di cantare.</p>${s.guide?'<button class="tasto piccolo" data-act="tonalita" style="align-self:start">Trova la tonalità giusta per te</button>':''}</section>`};
P.legaTono=r=>{
  r.addEventListener('change',e=>{if('k'in e.target.dataset){const[t,m]=e.target.value.split(',');prova(()=>call('key',{tonic:+t,minor:m==='1'}))}});
  r.addEventListener('click',e=>{const b=e.target.closest('[data-tr]');if(b)prova(()=>call('transpose',{n:song().transpose+ +b.dataset.tr}))});
};
const senzaVoce=()=>`<div class="pagina due"><div class="vuoto">${song().takes.length?'<h2>Preparo la ripresa</h2><p>Ancora un momento: la voce sta passando per pulizia, intonazione e mix.</p>':'<h2>Prima canta</h2><p>Registra una ripresa: qui troverai la tua voce, già lavorata, da ritoccare come vuoi.</p><button class="tasto primo" data-go="registra">Vai a cantare</button>'}${song().takes.length?'':'<button class="link" data-act="video">Oppure crea il video karaoke con la sola base</button>'}</div><div class="colonna scorre">${P.tonalita()}</div></div>`;

// ───────────────────────── Cori ─────────────────────────
const CORI={midi1:['Controcanto','1'],midi2:['Controcanto','2'],midi3:['Controcanto','3'],'terza+':['Terza','sopra'],'terza-':['Terza','sotto'],'quinta+':['Quinta','sopra'],'sesta-':['Sesta','sotto'],'ottava+':['Ottava','sopra'],'ottava-':['Ottava','sotto'],'doppia':['Voce','doppia']};
P.cori={
  html(){
    if(!S.v.voice)return senzaVoce();
    return `<div class="pagina scorre"><p class="intro">Ogni voce canta con te su un'altra linea, sempre dentro la tonalità del brano. Per un ritornello pieno bastano spesso terza sopra, terza sotto e voce doppia.${S.v.lines.length?' Il controcanto invece segue le note scritte nel MIDI per l\'armonizzatore, e si sente dove quelle note ci sono e tu stai cantando.':''}</p>
    <div class="canali">${P.cartaDue()}${song().choirs.map((c,i)=>[c,i]).sort((a,b)=>(b[0].kind==='tua')-(a[0].kind==='tua')).map(([c,i])=>`<div class="coro ${c.on?'':'spento'}"><button class="tasto" data-c="${i}" aria-pressed="${c.on}">${CORI[c.kind].join(' ')}</button><div class="pots">${pot({id:'gain'+i,nome:'Livello',v:c.gain,def:.45})}${pot({id:'pan'+i,nome:'Posizione',v:c.pan,min:-1,max:1,def:0,step:.05})}${c.kind==='tua'?pot({id:'amount',nome:'Intonazione',v:song().second?.amount??.7,def:.7}):''}</div>${c.kind==='tua'?'<button class="link" data-act="seconda" style="align-self:start">Canta altri tratti</button>':''}</div>`).join('')}</div>
    <p class="nota" style="margin-top:20px">Le voci accese salgono sul palco della pagina Mix, dove puoi spostarle trascinandole.</p></div>`;
  },
  lega(r){if(!S.v.voice)return P.legaTono(r);
    pots(r,(k,v,fine)=>{if(k==='amount'){song().second.amount=v;if(fine)prova(()=>call('second_set',{amount:v}).then(lavora));return}const[,n,i]=k.match(/^(\D+)(\d+)$/),c=song().choirs[+i];c[n]=v;if(fine&&c.on)regola('choirs')});
    r.onclick=e=>{const b=e.target.closest('[data-c]');if(b){const c=song().choirs[b.dataset.c];c.on=!c.on;b.parentElement.classList.toggle('spento',!c.on);b.setAttribute('aria-pressed',c.on);regola('choirs')}}}
};
for(let i=0;i<14;i++)potF['pan'+i]=v=>Math.abs(v)<.03?'centro':Math.round(Math.abs(v)*100)+(v<0?' sin.':' des.');

// ───────────────────────── Timbro ─────────────────────────
P.timbro={
  html(){
    const V=S.voice,s=song(),t=s?.timbre;
    const lista=V.list.map(x=>`<div class="pannello voce-ia"><h3>${esc(x.name)}</h3><p class="nota">${x.trained?'Modello pronto.':'Da addestrare.'} ${x.secs<1?'Nessuna registrazione.':`${mmss(x.secs)} di registrazioni.`}${x.secs<300&&!x.trained?' Meglio arrivare a 5-10 minuti.':''}</p>
      <div class="az riga">${x.trained&&s?`<button class="tasto" data-usa="${esc(x.name)}" aria-pressed="${t.model===x.name}">${t.model===x.name?'In uso':'Usa'}</button>`:''}<button class="tasto" data-voce="${esc(x.name)}">Registrazioni</button><button class="tasto" data-addestra="${esc(x.name)}" ${V.ready&&x.secs>=120?'':'disabled'} title="${V.ready?(x.secs>=120?'':'Servono almeno due minuti di registrazioni'):'Prima installa il componente'}">${x.trained?'Addestra di nuovo':'Addestra'}</button></div></div>`).join('');
    return `<div class="pagina due"><div class="colonna scorre"><p class="intro">Un modello impara la tua voce da 5-10 minuti di registrazioni pulite. Poi ricostruisce ogni ripresa con quel suono: meno stanza, meno microfono, più voce. Registra a volume normale, cantando in tutta la tua estensione.</p>
      ${lista}<div><button class="tasto" data-act="voce-nuova">Nuova voce</button></div>
      ${song()?.duet?`<p class="nota">In questo duetto il modello vale solo per la voce di ${esc(song().duet.names[t.model?song().duet.model:song().duet.now])}.</p>`:''}
      ${V.list.length?'<p class="nota" style="max-width:74ch">Usa solo la tua voce, o quella di chi ti ha dato il permesso.</p>':''}</div>
      <div class="colonna"><div class="pannello"><h3>Componente della voce</h3>${V.ready?`<div class="riga"><i class="spia"></i><span>Installato${V.gpu?', '+esc(V.gpu.replace('NVIDIA GeForce ','')):', senza scheda NVIDIA'}</span></div><button class="link nota" data-act="officina-via" style="margin-top:12px">Disinstalla</button>`
        :`<p class="nota">L'addestramento usa PyTorch, che non sta nel programma. Si scaricano circa 4 GB e ne servono 9 liberi. Serve una scheda NVIDIA.</p><button class="tasto primo" data-act="officina" style="margin-top:14px">Installa</button>`}</div>
      ${s&&t.model?`<div class="pannello"><h3>Quanto si sente</h3><div class="pots" >${pot({id:'tamount',nome:'Somiglianza',v:t.amount,def:.7})}</div><div style="margin-top:8px"><button class="link nota" data-usa="">Torna alla voce naturale</button></div></div>`:''}</div></div>`;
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
  await finestra(`<h2>Registrazioni di ${esc(name)}</h2><p>Totale <b data-tot></b>. L'obiettivo è tra 5 e 10 minuti, senza musica sotto.</p><div class="riga"><button type="button" class="tasto rosso" data-reg>Registra adesso</button><button type="button" class="tasto" data-file>Aggiungi un file</button>${song()?.takes.length?'<button type="button" class="tasto" data-rip>Usa le riprese di questa canzone</button>':''}</div><div data-lista class="elenco" style="max-height:34vh;overflow:auto;gap:4px"></div><button type="button" class="link via" data-del style="align-self:start;">Elimina questa voce</button>`,{ok:'',no:'Chiudi',dopo:d=>{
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
/** I passaggi della voce. Si scelgono anche prima di cantare: quello deciso a mano l'IA non lo tocca più. */
const LAVORI={
  dereverb:{nome:'Togli l\'eco della stanza',cosa:'Asciuga la voce ripresa in una stanza che rimbomba.',pots:[['dereverb','Quanto',.4]]},
  denoise:{nome:'Pulizia dal rumore',cosa:'Ventole, fruscio, traffico.',pots:[['denoise','Quanto',.5]]},
  shape:{nome:'Equilibrio e dinamica',cosa:'Avvicina il timbro al disco e tiene la voce sempre in primo piano.',pots:[['tone','Equilibrio',.4],['comp','Compressore',.5],['level','Livella le frasi',.6],['deess','Sibilanti',.4],['air','Aria',.25]]}
};
const modo=k=>song().auto[k]?'ia':LAVORI[k].pots.every(([p])=>song().mix[p]<.005)?'no':'mano';
P.lavora=()=>{
  const s=song(),m=s.mix,voce=!!S.v.voice,seg=(k,ora,l)=>`<div class="scelta stretto" data-passo="${k}" role="group">${l.map(([v,n])=>`<button data-m="${v}" aria-pressed="${v===ora}">${n}</button>`).join('')}</div>`;
  return `<section class="gruppo"><div class="riga"><h2>Lavorazione della voce</h2>${voce?'<button class="tasto piccolo spinta" data-act="ottimizza" title="L\'IA riascolta la ripresa e sceglie da capo tutte le regolazioni">Fai tu, IA</button>':''}</div>
    ${Object.entries(LAVORI).map(([k,p])=>{const o=modo(k);return `<div class="passo"><b>${p.nome}</b>${seg(k,o,[['no','Spento'],['ia','Decide l\'IA'],['mano','A mano']])}
      ${o==='ia'&&voce&&p.pots.every(([id])=>m[id]<.005)?'<p class="nota">L\'IA ha ascoltato la ripresa: qui non serve.</p>':o==='mano'||(o==='ia'&&voce)?`<div class="pots ${p.pots.length>1?'doppi':''}">${p.pots.map(([id,n,def])=>pot({id,nome:n,v:m[id],def})).join('')}</div>`:`<p class="nota">${p.cosa}</p>`}</div>`}).join('')}
    <div class="passo"><b>Intonazione</b>${seg('tune',s.tune.on?'si':'no',[['no','Spenta'],['si','Accesa']])}${s.tune.on&&voce?'<p class="nota">I dettagli sono nella pagina Intonazione.</p>':''}</div>
    <button class="link" data-act="piano" style="align-self:start">Usa queste scelte anche per le altre canzoni</button></section>`;
};
/** Cambia chi decide un passaggio: spento, l'IA, oppure a mano. */
function cambiaPasso(k,v){
  const s=song();
  if(k==='tune'){s.tune.on=v==='si';regola('tune');return disegna()}
  if(v===modo(k))return;
  s.auto[k]=v==='ia';
  if(v==='no')LAVORI[k].pots.forEach(([p])=>s.mix[p]=0);
  if(v==='mano'&&LAVORI[k].pots.every(([p])=>s.mix[p]<.005))LAVORI[k].pots.forEach(([p,,d])=>s.mix[p]=d);
  disegna();
  // Tornando all'IA la ripresa va riascoltata, altrimenti basta rifare il passaggio
  prova(async()=>{await call('set',{auto:s.auto,mix:s.mix});if(s.takes.length){if(v==='ia'&&!S.job)await call('auto',{all:false});else lavora()}});
}
const AZ_PIANO=async()=>{const r=await prova(()=>call('plan_set'));if(r)avviso(`Fatto: valgono per le canzoni nuove${r.songs?` e per ${r.songs===1?'quella':'le '+r.songs} che non hai ancora cantato`:''}. Le canzoni già cantate restano come sono.`,'bene',9000)};
P.mix={
  prima(){
    if(song().takes.length)return senzaVoce();
    return `<div class="pagina due"><div class="vuoto"><h2>Scegli prima di cantare</h2><p>Decidi qui accanto quali passaggi fare. Appena finisci la ripresa il programma fa solo quelli, e potrai sempre cambiare idea.</p><button class="tasto primo" data-go="registra">Vai a cantare</button><button class="link" data-act="video">Oppure crea il video karaoke con la sola base</button></div>
      <div class="colonna scorre">${P.lavora()}${P.spazio()}</div></div>`;
  },
  html(){
    if(!S.v.voice)return this.prima();const m=song().mix,cori=song().choirs.some(c=>c.on);
    return `<div class="mix"><section class="palco"><p class="intro">Trascina chi vuoi: in avanti si sente più forte, indietro più piano.${cori?' I cori si spostano anche a destra e a sinistra.':' Accendi una voce nella pagina Cori e salirà qui sul palco.'}</p>${Palco.html(song())}
      ${cori?`<div style="width:min(100%,420px);align-self:center">${pot({id:'choir_db',nome:'Tutti i cori insieme',v:Math.max(-40,m.choir_db),min:-40,max:6,def:0,step:.5})}</div>`:''}
      <div class="riga esporta"><button class="link" data-act="esporta-base" title="Esporta solo la base">Solo la base</button><button class="link" data-act="esporta-voce" title="Esporta solo la tua voce">Solo la voce</button><button class="tasto" data-act="video">Video karaoke</button><button class="tasto primo" data-act="esporta">Esporta la canzone</button></div></section>
    <div class="colonna scorre">
      ${P.lavora()}
      ${P.spazio()}
      <section class="gruppo"><h2>Canzone finita</h2><div class="pots doppi">${pot({id:'loud',nome:'Volume finale',v:m.loud,min:-20,max:-9,def:-14,step:1})}<label class="riga" style="font-weight:500">Battiti <input type="number" data-bpm min="40" max="240" step="0.5" value="${song().bpm}" style="width:92px"></label></div></section></div></div>`;
  },
  lega(r){P.legaStili(r);if(S.v.voice)
    Palco.lega(r,song(),(p,fine)=>{if(p.duo!=null){const d=song().duet;d.db[p.duo]=p.v;d.pan[p.duo]=p.pan;if(fine)call('duet_mix',{db:d.db,pan:d.pan}).then(lavora).catch(errore)}else if(p.coro){Object.assign(song().choirs[p.i],{gain:p.v,pan:p.pan});if(fine)regola('choirs')}else volume(p.id==='base'?0:2,p.v,fine)});
    pots(r,(k,v,fine)=>{if(k==='choir_db')return volume(3,v<=-40?-60:v,fine);song().mix[k]=v;if(fine){
      // Chi muove un cursore ha deciso: da qui in poi l'IA non lo cambia
      const p=Object.keys(LAVORI).find(p=>LAVORI[p].pots.some(x=>x[0]===k)),prima=p&&modo(p);if(p&&song().auto[p]){song().auto[p]=false;regola('auto',true)}
      regola('mix',k==='loud');if(CHIAVI.includes(k))return disegna();if(p&&modo(p)!==prima||p&&!$(`[data-passo=${p}] [data-m=mano][aria-pressed=true]`,r))disegna()}});
    r.addEventListener('click',e=>{const c=e.target.closest('button[data-m]');if(c)return cambiaPasso(c.closest('[data-passo]').dataset.passo,c.dataset.m);const b=e.target.closest('button[data-v]');if(b){song().mix.space=b.dataset.v;regola('mix');disegna()}});
    r.onchange=e=>{if('bpm'in e.target.dataset)prova(async()=>{S.v=await call('bpm',{bpm:+e.target.value||100});lavora()})}}
};
potF.choir_db=v=>v<=-40?'muto':(v>0?'+':'')+v.toFixed(1).replace('.',',')+' dB';

// ───────────────────────── Modelli e impostazioni ─────────────────────────
P.modelli={
  html(){
    const v=S.models.filter(m=>!m.here),tot=v.reduce((a,m)=>a+m.size,0);
    return `<div class="pagina scorre"><div class="stretta"><div class="riga" style="margin-bottom:22px"><p class="intro" style="flex:1">L'IA gira su questo computer: le canzoni e la tua voce non escono da qui. I modelli si scaricano una volta sola.</p>${v.length>1?`<button class="tasto primo spinta" data-act="modelli-tutti">Scarica tutti, ${mb(tot)}</button>`:''}</div>
    <div class="elenco">${S.models.map(m=>`<div class="pannello voce-ia"><h3 class="riga"><i class="spia ${m.here?'':'spenta'}"></i>${esc(m.name)}</h3><p class="nota">${esc(m.what)}. ${mb(m.size)}, ${esc(m.license)}.</p><div class="az">${m.here?`<button class="tasto piccolo" data-via="${m.id}">Elimina</button>`:`<button class="tasto" data-get="${m.id}">Scarica</button>`}</div></div>`).join('')}
    <div class="pannello voce-ia"><h3 class="riga"><i class="spia"></i>Intonazione e pulizia della voce</h3><p class="nota">SwiftF0 riconosce le note, DeepFilterNet3 toglie i rumori. Sono già nel programma.</p></div>
    <div class="pannello voce-ia"><h3 class="riga"><i class="spia ${S.link?'':'spenta'}"></i>Canzoni da un link</h3><p class="nota">yt-dlp e Deno, programmi liberi a parte: servono solo per aprire gli indirizzi web. Circa 60 MB da scaricare. Si aggiornano da soli quando un sito cambia.</p><div class="az">${S.link?'<button class="tasto piccolo" data-act="link-via">Elimina</button>':'<button class="tasto" data-act="link-metti">Scarica</button>'}</div></div></div></div></div>`;
  },
  lega(r){r.onclick=async e=>{const d=e.target.dataset;if(d.get)prova(()=>call('model_get',{ids:[d.get]}));if(d.via&&await chiedi('Eliminare il modello?','Libera spazio sul disco. Potrai scaricarlo di nuovo quando serve.','Elimina'))prova(async()=>{S.models=await call('model_remove',{id:d.via});disegna()})}}
};
const serveModello=async id=>{const m=S.models.find(m=>m.id===id);if(await chiedi(`Serve il modello «${m.name}»`,`${m.what}. Si scaricano ${mb(m.size)}, una volta sola.`,'Scarica'))prova(()=>call('model_get',{ids:[id]}))};
P.opzioni={
  html(){
    const x=S.set,s=x.s,sel=(k,l,v,d)=>`<select data-o="${k}"><option value="">Predefinito di Windows${d?`: ${esc(d)}`:''}</option>${l.map(n=>`<option ${n===v?'selected':''}>${esc(n)}</option>`).join('')}${v&&!l.includes(v)?`<option selected value="${esc(v)}">${esc(v)} (scollegato)</option>`:''}</select>`;
    return `<div class="pagina scorre"><div class="griglia"><div>
    <div class="pannello"><h3>Cuffia e microfono</h3><div class="campo"><span>Ascolto</span>${sel('out',x.outs,s.out,x.outDefault)}<span>Microfono</span>${sel('mic',x.mics,s.mic,x.micDefault)}<span>Percorso</span><select data-o="path">${[['auto','Automatico (consigliato)'],['esclusiva','Esclusivo, il più rapido'],['normale','Normale di Windows']].map(([k,n])=>`<option value="${k}" ${s.path===k?'selected':''}>${n}</option>`).join('')}</select><span>Ritardo</span><div class="riga"><input type="number" data-o="delay" value="${x.delay}" step="1" style="width:92px"> ms <button class="tasto piccolo" data-act="misura">Misura</button></div></div><p class="nota" style="margin-top:12px">Con il percorso esclusivo la cuffia parla direttamente con il programma, come con ASIO: mentre canti le altre applicazioni restano mute. L'automatico lo usa solo se la scheda non offre di meglio.</p><p class="nota" style="margin-top:8px">Con una cuffia col filo o USB il ritardo è piccolo. Con una Bluetooth è grande e il microfono suona peggio: per cantare meglio il filo.</p></div>
    <div class="pannello"><h3>La tua voce</h3><p>${s.range?`Da ${nome(s.range[0])} a ${nome(s.range[1])}, senza sforzo.`:'Non ancora misurata.'}</p><p class="nota" style="margin:8px 0 14px">Serve a consigliarti di quanto spostare la base di ogni canzone.</p><button class="tasto piccolo" data-act="estensione">${s.range?'Misura di nuovo':'Misura la mia voce'}</button></div></div><div class="colonna" style="gap:18px">
    <div class="pannello"><h3>Intelligenza artificiale</h3><label class="leva"><input type="checkbox" data-o="gpu" ${s.gpu?'checked':''}><span>Usa la scheda video</span></label><p class="nota" style="margin-top:12px">${x.engine.error?esc(x.engine.error):x.engine.no.length&&s.gpu?`Sulla scheda video ${x.engine.no.length===1?'un modello dà':x.engine.no.length+' modelli danno'} risultati diversi dal processore, quindi ${x.engine.no.length===1?'gira':'girano'} sul processore.`:x.engine.ok.length?'La scheda video è stata provata e funziona.':'Al primo uso ogni modello viene provato sulla scheda video e confrontato con il processore.'}</p></div>
    <div class="pannello"><h3>Cartella delle canzoni</h3><p style="overflow-wrap:anywhere;user-select:text">${esc(x.library)}</p><div class="riga" style="margin-top:12px"><button class="tasto piccolo" data-act="cartella">Cambia cartella</button><button class="tasto piccolo" data-act="mostra-cartella">Apri</button></div></div>
    <div class="pannello"><h3>Programma</h3><p>Casual Singer Studio ${esc(S.version)}</p><label class="leva" style="margin:12px 0"><input type="checkbox" data-o="auto_update" ${s.auto_update?'checked':''}><span>Cerca da solo le nuove versioni</span></label><button class="tasto piccolo" data-act="aggiorna">Controlla adesso</button></div></div></div></div>`;
  },
  lega(r){r.onchange=e=>{const k=e.target.dataset.o;if(!k)return;const v=e.target.type==='checkbox'?e.target.checked:e.target.type==='number'?+e.target.value:e.target.value;prova(async()=>{S.set=await call('settings_set',{[k]:v});if(k==='mic'||k==='path')await call('mic',{on:false});disegna()})}}
};
