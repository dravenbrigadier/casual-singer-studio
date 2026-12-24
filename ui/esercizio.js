// Cantare meglio: la tonalità giusta, l'allenamento sulle frasi, la frase da rifare.
'use strict';
const segno=n=>(n>0?'+':n<0?'−':'')+Math.abs(n);
const semi=n=>`${segno(n)} ${Math.abs(n)===1?'semitono':'semitoni'}`;

// ───────────────────────── Le frasi ─────────────────────────
/** Le parole cantate tra due istanti. */
const parole=(a,b)=>song().lyrics.flatMap(l=>l.words).filter(w=>{const m=(w.start+w.end)/2;return m>=a&&m<=b}).map(w=>w.text).join(' ');
/** Il tratto da `a` a `b`, allargato fino a metà delle pause vicine: lì un taglio non si sente. */
const allarga=(a,b,prima,dopo)=>({from:Math.max(0,Math.min(a,Math.max(a-.35,(prima??-9)+(a-(prima??-9))/2))),to:Math.min(song().dur,Math.max(b,Math.min(b+.35,dopo==null?b+.35:b+(dopo-b)/2)))});
const fraseRiga=i=>{const l=song().lyrics,x=l[i];return{...allarga(x.start,x.end,l[i-1]?.end,l[i+1]?.start),testo:x.words.map(w=>w.text).join(' '),riga:i}};
/** Le tre frasi con il voto più basso, tra quelle cantate davvero. */
function daRipassare(){
  const t=ripresa(),f=t?.score?.phrases;if(!f)return[];
  const a=t.at-t.nudge/1000-.1,b=a+t.len+.4;
  return f.map((p,i)=>({...allarga(p.start,p.end,f[i-1]?.end,f[i+1]?.start),testo:parole(p.start-.1,p.end+.1)||`Da ${mmss(p.start)} a ${mmss(p.end)}`,voto:p.score,dura:p.end-p.start}))
    .filter(p=>p.dura>=1&&p.from>=a-.4&&p.to<=b+.4&&p.voto<88).sort((x,y)=>x.voto-y.voto).slice(0,3);
}
P.ripasso=()=>{const f=S.ripasso=daRipassare();return f.length?`<section class="ripasso"><h2>Da ripassare</h2><ul>${f.map((p,i)=>`<li role="button" tabindex="0" data-rp="${i}" title="${esc(p.testo)}"><span>${esc(p.testo)}</span><b>${p.voto}</b></li>`).join('')}</ul></section>`:''};
/** Sceglie una frase: la fila dei comandi parla di lei. */
async function scegli(f,vaiLi=true){if(S.rec)return;if(due()){if(vaiLi)cerca(f.from);return}await lascia();S.frase=f;fila();if(vaiLi)cerca(f.from)}

/** La fila di comandi sotto il testo. Cambia con quello che si sta facendo. */
P.fila=()=>{
  if(due())return P.filaDue();
  const s=song(),f=S.frase,orig=s.guide?`<button class="tasto piccolo" data-orig aria-pressed="${S.orig>-40}">${s.midi?'Senti la melodia':'Senti il cantante originale'}</button>`:'';
  const breve=orig.replace('Senti il cantante originale','Senti l\'originale'),testo=t=>`<q class="frase">${esc(t)}</q>`,x='<button class="tondo" data-e="basta" aria-label="Lascia la frase" title="Lascia la frase">✕</button>';
  if(S.rifai)return `<strong data-dice></strong>${testo(S.rifai.testo)}<button class="tasto piccolo" data-e="lascia-stare">Annulla</button>`;
  if(S.fatta){const d=S.fatta;return `<strong>${d.after!=null&&d.before!=null?`Frase rifatta: da ${d.before} a ${d.after} punti`:'Frase rifatta'}</strong><button class="tasto piccolo" data-e="risenti">Riascolta</button><button class="tasto piccolo" data-e="rifai">Rifai ancora</button><button class="tasto piccolo" data-e="indietro">Torna com'era</button><button class="tasto piccolo oro" data-e="tieni">Va bene così</button>`}
  if(S.allena){const a=S.allena;return `${testo(f.testo)}<div class="scelta stretto" role="group" aria-label="Velocità">${[60,75,90,100].map(v=>`<button data-vel="${v}" aria-pressed="${a.speed===v}">${v}%</button>`).join('')}</div>${breve}${ripresa()?'<button class="tasto piccolo" data-e="rifai">Rifai questa frase</button>':''}<strong data-dice></strong><button class="tasto piccolo oro spinta" data-e="basta">Fine</button>`}
  if(f)return `${testo(f.testo)}<button class="tasto piccolo" data-e="allena">Allenati</button>${ripresa()?'<button class="tasto piccolo" data-e="rifai">Rifai questa frase</button>':''}${breve}${x}`;
  const t=S.v.fit,r=S.set.s.range;
  const gara=P.filaSerata(),d=s.duet,acc=store.get('accordi',false),cam=`<button class="tasto piccolo" data-act="webcam" aria-pressed="${!!S.cam}" title="Filmati mentre canti, per il video karaoke">Webcam</button>`,ac=`<button class="tasto piccolo" data-act="accordi" aria-pressed="${acc}">Accordi</button>${acc&&S.v.chords?.length?'<button class="link" data-act="correggi">Correggi</button>':''}`;
  if(d&&S.rec)return P.filaDuetto();
  return `${gara}${d?P.filaDuetto():''}${s.lyrics.length&&!gara?'<button class="tasto piccolo" data-act="testo">Testo</button>':''}${orig}${s.lyrics.length&&!gara&&!d?'<button class="tasto piccolo" data-act="duetto">Duetto</button>':''}${ac}
    ${s.guide&&!gara&&!d&&(t||!r)?`<button class="tasto piccolo ${t&&t.up!==s.transpose?'oro':''}" data-act="tonalita">${!t?'Trova la tua tonalità':t.up===s.transpose?'Tonalità':`Per la tua voce: ${semi(t.up-s.transpose)}`}</button>`:''}
    ${s.midi&&!gara?'<button class="tasto piccolo" data-act="midi" title="Melodia, controcanto e velocità">MIDI</button>':''}
    ${s.takes.length?'':'<button class="tasto piccolo" data-go="mix" title="Togli l\'eco, pulizia, intonazione: decidi prima di cantare">Scegli la lavorazione</button>'}
    ${cam}<button class="tasto piccolo" data-act="cuffia">Cuffia e microfono</button>
    <button class="tasto piccolo" data-act="tv" aria-pressed="${!!S.tv}" title="Testo e melodia a schermo intero su un altro schermo">TV</button>
    <div class="legenda">${S.v.guideNotes.length?`<span><i style="background:${TINTE.melodia}"></i>Melodia</span>`:''}${S.v.lines.length?`<span><i style="background:${TINTE.contro};height:5px"></i>Controcanto</span>`:''}<span><i style="background:${TINTE.voce};height:4px"></i>La tua voce</span></div>`;
};
function fila(){const p=$('.pillole');if(!p)return;p.innerHTML=P.fila();p.classList.toggle('scelta-frase',!!(S.frase||S.rifai||S.fatta||due()));dice();ritardo();stringi();
  const f=S.rifai||S.fatta||S.frase,a=f&&f.from,b=f&&f.to;$$('.righe li').forEach((e,i)=>{const l=song().lyrics[i];e.classList.toggle('scelta-r',!!f&&(f.riga!=null?f.riga===i:l.end>a+.3&&l.start<b-.3))})}
/** I tasti che non ci stanno vanno nel menù «Altro», prima quelli che servono di meno. */
const MENO=['[data-act=midi]','[data-act=testo]','[data-act=correggi]','[data-act=duetto]','[data-go=mix]','[data-act=tonalita]:not(.oro)','[data-act=tonalita]','[data-act=tv]','[data-orig]'];
function stringi(){
  const p=$('.pillole');if(!p||p.classList.contains('scelta-frase'))return;
  $('.altro',p)?.remove();const tutti=[...p.children].filter(x=>!x.classList.contains('legenda'));tutti.forEach(x=>x.hidden=false);
  const cima=tutti[0]?.offsetTop,ultimo=()=>[...p.children].filter(x=>!x.hidden&&!x.classList.contains('legenda')).pop(),fuori=()=>ultimo()&&ultimo().offsetTop>cima+8;
  if(!fuori())return;
  const b=document.createElement('button');b.className='tasto piccolo altro';b.textContent='Altro';b.setAttribute('aria-haspopup','menu');p.insertBefore(b,$('.legenda',p));const via=[];
  for(const q of MENO){if(!fuori())break;const x=$(q,p);if(x&&!x.hidden){x.hidden=true;via.push(x)}}
  // Nel menù stanno nello stesso ordine della fila
  via.sort((a,z)=>tutti.indexOf(a)-tutti.indexOf(z));
  b.onclick=e=>{e.stopPropagation();const c=$('#altro-menu');if(c)return c.remove();const m=document.createElement('div');m.id='altro-menu';m.setAttribute('role','menu');
    via.forEach(x=>{const k=document.createElement('button');k.setAttribute('role','menuitem');k.textContent=x.dataset.act==='correggi'?'Correggi gli accordi':x.textContent;if(x.getAttribute('aria-pressed')==='true')k.className='si';k.onclick=()=>{m.remove();x.click()};m.append(k)});
    document.body.append(m);const r=b.getBoundingClientRect();m.style.left=Math.min(innerWidth-m.offsetWidth-12,r.left)+'px';m.style.top=r.top-m.offsetHeight-8+'px';m.firstChild.focus();
    const chiudi=v=>{if(v.type==='keydown'&&v.key!=='Escape')return;if(v.type==='pointerdown'&&m.contains(v.target))return;if(v.type==='keydown')v.stopPropagation();m.remove();removeEventListener('pointerdown',chiudi,true);removeEventListener('keydown',chiudi,true)};
    addEventListener('pointerdown',chiudi,true);addEventListener('keydown',chiudi,true)};
}
/** Le scritte che cambiano mentre la musica va. */
function dice(){
  const e=$('.pillole [data-dice]');if(!e)return;let t='';
  if(S.rifai)t=S.pos<S.rifai.from-.15?'Rincorsa, preparati':S.pos<S.rifai.to?'Canta adesso':'Fatto';
  else if(S.allena){const a=S.allena;t=a.voto!=null?`Giro ${a.giro}: ${a.voto} punti`:S.v.guideNotes.length?(a.giro?`Giro ${a.giro}: non ti ho sentito`:'Canta: ogni giro un voto'):''}
  if(e.textContent!==t)e.textContent=t;
}
P.legaFila=r=>$('.pillole',r).addEventListener('click',e=>{
  const o=e.target.closest('[data-orig]'),v=e.target.closest('[data-vel]'),k=e.target.closest('[data-e]')?.dataset.e;
  if(o){originale(S.orig>-40?-60:-8);o.setAttribute('aria-pressed',S.orig>-40)}
  if(v)allena(+v.dataset.vel);
  if(k)({allena:()=>allena(store.get('vel',75)),rifai,basta,'lascia-stare':lasciaStare,risenti,indietro,tieni:lascia})[k]();
});

// ───────────────────────── Allenamento ─────────────────────────
async function allena(speed){
  if(S.rec||!S.frase)return;const f=S.frase;store.set('vel',speed);
  await prova(async()=>{
    // Un respiro prima e dopo, per attaccare senza affanno
    await call('fader',{i:1,db:S.orig??-60});ritorno();
    await call('practice',{from:Math.max(0,f.from-.5),to:Math.min(song().dur,f.to+.4),speed:speed/100});
    S.live=[];S.allena={speed,giro:0,voto:null,at:performance.now()};fila();
  });
}
async function fineAllena(t){if(!S.allena)return;S.allena=null;S.live=[];S.vel=1;S.pos=t??S.frase?.from??0;S.at=performance.now();await call('practice_end',{t:S.pos}).catch(()=>{})}
/** Voto di un giro: quanto della melodia è stato cantato, e quanto vicino. */
function votoGiro(p,a,b){
  const m=S.v.melody,i=Math.floor(a/.016),j=Math.min(m.length,Math.ceil(b/.016));let tot=0,cop=0,ok=0,n=0;
  const visto=new Set();
  for(const q of p){const c=Math.round(q.t/.016);let d=99;for(let k=c-6;k<=c+6;k++)if(m[k]){let x=Math.abs(q.y-m[k])%12;x=Math.min(x,12-x);d=Math.min(d,x);visto.add(k)}
    if(d<99){n++;ok+=Math.min(1,Math.max(0,1-(d-.35)/.9))}}
  for(let k=i;k<j;k++)if(m[k]){tot++;if(visto.has(k))cop++}
  return n<6||!tot?null:Math.round(100*Math.pow(ok/n,.8)*Math.sqrt(cop/tot));
}
function nuovoGiro(g){const a=S.allena,f=S.frase;a.giro=g;a.voto=votoGiro(S.live,f.from,f.to);S.live=[];dice()}

// ───────────────────────── Rifare una frase ─────────────────────────
async function rifai(){
  const f=S.fatta||S.frase;if(!f||S.rec)return;
  if(S.job)return errore('C\'è un lavoro in corso: aspetta che finisca, poi registra.');
  await lascia();
  await prova(async()=>{
    S.live=[];ritorno();await call('fader',{i:1,db:S.orig??-60});
    if(S.cam)await prova(gira);const r=await call('redo',{from:f.from,to:f.to});
    S.da=f.from;S.pos=r.at;S.at=performance.now();S.rifai={from:f.from,to:f.to,testo:f.testo,riga:f.riga};S.rec=true;tasti();fila();
  });
}
/** Ferma senza toccare la ripresa. */
async function lasciaStare(){const f=S.rifai;if(!f)return;S.rec=false;S.rifai=null;S.frase=f;S.live=[];tasti();await taglia();await prova(()=>call('rec_drop'));fila();cerca(f.from)}
/** La frase nuova è al suo posto: si riascolta subito, con un po' di quello che c'è prima. */
function rifatta(d,f){S.fatta={...f,...d};S.frase=null;S.live=[];disegna();risenti()}
async function risenti(){const f=S.fatta;cerca(Math.max(0,f.from-2));if(!S.play)play()}
async function indietro(){const f=S.fatta;if(!f)return;if(S.job)return errore('Un momento: sto ancora lavorando la ripresa.');
  if(S.play)await play();
  await prova(async()=>{await call('redo_undo',{id:f.take,prev:f.prev});S.fatta=null;S.frase={from:f.from,to:f.to,testo:f.testo,riga:f.riga};cerca(f.from);fila()})}
/** Chiude quello che era aperto: allenamento finito, frase rifatta confermata. */
async function lascia(){
  const f=S.fatta;S.fatta=null;await fineAllena();S.frase=null;
  // La versione ritoccata di prima serviva solo per tornare indietro
  if(f?.again)await prova(async()=>{S.v=await call('redo_keep',{prev:f.prev})});
  if(f&&S.page==='registra')disegna();else fila();
}
const basta=()=>lascia();

// ───────────────────────── La tonalità giusta ─────────────────────────
const scala=(a,b)=>{const lo=36,hi=84,p=x=>Math.min(100,Math.max(0,(x-lo)/(hi-lo)*100));return`left:${p(a)}%;width:${Math.max(1,p(b)-p(a))}%`};
const DO=[36,48,60,72,84].map(m=>`<i style="left:${(m-36)/48*100}%">${nome(m)}</i>`).join('');
async function tonalitaGiusta(){
  if(!S.set.s.range&&!await estensione())return;
  const s=song(),t=S.v.fit,r=S.set.s.range;
  if(!t)return avviso('In questa canzone la melodia è troppo breve per consigliarti una tonalità.');
  const fuori=x=>x<.005?'nessuna nota':x<.02?'pochissime note':`il ${Math.round(x*100)}% della melodia`,a=t.low+12*t.oct,b=t.high+12*t.oct,giusta=t.up===s.transpose;
  const o=await finestra(`<h2>${t.up===0?'La tonalità originale va bene per te':`Per la tua voce: ${semi(t.up)}`}</h2>
    <div class="estensioni"><span></span><div class="tacche">${DO}</div><em></em>
      <span>La tua voce</span><div class="pista"><b style="${scala(r[0],r[1])}"></b></div><em>${nome(r[0])} – ${nome(r[1])}</em>
      <span>Originale</span><div class="pista"><b class="m" style="${scala(a,b)}"></b></div><em>${nome(a)} – ${nome(b)}</em>
      ${t.up?`<span>Spostata</span><div class="pista"><b class="m" style="${scala(a+t.up,b+t.up)}"></b></div><em>${nome(a+t.up)} – ${nome(b+t.up)}</em>`:''}</div>
    <p>${t.up===0?`Nella tonalità originale ${t.out[0]<.005?'tutta la melodia sta':'quasi tutta la melodia sta'} nella tua voce comoda.`:`Nella tonalità originale ${fuori(t.out[0])} esce dalla tua voce comoda. Con la base spostata ${t.out[1]<.005?'ci sta tutta':`ne esce ${t.out[1]<.02?'pochissima':`il ${Math.round(t.out[1]*100)}%`}`}.`}${t.oct?` La canti ${Math.abs(t.oct)===1?'un\'ottava':Math.abs(t.oct)+' ottave'} ${t.oct<0?'sotto':'sopra'} l'originale.`:''}</p>
    ${!giusta&&s.takes.length?'<p class="nota">Le riprese già registrate si spostano insieme alla base, ma cantate di nuovo suonano più naturali.</p>':''}
    <button type="button" class="link" data-mis style="align-self:start">Misura di nuovo la mia voce</button>`,
    {ok:giusta?'':t.up?'Sposta la base':'Torna all\'originale',no:'Chiudi',dopo:d=>$('[data-mis]',d).onclick=async()=>{d.close();if(await estensione())tonalitaGiusta()}});
  if(o)prova(()=>call('transpose',{n:t.up}));
}
/** Impara fin dove arriva la voce: una nota bassa e una alta, tenute senza sforzo. */
async function estensione(){
  await prova(()=>call('mic',{on:true}));
  if(S.play)await play();
  const e=[null,null];let passo=0,tieni=[];
  const r=await finestra(`<h2>Fin dove arriva la tua voce</h2>
    <p data-cosa></p>
    <div class="nota-viva"><b data-nota>–</b><span data-stato></span></div>
    <div class="estensioni sola"><div class="tacche">${DO}</div><div class="pista"><b data-tratto hidden></b><u data-punto hidden></u></div></div>
    <button type="button" class="link" data-capo style="align-self:start">Ricomincia</button>`,{ok:'Avanti',dopo:d=>{
    const q=s=>$(s,d),ok=q('button[value=ok]');
    const mostra=()=>{
      q('[data-cosa]').innerHTML=passo?'Adesso sali. Canta una «a» e tieni ferma per un secondo la nota <b>più alta</b> che ti viene senza sforzo.':'Canta una «a» e scendi. Tieni ferma per un secondo la nota <b>più bassa</b> che ti viene bene.';
      q('[data-stato]').textContent=e[passo]==null?(passo?'La più alta comparirà qui':'La più bassa comparirà qui'):`${passo?'Più alta':'Più bassa'} finora: ${nome(e[passo])}`;
      ok.textContent=passo?'Salva':'Avanti';ok.disabled=e[passo]==null||(passo&&e[1]-e[0]<5);
      const b=q('[data-tratto]');b.hidden=e[0]==null;if(e[0]!=null)b.style.cssText=scala(e[0],e[1]??e[0]+.5);
    };
    mostra();
    S.ascolta=n=>{
      if(n.c<.8||n.m<33||n.m>90)return;
      const ora=performance.now(),p=q('[data-punto]');q('[data-nota]').textContent=nome(n.m);p.hidden=false;p.style.left=scala(n.m,n.m).slice(5).split(';')[0];
      if(tieni.length&&ora-tieni.at(-1)[0]>160)tieni=[];
      tieni.push([ora,n.m]);while(tieni.length&&ora-tieni[0][0]>900)tieni.shift();
      if(ora-tieni[0][0]<750||tieni.length<14)return;
      const v=tieni.map(x=>x[1]).sort((a,b)=>a-b),m=v[v.length>>1];
      if(v[Math.floor(v.length*.9)]-v[Math.floor(v.length*.1)]>1.3)return;
      if(e[passo]==null||(passo?m>e[1]:m<e[0])){e[passo]=Math.round(m*10)/10;mostra()}
    };
    q('[data-capo]').onclick=()=>{e[0]=e[1]=null;passo=0;tieni=[];mostra()};
    ok.addEventListener('click',v=>{if(!passo){v.preventDefault();passo=1;tieni=[];mostra()}});
  }});
  S.ascolta=null;
  if(!['registra','timbro'].includes(S.page))call('mic',{on:false}).catch(()=>{});
  if(!r)return false;
  return await prova(async()=>{S.set=await call('settings_set',{range:e});if(S.v)S.v=await call('view');disegna();return true});
}
AZ.tonalita=()=>tonalitaGiusta();AZ.estensione=()=>estensione();
