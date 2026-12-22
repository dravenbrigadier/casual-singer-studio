// Avvio, navigazione, trasporto, lavori e scorciatoie.
'use strict';
const PAGINE=[['canzoni','Canzoni'],['registra','Registra'],['intonazione','Intonazione'],['cori','Cori'],['timbro','Timbro'],['mix','Mix'],['modelli','Modelli IA'],['opzioni','Impostazioni']];
const LIBERE=['canzoni','timbro','modelli','opzioni'];
function vai(p){
  if(!S.v&&!LIBERE.includes(p))p='canzoni';
  const mic=S.page==='registra'||S.page==='timbro';S.page=p;disegna();
  // Il microfono resta acceso solo dove serve
  if(p==='registra')prova(async()=>{S.lag=0;S.vie=(await call('mic',{on:true})).ways;ritorno();ritardo()});else if(mic&&!S.rec)call('mic',{on:false}).catch(()=>{});
  if(p==='opzioni')call('settings').then(s=>{S.set=s;if(S.page==='opzioni')disegna()});
}
function disegna(){
  $('#nav').innerHTML=PAGINE.map(([k,n])=>`<button data-go="${k}" class="${k==='modelli'?'dx':''}" ${k===S.page?'aria-current="page"':''} ${!S.v&&!LIBERE.includes(k)?'disabled title="Apri prima una canzone"':''}>${n}</button>`).join('');
  const old=$('#piano'),r=document.createElement('main');r.id='piano';r.tabIndex=-1;
  const y=$('.scorre',old)?.scrollTop||0,same=old.dataset.p===S.page;r.dataset.p=S.page;
  const f=document.activeElement?.closest?.('#piano [data-pot]')?.dataset.pot;
  r.innerHTML=P[S.page].html();old.replaceWith(r);P[S.page].lega?.(r);
  if(same){const s=$('.scorre',r);if(s)s.scrollTop=y;if(f)$(`[data-pot="${f}"] svg`,r)?.focus({preventScroll:true})}
  $('#b-rec').disabled=$('#b-play').disabled=!S.v;S.sporco=4;
}

// ───────────── banco: fader ─────────────
const FD=[[0,'Base','base_db'],[1,'Originale',null],[2,'La mia voce','voice_db'],[3,'Cori','choir_db']];
const D2Y=d=>d<=-40?1:d>=-10?(6-d)/16*.62:.62+(-10-d)/30*.38,Y2D=y=>y>=.985?-60:y<=.62?6-y/.62*16:-10-(y-.62)/.38*30;
function faders(){
  const m=song()?.mix;
  $('#fader').innerHTML=FD.map(([i,n,k])=>{const d=k?m?.[k]??0:S.orig??-60,no=!S.v||(i===1&&!song().guide)||(i===2&&!S.v.voice)||(i===3&&!song().choirs.some(c=>c.on));return `<div class="fd ${no?'no':''}" data-f="${i}"><output>${d<=-40?'muto':(d>0?'+':'')+d.toFixed(1).replace('.',',')}</output><div class="corsia" tabindex="${no?-1:0}" role="slider" aria-label="Volume ${n}" aria-valuemin="-40" aria-valuemax="6" aria-valuenow="${Math.max(-40,d).toFixed(1)}"><div class="cap" style="top:${6+106*D2Y(d)}px"></div></div><div class="et">${i===1&&song()?.midi?'Melodia':n}</div></div>`}).join('');
}
$('#fader').addEventListener('pointerdown',e=>{
  const c=e.target.closest('.corsia'),f=c?.closest('.fd');if(!f||f.classList.contains('no'))return;c.setPointerCapture(e.pointerId);
  const q=c.getBoundingClientRect(),i=+f.dataset.f;const on=c.querySelector('.cap').getBoundingClientRect();const off=e.clientY>=on.top&&e.clientY<=on.bottom?e.clientY-(on.top+on.bottom)/2:0;
  const mv=(m,save)=>fader(i,Y2D(Math.min(1,Math.max(0,(m.clientY-off-q.top-6)/106))),save,f);
  mv(e);c.onpointermove=m=>mv(m);c.onpointerup=c.onpointercancel=m=>{c.onpointermove=c.onpointerup=null;mv(m,true)};
});
$('#fader').addEventListener('dblclick',e=>{const f=e.target.closest('.fd');if(f&&!f.classList.contains('no'))fader(+f.dataset.f,+f.dataset.f===1?-60:0,true,f)});
$('#fader').addEventListener('keydown',e=>{const f=e.target.closest('.fd'),k={ArrowUp:1,ArrowDown:-1}[e.key];if(!f||!k)return;e.preventDefault();const n=FD[f.dataset.f][2];fader(+f.dataset.f,Math.max(-41,(n?song().mix[n]:S.orig)+k),true,f)});
let fT={};
function fader(i,d,save,f){
  d=Math.abs(d)<.45?0:Math.round(d*2)/2;if(d<=-40)d=-60;const k=FD[i][2];if(k)song().mix[k]=d;else S.orig=d;
  $('.cap',f).style.top=6+106*D2Y(d)+'px';$('output',f).textContent=d<=-40?'muto':(d>0?'+':'')+d.toFixed(1).replace('.',',');$('.corsia',f).setAttribute('aria-valuenow',Math.max(-40,d));
  if(save){clearTimeout(fT[i]);call('fader',{i,db:d,save:true}).catch(errore)}else if(!fT[i])fT[i]=setTimeout(()=>{fT[i]=0;call('fader',{i,db:k?song().mix[k]:S.orig}).catch(()=>{})},40);
  if(i===1&&S.page==='registra'){const o=$('[data-r=orig]');if(o)o.checked=d>-40}
}
const cuffia=()=>({gain:.9,rev:.3,space:'sala',...store.get('cuffia',{})});
const ritorno=()=>{const c=cuffia();return call('monitor',store.get('mon',false)?c:{...c,gain:0,rev:0}).catch(()=>{})};
/** Quanto dopo averla cantata la voce torna in cuffia, senza il tempo proprio dell'apparecchio. */
const VIE={veloce:'percorso veloce',esclusiva:'uso esclusivo',normale:'percorso normale di Windows'};
function ritardo(){const e=$('[data-lag]');if(!e)return;const w=S.vie||[],v=w.includes('normale')?'normale':w.includes('esclusiva')?'esclusiva':w[0];
  e.textContent=S.lag>0?`Ritardo in cuffia circa ${Math.round(S.lag)} ms, ${VIE[v]||'percorso in apertura'}.${S.lag>45?' È troppo per ascoltarsi: spegni il ritorno o prova un\'altra uscita audio.':''}`:'Il ritardo compare appena canti.'}

// ───────────── regolazioni e lavori ─────────────
let rT;
/** Salva una sezione della canzone e la applica dopo una breve pausa. `solo`: basta salvare. */
function regola(k,solo){call('set',{[k]:song()[k]}).then(()=>{if(!solo){clearTimeout(rT);rT=setTimeout(lavora,160)}}).catch(errore);if(k==='choirs')faders()}
function lavora(){if(S.job){S.ancora=true;return}if(S.v&&song().takes.length)call('render').catch(e=>{if(String(e).includes('in corso'))S.ancora=true;else errore(e)})}
const MUTI=['lavora'];
async function finito(j){
  S.job=null;$('#barra').hidden=true;const d=j.data||{};
  if(!j.ok){S.dopo=null;if(!j.stopped)errore(j.error);else if(j.kind!=='lavora')avviso('Annullato.');if(S.v)await ricarica();return}
  switch(j.kind){
    case'importa':S.songs=await call('songs');await apri(d.id);avviso(d.note?'Canzone pronta. '+d.note:'Canzone pronta. Premi il tasto rosso e canta.',d.note?'':'bene');return;
    case'modelli':S.models=d;disegna();if(S.dopo){const f=S.dopo;S.dopo=null;f()}else avviso('Modelli pronti.','bene');return;
    case'link':S.link=d.ready;if(S.page==='modelli')disegna();if(S.dopo)S.dopo();else avviso('Componente per i link pronto.','bene');return;
    case'officina':S.voice=d;disegna();avviso('Il componente della voce è pronto.','bene');return;
    case'addestra':S.voice=d;disegna();avviso('Il modello della tua voce è pronto. Premi Usa per provarlo.','bene',0);return;
    case'campioni':S.voice=d;S.finestra?.();return;
    case'misura':S.set=await call('settings');disegna();avviso(`Ritardo misurato: ${String(d.ms).replace('.',',')} ms. Da ora la voce resta a tempo con la base.`,'bene');return;
    case'esporta':avviso('Esportata: '+d.path.split(/[\\/]/).pop(),'bene',9000);Api.show(d.path).catch(()=>{});return;
    case'ripresa':case'ottimizza':if(j.kind==='ripresa'&&!S.play)cerca(S.da||0);if(d.glitch)avviso('Durante la registrazione il computer ha perso qualche istante di audio. Chiudi i programmi pesanti e, se la voce non è a tempo, ripeti la ripresa.');if(d.nudged)avviso(`Voce ${d.nudged>0?'anticipata':'ritardata'} di ${Math.abs(d.nudged)} ms per stare a tempo.`);S.live=[];break;
    case'meglio':avviso('Unite le frasi migliori: '+[...new Set(d.from)].join(', ')+'.','bene');break;
  }
  await ricarica();
  if(S.ancora){S.ancora=false;lavora()}
}
async function ricarica(){
  const open=$('#dlg').open;
  await prova(async()=>{const v=await call('view');
    // Le manopole mosse mentre si lavorava restano come le ha messe l'utente
    if(S.ancora&&S.v)for(const k of['tune','mix','choirs','timbre'])v.song[k]=song()[k];
    S.v=v;S.songs=await call('songs')});
  if(!open||S.page!=='timbro')disegna();faders();
}

// ───────────── trasporto ─────────────
const cerca=t=>{S.pos=Math.max(0,t);S.at=performance.now();S.sporco=4;call('seek',{t:S.pos}).catch(()=>{})};
async function play(){if(!S.v||S.rec)return;await prova(()=>call(S.play?'pause':'play'))}
async function rec(){
  if(!S.v)return;
  if(S.rec){S.rec=false;tasti();await prova(()=>call('rec_stop'));return}
  if(S.job)return errore('C\'è un lavoro in corso: aspetta che finisca, poi registra.');
  if(S.page!=='registra')vai('registra');
  S.live=[];
  await prova(async()=>{let from=S.pos;if(from>song().dur-2)from=0;S.da=from;await call('mic',{on:true});ritorno();await call('fader',{i:1,db:S.orig??-60});await call('rec',{from,count:S.set.s.count});S.rec=true;tasti()});
}
function tasti(){$('#b-play').classList.toggle('giu',S.play&&!S.rec);$('#b-rec').classList.toggle('giu',S.rec);$('#b-play').setAttribute('aria-label',S.play?'Ferma':'Ascolta');$('#b-rec').setAttribute('aria-label',S.rec?'Ferma la registrazione':'Registra')}

const AZ={
  nuova:()=>nuova(),link:()=>daLink(),midi:()=>opzioniMidi(),'link-metti':()=>prova(()=>call('link_install')),'link-via':()=>prova(async()=>{S.link=(await call('link_uninstall')).ready;disegna()}),play,rec,inizio:()=>!S.rec&&cerca(0),
  annulla:()=>{S.dopo=null;call('cancel')},
  trascrivi:()=>has('testo')?prova(()=>call('lyrics_auto',{})):(S.dopo=()=>prova(()=>call('lyrics_auto',{})),serveModello('testo')),
  testo:()=>testo(),meglio:()=>prova(()=>call('comp')),
  misura:async()=>{if(await chiedi('Misurare il ritardo','Alza il volume, appoggia un auricolare al microfono e tienilo fermo: sentirai otto colpi in sei secondi. Così la voce registrata cadrà esattamente a tempo con la base.','Comincia'))prova(()=>call('measure'))},
  'note-reset':()=>prova(()=>call('notes_reset')),
  ottimizza:()=>prova(()=>call('auto')),
  esporta:()=>esporta('mix'),'esporta-base':()=>esporta('base'),'esporta-voce':()=>esporta('voce'),
  'modelli-tutti':()=>prova(()=>call('model_get',{ids:S.models.filter(m=>!m.here).map(m=>m.id)})),
  officina:()=>prova(()=>call('voice_install')),
  'officina-via':async()=>{if(await chiedi('Disinstallare il componente?','Si liberano circa 9 GB. I modelli e le registrazioni della tua voce restano.','Disinstalla'))prova(async()=>{S.voice=await call('voice_uninstall');disegna()})},
  'voce-nuova':async()=>{const r=await finestra('<h2>Nuova voce</h2><label class="c">Di chi è?<input type="text" name="name" maxlength="40" required placeholder="Il tuo nome"></label>',{ok:'Crea'});if(r)prova(async()=>{S.voice=await call('voice_create',{name:r.name.trim()});disegna();campioni(r.name.trim())})},
  cartella:()=>prova(async()=>{const p=await Api.folder('Dove tenere le canzoni');if(p){S.set=await call('settings_set',{library:p});S.v=null;S.songs=await call('songs');disegna();faders()}}),
  'mostra-cartella':()=>Api.show(S.set.library).catch(errore),
  aggiorna:()=>aggiorna(false),
};
async function esporta(what){
  const s=song(),n=(s.artist?s.artist+' - ':'')+s.title+({mix:'',base:' (base)',voce:' (voce)'})[what];
  const p=await Api.save('Esporta',n.replace(/[\\/:*?"<>|]/g,' ')+(what==='mix'?'.mp3':'.wav'),[{name:'MP3 320 kbit/s',extensions:['mp3']},{name:'FLAC',extensions:['flac']},{name:'WAV',extensions:['wav']}].sort((a,b)=>what==='mix'?0:(b.extensions[0]==='wav')-(a.extensions[0]==='wav')));
  if(p)prova(()=>call('export',{path:p,what}));
}
async function testo(){
  const s=song(),righe=()=>song().lyrics.map((l,i)=>`<div data-i="${i}"><button type="button" class="t" title="Ascolta da qui">${mmss(l.start)}</button><input type="text" value="${esc(l.words.map(w=>w.text).join(' '))}" aria-label="Riga ${i+1}"><button type="button" class="link" data-ora title="La riga comincia nel punto che stai ascoltando">Qui</button></div>`).join('')||'<p class="nota">Nessuna riga.</p>';
  await finestra(`<h2>Testo della canzone</h2><div class="riga">${s.guide&&!s.midi?'<button type="button" class="tasto carta" data-x="auto">Trascrivi con l\'IA</button>':''}<button type="button" class="tasto carta" data-x="incolla">Incolla un testo</button><button type="button" class="tasto carta" data-x="in">Importa LRC</button>${s.lyrics.length?'<button type="button" class="tasto carta" data-x="out">Salva come LRC</button>':''}</div><p class="nota">Correggi le parole direttamente. Una riga svuotata si elimina. «Qui» la fa cominciare nel punto che stai ascoltando.</p><div class="testi">${righe()}</div>`,{ok:'',no:'Chiudi',largo:true,dopo:d=>{
    const l=$('.testi',d),rifai=v=>{S.v=v;l.innerHTML=righe()};
    l.onchange=e=>{const i=+e.target.closest('[data-i]').dataset.i;prova(async()=>rifai(await call('lyrics_line',{i,text:e.target.value})))};
    l.onclick=e=>{const r=e.target.closest('[data-i]');if(!r)return;const i=+r.dataset.i;if(e.target.className==='t'){cerca(song().lyrics[i].start-.2);if(!S.play)play()}if('ora'in e.target.dataset)prova(async()=>rifai(await call('lyrics_line',{i,start:S.pos})))};
    $$('[data-x]',d).forEach(b=>b.onclick=async()=>{const x=b.dataset.x;
      if(x==='auto'){d.close();AZ.trascrivi()}
      if(x==='incolla'){d.close();const r=await finestra('<h2>Incolla il testo</h2><p>Una riga per verso. I tempi si ricavano da soli dalla voce originale; se il testo era già stato trascritto sono più precisi.</p><textarea name="text" rows="14" required></textarea>',{ok:'Metti a tempo',largo:true});if(r)prova(async()=>{S.v=await call('lyrics_text',{text:r.text});disegna();testo()})}
      if(x==='in'){const p=await Api.open('Scegli un file LRC','Testo a tempo',['lrc','txt']);if(p)prova(async()=>rifai(await call('lrc_in',{path:p})))}
      if(x==='out'){const p=await Api.save('Salva il testo',s.title+'.lrc',[{name:'LRC',extensions:['lrc']}]);if(p)prova(()=>call('lrc_out',{path:p}))}});
  }});
  if(S.page==='registra')disegna();
}
async function aggiorna(auto){
  const u=await(auto?call('update_check',{auto}).catch(()=>null):prova(()=>call('update_check',{auto})));
  if(!u){if(!auto&&u===null)avviso('Hai già l\'ultima versione.','bene');return}
  if(await finestra(`<h2>È uscita la versione ${esc(u.version)}</h2><div style="white-space:pre-wrap;max-height:40vh;overflow:auto">${esc(u.notes)}</div><p class="nota">Il programma si chiude, si aggiorna (${mb(u.size)}) e si riapre. Canzoni e riprese restano.</p>`,{ok:'Aggiorna',no:'Più tardi'}))prova(()=>Api.update());
}

document.addEventListener('click',e=>{
  const w=e.target.closest('[data-win]');if(w){const k=w.dataset.win;if(k==='min')Api.win.minimize();if(k==='max')Api.win.toggleMaximize();if(k==='close')Api.win.close();return}
  const g=e.target.closest('[data-go]');if(g&&!g.disabled){vai(g.dataset.go);return}
  const a=e.target.closest('[data-act]');if(a&&!a.disabled)AZ[a.dataset.act]?.();
});
document.addEventListener('keydown',e=>{
  if($('#dlg').open||/INPUT|TEXTAREA|SELECT/.test(e.target.tagName)||e.ctrlKey||e.altKey||e.metaKey)return;
  if(e.code==='Space'&&!e.target.closest('button,[role=button]')){e.preventDefault();S.rec?rec():play()}
  if(e.key.toLowerCase()==='r')rec();
  if(e.key==='Home')AZ.inizio();
  if(e.target.getAttribute('role')!=='slider'){if(e.key==='ArrowLeft'&&!S.rec)cerca(S.pos-5);if(e.key==='ArrowRight'&&!S.rec)cerca(S.pos+5)}
});
document.addEventListener('contextmenu',e=>{if(!/INPUT|TEXTAREA/.test(e.target.tagName))e.preventDefault()});

// ───────────── eventi del motore e animazione ─────────────
const vu=[new Vu($('#vu-l')),new Vu($('#vu-r')),new Vu($('#vu-m'))],bob=new Bobine($('#bobine'));
function evento(e,d){
  if(e==='tick'){if(d.lag&&(!S.lag||Math.abs(d.lag-S.lag)>1)){S.lag=d.lag;ritardo()}
    S.lv=[d.l,d.r,d.mic];
    if(S.play!==d.play){S.play=d.play;tasti()}
    // L'orologio locale scorre liscio; si corregge solo se si allontana
    const now=performance.now(),mio=S.pos+(S.play?(now-S.at)/1000:0);
    if(!S.play||Math.abs(mio-d.pos)>.06){S.pos=d.pos}else S.pos=mio+(d.pos-mio)*.1;S.at=now;
    if(d.ended){if(S.rec)rec()}
  }
  if(e==='nota'&&d.t!=null&&(S.rec||S.play)){
    const v=S.v;let m=d.m;if(!v)return;const g=v.melody[Math.round(d.t/.016)]||S.last;if(g){S.last=g;m+=12*Math.round((g-m)/12)}
    if(S.rec){S.live.push({t:d.t,y:m});if(S.live.length>9000)S.live.splice(0,2000)}
  }
  if(e==='job'){S.job=d;const m=MUTI.includes(d.kind);if(!m||(S.muto??=performance.now())&&performance.now()-S.muto>900){$('#barra').hidden=false;$('#barra-t').textContent=d.text;$('#barra b').style.width=d.f*100+'%'}}
  if(e==='job-end'){S.muto=null;finito(d)}
  if(e==='audio-error'){S.play=false;if(S.rec){S.rec=false;prova(()=>call('rec_stop'))}tasti();errore(d)}
  if(e==='update'){$('#barra').hidden=false;$('#barra-t').textContent='Scarico la nuova versione';$('#barra b').style.width=d.done/d.total*100+'%'}
}
for(const k of['pointermove','pointerdown','pointerup','wheel','keydown','resize'])addEventListener(k,()=>{S.sporco=Math.max(S.sporco,3)},{passive:true,capture:true});
let t0=performance.now();
function giro(t){
  const dt=Math.min(80,t-t0);t0=t;
  const pos=S.pos+(S.play?(performance.now()-S.at)/1000:0);
  // Da fermo non si ridisegna: il computer resta libero per l'audio e l'IA
  const vivo=S.play||S.rec||S.sporco>0;if(S.sporco>0)S.sporco--;
  vu.forEach((m,i)=>{if(vivo||S.lv[i]>.002||m.p>.004)m.passo(S.lv[i],dt)});S.lv=S.lv.map(x=>x*Math.pow(.9,dt/16));
  if(vivo)bob.passo(S.v?Math.min(1,Math.max(0,pos/song().dur)):0,S.play||S.rec?dt/16.7:0,S.rec);
  const c=(pos<0?'-':'')+mmss(Math.abs(pos))+'.'+Math.floor(Math.abs(pos)*10%10);if($('#conta').textContent!==c)$('#conta').textContent=c;
  if(!document.hidden&&vivo)P[S.page].passo?.(pos,dt);
  requestAnimationFrame(giro);
}
if(T){
  // Trascinare un file sulla finestra
  T.event.listen('tauri://drag-enter',()=>document.body.classList.add('trascina'));T.event.listen('tauri://drag-leave',()=>document.body.classList.remove('trascina'));
  T.event.listen('tauri://drag-drop',e=>{document.body.classList.remove('trascina');const p=e.payload.paths?.[0];if(p&&!S.rec&&!$('#dlg').open){vai('canzoni');nuova(p)}});
}
(async()=>{
  await Api.listen(evento);
  const i=await call('init').catch(e=>{errore(e);return null});
  if(i){Object.assign(S,{version:i.version,songs:i.songs,set:i.settings,models:i.models,voice:i.voice,link:i.link,choirs:i.choirs});if(i.open){S.v=i.open}}
  await Promise.all(['400','600','800'].map(w=>document.fonts.load(w+' 14px Targa'))).catch(()=>{});disegna();faders();tasti();requestAnimationFrame(giro);
  if(i?.updated)avviso(`Aggiornato alla versione ${i.version}.`,'bene');
  if(i?.engine.error)errore(i.engine.error);
  setTimeout(()=>aggiorna(true),4000);
})();
