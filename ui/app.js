// Avvio, navigazione, trasporto, lavori e scorciatoie.
'use strict';
const PASSI=[['registra','Canta'],['intonazione','Intonazione'],['cori','Cori'],['timbro','Timbro'],['mix','Mix']],ALTRE=[['modelli','Modelli IA'],['opzioni','Impostazioni']];
const LIBERE=['canzoni','timbro','modelli','opzioni'];
function vai(p){
  if(!S.v&&!LIBERE.includes(p))p='canzoni';
  const mic=S.page==='registra'||S.page==='timbro';
  if(S.page==='registra'&&p!=='registra'&&(S.frase||S.fatta||S.allena))lascia();
  if(p!=='registra'&&due())chiudiSeconda();
  // Fuori da Canta la webcam è spenta; tornando si riaccende se era stata accesa
  if(p!=='registra')spegni();else if(S.vuoleCam&&!S.cam)prova(accendi).then(c=>{if(!c)S.vuoleCam=false;if(S.page==='registra'){specchio();fila()}});
  S.page=p;disegna();
  // Il microfono resta acceso solo dove serve
  if(p==='registra')prova(async()=>{S.lag=0;S.vie=(await call('mic',{on:true})).ways;ritorno();ritardo()});else if(mic&&!S.rec)call('mic',{on:false}).catch(()=>{});
  if(p==='opzioni')call('settings').then(s=>{S.set=s;if(S.page==='opzioni')disegna()});
}
function disegna(){
  const b=document.body,s=song(),voci=l=>l.map(([k,n])=>`<button data-go="${k}" ${k===S.page?'aria-current="page"':''}>${n}</button>`).join('');
  b.dataset.p=S.page;s?b.dataset.song=s.id:delete b.dataset.song;
  // Con una canzone aperta la testa parla di lei, altrimenti del programma
  const dentro=s&&S.page!=='canzoni';
  $('#sx').innerHTML=dentro?`<button class="tondo" data-go="canzoni" aria-label="Torna alla scaletta" title="La tua scaletta"><svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true"><path d="M11 3 5 9l6 6"/></svg></button><div><b>${esc(s.title)}</b><span>${esc(S.v.keyName)}, ${String(Math.round(s.bpm))} battiti</span></div>`
    :`${S.page==='canzoni'?'<img src="img/marchio.png" alt="">':'<button class="tondo" data-go="canzoni" aria-label="Torna alla scaletta"><svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true"><path d="M11 3 5 9l6 6"/></svg></button>'}<div><b>Casual Singer Studio</b></div>`;
  $('#nav').innerHTML=s?voci(PASSI):'';$('#dx').innerHTML=voci(s?ALTRE:[['timbro','Timbro'],...ALTRE]);
  const old=$('#piano'),r=document.createElement('main');r.id='piano';r.tabIndex=-1;
  const y=$('.scorre',old)?.scrollTop||0,same=old.dataset.p===S.page;r.dataset.p=S.page;
  const f=document.activeElement?.closest?.('#piano [data-pot]')?.dataset.pot;
  r.innerHTML=P[S.page].html();old.replaceWith(r);P[S.page].lega?.(r);
  if(same){const s=$('.scorre',r);if(s)s.scrollTop=y;if(f)$(`[data-pot="${f}"] svg`,r)?.focus({preventScroll:true})}
  tvSegui();$$('input[type=range]',r).forEach(riempi);$('#b-rec').disabled=$('#b-play').disabled=!S.v;S.sporco=4;
}

// ───────────── volumi e cuffia ─────────────
const FD=['base_db',null,'voice_db','choir_db'],fT={};
/** 0 base, 1 cantante originale o melodia, 2 la mia voce, 3 cori. Si sente subito, si salva alla fine. */
function volume(i,d,fine){
  const k=FD[i];if(k)song().mix[k]=d;else S.orig=d;
  if(fine){clearTimeout(fT[i]);fT[i]=0;call('fader',{i,db:d,save:true}).catch(errore)}
  else if(!fT[i])fT[i]=setTimeout(()=>{fT[i]=0;call('fader',{i,db:k?song().mix[k]:S.orig}).catch(()=>{})},40);
}
const originale=d=>volume(1,d,true);
const cuffia=()=>({gain:.9,rev:.3,space:'sala',...store.get('cuffia',{})});
const ritorno=()=>{const c=cuffia();return call('monitor',store.get('mon',false)?c:{...c,gain:0,rev:0}).then(r=>{S.vie=r.ways;ritardo()}).catch(()=>{})};
const salvaCuffia=x=>{store.set('cuffia',{...cuffia(),...x});ritorno()};
/** I due cursori sul banco. A zero la voce in cuffia è spenta. */
function banco(){
  const c=cuffia(),on=store.get('mon',false),[a,b]=$$('#ritorno input');a.value=on?Math.round(c.gain*100):0;b.value=Math.round(c.rev*100);b.disabled=!on;
  a.nextElementSibling.textContent=on?a.value+'%':'spenta';b.nextElementSibling.textContent=b.value+'%';[a,b].forEach(riempi);
}
$('#ritorno').addEventListener('input',e=>{const k=e.target.dataset.h,v=e.target.value/100;if(k==='gain'){store.set('mon',v>0);salvaCuffia(v>0?{gain:v}:{})}else salvaCuffia({rev:v});banco()});
/** Quanto dopo averla cantata la voce torna in cuffia, senza il tempo proprio dell'apparecchio. */
const VIE={ascolto:'percorso da solo ascolto',veloce:'percorso veloce',esclusiva:'uso esclusivo',normale:'percorso normale di Windows'};
function ritardo(){const p=$('[data-act=cuffia]'),pausa=S.job&&!MUTI.includes(S.job.kind);if(p)p.textContent='Cuffia e microfono'+(store.get('mon',false)&&pausa?', in pausa':store.get('mon',false)&&S.lag>0?`, ${Math.round(S.lag)} ms`:'');const e=$('[data-lag]');if(!e)return;const w=S.vie||[],v=w.includes('normale')?'normale':w.includes('esclusiva')?'esclusiva':w[0];
  e.textContent=S.lag>0?`Ritardo in cuffia circa ${Math.round(S.lag)} ms, ${VIE[v]||'percorso in apertura'}.${S.lag>45?' È troppo per ascoltarsi: spegni il ritorno o prova un\'altra uscita audio.':''}`:'Il ritardo compare appena canti.';if(S.scatti>0)e.textContent+=` Interruzioni dell'audio da quando il programma è aperto: ${S.scatti}.`}

// ───────────── regolazioni e lavori ─────────────
let rT;
/** Salva una sezione della canzone e la applica dopo una breve pausa. `solo`: basta salvare. */
function regola(k,solo){call('set',{[k]:song()[k]}).then(()=>{if(!solo){clearTimeout(rT);rT=setTimeout(lavora,160)}}).catch(errore)}
function lavora(){if(S.job){S.ancora=true;return}if(S.v&&song().takes.length)call('render').catch(e=>{if(String(e).includes('in corso'))S.ancora=true;else errore(e)})}
const MUTI=['lavora'];
async function finito(j){
  ritardo();
  S.job=null;$('#barra').hidden=true;const d=j.data||{};
  if(!j.ok){S.dopo=null;if(j.kind==='ritocco'&&S.rifai){S.frase=S.rifai;S.rifai=null;S.live=[]}if(!j.stopped)errore(j.error);else if(j.kind!=='lavora')avviso('Annullato.');if(S.v)await ricarica();return}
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
    case'ritocco':{const f=S.rifai;S.rifai=null;await ricarica();if(d.glitch)avviso('Durante la registrazione il computer ha perso qualche istante di audio: riascolta bene la frase.');rifatta(d,f);if(S.ancora){S.ancora=false;lavora()}return}
    case'seconda':S.live=[];S.ancora=false;avviso(d.score!=null?`Controcanto registrato: ${d.score} punti. Riascoltalo, o canta un altro tratto.`:'Controcanto registrato. Riascoltalo, o canta un altro tratto.','bene');if(d.clipped)avviso('Il microfono era troppo forte: abbassa il volume di ingresso o allontanati un po\'.');await ricarica();cerca(Math.max(0,d.from));return;
    case'accordi':disegnaTv();break;
    case'progressi':S.diario=d;if(S.page==='progressi')disegna();avviso('Fatto: ora i progressi contano anche le riprese di prima.','bene');return;
    case'seconda-via':S.live=[];S.ancora=false;break;
    case'meglio':avviso('Unite le frasi migliori: '+[...new Set(d.from)].join(', ')+'.','bene');break;
  }
  await ricarica();
  if(j.kind==='ripresa'&&S.turno){haCantato();fila()}
  if(S.ancora){S.ancora=false;lavora()}
}
const disegnaTv=()=>{if(S.tv)call('tv',{vedi:true}).catch(()=>{})};
async function ricarica(){
  const open=$('#dlg').open;
  await prova(async()=>{const v=await call('view');
    // Le manopole mosse mentre si lavorava restano come le ha messe l'utente
    if(S.ancora&&S.v)for(const k of['tune','mix','choirs','timbre','refrain'])v.song[k]=song()[k];
    S.v=v;S.songs=await call('songs')});
  if(!open||S.page!=='timbro')disegna();
}

// ───────────── trasporto ─────────────
const cerca=t=>{if(S.rec)return;
  // Fuori dalla frase l'allenamento finisce
  if(S.allena&&(t<S.frase.from-.5||t>S.frase.to+.4)){fineAllena(t).then(fila);return}
  S.pos=Math.max(0,t);S.at=performance.now();S.sporco=4;call('seek',{t:S.pos}).catch(()=>{})};
async function play(){if(!S.v||S.rec)return;await prova(()=>call(S.play?'pause':'play'))}
/** La lavorazione di una ripresa vecchia non deve far aspettare chi vuole cantare: si ferma e si rifà dopo. */
async function libera(){
  if(!MUTI.includes(S.job?.kind))return;S.ancora=false;call('cancel').catch(()=>{});
  for(let i=0;i<100&&S.job;i++)await new Promise(r=>setTimeout(r,50));
}
async function rec(){
  if(!S.v)return;
  if(S.rec){
    // Fermarsi prima della fine della frase vuol dire lasciarla com'era
    if(S.rifai&&S.pos<S.rifai.to-.15)return lasciaStare();
    S.rec=false;tasti();if(due()||duo())fila();await taglia();if(!await prova(async()=>{await call('rec_stop');return true})&&S.rifai){S.frase=S.rifai;S.rifai=null;fila()}return}
  await libera();
  if(S.job)return errore('C\'è un lavoro in corso: aspetta che finisca, poi registra.');
  if(S.page!=='registra')vai('registra');
  if(S.frase||S.fatta||S.allena)await lascia();
  S.live=[];const d=due();
  await prova(async()=>{let from=S.pos;if(from>song().dur-2)from=0;S.da=from;await call('mic',{on:true});ritorno();await call('fader',{i:1,db:d?lineaDb():S.orig??-60});if(!d&&S.cam)await prova(gira);await call(d?'second_rec':'rec',{from,count:S.set.s.count,singer:!d&&S.turno&&S.turno.song===song().id?S.turno.singer:''});S.rec=true;tasti();if(d||S.turno||duo())fila()});
}
function tasti(){document.body.classList.toggle('suona',S.play);$('#b-play').classList.toggle('giu',S.play&&!S.rec);$('#b-rec').classList.toggle('giu',S.rec);$('#b-play').setAttribute('aria-label',S.play?'Ferma':'Ascolta');$('#b-rec').setAttribute('aria-label',S.rec?'Ferma la registrazione':'Registra')}

const AZ={
  nuova:()=>nuova(),link:()=>daLink(),midi:()=>opzioniMidi(),'link-metti':()=>prova(()=>call('link_install')),'link-via':()=>prova(async()=>{S.link=(await call('link_uninstall')).ready;disegna()}),play,rec,inizio:()=>!S.rec&&cerca(0),
  annulla:()=>{S.dopo=null;call('cancel')},
  trascrivi:()=>has('testo')?prova(()=>call('lyrics_auto',{})):(S.dopo=()=>prova(()=>call('lyrics_auto',{})),serveModello('testo')),
  testo:()=>testo(),cuffia:()=>finestraCuffia(),meglio:()=>prova(()=>call('comp')),
  misura:async()=>{if(await chiedi('Misurare il ritardo','Alza il volume, appoggia un auricolare al microfono e tienilo fermo: sentirai otto colpi in sei secondi. Così la voce registrata cadrà esattamente a tempo con la base.','Comincia'))prova(()=>call('measure'))},
  'note-reset':()=>prova(()=>call('notes_reset')),
  ottimizza:()=>prova(()=>call('auto')),
  piano:()=>AZ_PIANO(),
  esporta:()=>esporta('mix'),'esporta-base':()=>esporta('base'),'esporta-voce':()=>esporta('voce'),
  'modelli-tutti':()=>prova(()=>call('model_get',{ids:S.models.filter(m=>!m.here).map(m=>m.id)})),
  officina:()=>prova(()=>call('voice_install')),
  'officina-via':async()=>{if(await chiedi('Disinstallare il componente?','Si liberano circa 9 GB. I modelli e le registrazioni della tua voce restano.','Disinstalla'))prova(async()=>{S.voice=await call('voice_uninstall');disegna()})},
  'voce-nuova':async()=>{const r=await finestra('<h2>Nuova voce</h2><label class="c">Di chi è?<input type="text" name="name" maxlength="40" required placeholder="Il tuo nome"></label>',{ok:'Crea'});if(r)prova(async()=>{S.voice=await call('voice_create',{name:r.name.trim()});disegna();campioni(r.name.trim())})},
  cartella:()=>prova(async()=>{const p=await Api.folder('Dove tenere le canzoni');if(p){S.set=await call('settings_set',{library:p});S.v=null;S.songs=await call('songs');disegna()}}),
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
  await finestra(`<h2>Testo della canzone</h2><div class="riga">${s.guide&&!s.midi?'<button type="button" class="tasto" data-x="auto">Trascrivi con l\'IA</button>':''}<button type="button" class="tasto" data-x="incolla">Incolla un testo</button><button type="button" class="tasto" data-x="in">Importa LRC</button>${s.lyrics.length?'<button type="button" class="tasto" data-x="out">Salva come LRC</button>':''}</div><p class="nota">Correggi le parole direttamente. Una riga svuotata si elimina. «Qui» la fa cominciare nel punto che stai ascoltando.</p><div class="testi">${righe()}</div>`,{ok:'',no:'Chiudi',largo:true,dopo:d=>{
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
  const corre=e.target.type==='range';
  if($('#dlg').open||(!corre&&/INPUT|TEXTAREA|SELECT/.test(e.target.tagName))||e.ctrlKey||e.altKey||e.metaKey)return;
  if(e.code==='Space'&&!e.target.closest('button,[role=button]')){e.preventDefault();S.rec?rec():play()}
  if(e.key.toLowerCase()==='r')rec();
  // Su un cursore Home e frecce muovono il cursore
  if(corre)return;
  if(e.key==='Home')AZ.inizio();
  if(e.target.getAttribute('role')!=='slider'){if(e.key==='ArrowLeft'&&!S.rec)cerca(S.pos-5);if(e.key==='ArrowRight'&&!S.rec)cerca(S.pos+5)}
});
// Lasciato il cursore, la tastiera torna al trasporto
document.addEventListener('pointerup',e=>{if(e.target.type==='range')setTimeout(()=>e.target.blur())});
document.addEventListener('contextmenu',e=>{if(!/INPUT|TEXTAREA/.test(e.target.tagName))e.preventDefault()});

// ───────────── eventi del motore e animazione ─────────────
const now=()=>performance.now();
function evento(e,d){
  if(e==='tick'){if(d.lag&&(!S.lag||Math.abs(d.lag-S.lag)>1)){S.lag=d.lag;ritardo()}
    S.lv=[d.l,d.r,d.mic];
    if(S.play!==d.play){S.play=d.play;tasti()}
    S.vel=d.speed||1;S.scatti=d.drops;
    if(S.allena){if(!d.loop){if(now()-S.allena.at>600){S.allena=null;S.live=[];fila()}}else if(d.laps>S.allena.giro)nuovoGiro(d.laps)}
    // L'orologio locale scorre liscio; si corregge solo se si allontana
    const ora=now(),mio=S.pos+(S.play?(ora-S.at)/1000*S.vel:0);
    if(!S.play||Math.abs(mio-d.pos)>.06){S.pos=d.pos}else S.pos=mio+(d.pos-mio)*.1;S.at=ora;
    if(S.rifai&&S.rec&&d.pos>S.rifai.to+.5)rec();
    if(d.ended){if(S.rec)rec()}
  }
  if(e==='nota'&&S.ascolta){S.ascolta(d);return}
  if(e==='nota'&&d.t!=null&&(S.rec||S.play)){
    const v=S.v;let m=d.m;if(!v)return;const k=Math.round(d.t/.016),g=v.second?.curve[k]||v.melody[k]||S.last;if(g){S.last=g;m+=12*Math.round((g-m)/12)}
    if(S.rec||S.allena){S.live.push({t:d.t,y:m});if(S.live.length>9000)S.live.splice(0,2000)}
  }
  if(e==='job'){const nuovo=!S.job;S.job=d;if(nuovo)ritardo();const m=MUTI.includes(d.kind);if(!m||(S.muto??=performance.now())&&performance.now()-S.muto>900){$('#barra').hidden=false;$('#barra-t').textContent=d.text;$('#barra b').style.width=d.f*100+'%'}}
  if(e==='job-end'){S.muto=null;finito(d)}
  if(e==='audio-error'){S.play=false;if(S.rifai)lasciaStare();else if(S.rec){S.rec=false;taglia().then(()=>prova(()=>call('rec_stop')))}tasti();errore(d)}
  if(e==='tv')tvDice(d);
  if(e==='update'){$('#barra').hidden=false;$('#barra-t').textContent='Scarico la nuova versione';$('#barra b').style.width=d.done/d.total*100+'%'}
}
for(const k of['pointermove','pointerdown','pointerup','wheel','keydown','resize'])addEventListener(k,()=>{S.sporco=Math.max(S.sporco,3)},{passive:true,capture:true});
/** L'anello del tasto rosso respira con il microfono; accanto, l'uscita. */
const LV=[0,0,0];
function livelli(dt){
  const db=x=>Math.min(1,Math.max(0,1+20*Math.log10(Math.max(1e-4,x))/48));
  S.lv.forEach((x,i)=>{const v=db(x);LV[i]=v>LV[i]?v:Math.max(v,LV[i]-dt/650)});S.lv=S.lv.map(x=>x*Math.pow(.9,dt/16));
  const[l,r,m]=LV.map(v=>v.toFixed(2)),a=$$('#livelli i'),b=$('#b-rec');
  for(const[e,v]of[[a[0],l],[a[1],r],[b,S.rec||S.page==='registra'?m:0]])if(e._l!==v){e._l=v;e.style.setProperty('--l',v)}
  b.classList.toggle('forte',LV[2]>.985);
}
{const o=$('#onda'),va=e=>{const q=o.getBoundingClientRect();if(S.v)cerca(Math.min(.999,Math.max(0,(e.clientX-q.left)/q.width))*song().dur)};
o.onpointerdown=e=>{if(S.rec)return;o.setPointerCapture(e.pointerId);va(e);o.onpointermove=va;o.onpointerup=()=>o.onpointermove=null}}
let t0=performance.now();
function giro(t){
  const dt=Math.min(80,t-t0);t0=t;
  const pos=S.pos+(S.play?(performance.now()-S.at)/1000*(S.vel||1):0);
  // Da fermo non si ridisegna: il computer resta libero per l'audio e l'IA
  const vivo=S.play||S.rec||S.sporco>0;if(S.sporco>0)S.sporco--;
  livelli(dt);
  // Durante il conteggio si vedono i secondi che mancano
  const c=pos<0?'−'+Math.ceil(-pos):mmss(pos);if($('#conta').textContent!==c)$('#conta').textContent=c;
  if(!document.hidden&&vivo&&S.v){const v=S.v;if($('#durata').textContent!==mmss(song().dur))$('#durata').textContent=mmss(song().dur);
    if($('#onda').offsetParent)onda($('#onda'),v.peaks,song().dur,Math.max(0,pos),S.page==='intonazione'&&v.voice?[P.intonazione.vista?.t0||0,(P.intonazione.vista?.t0||0)+(P.intonazione.vista?.span||0)]:null,S.page==='registra'&&due()?song().second?.spans:null)}
  if(!document.hidden&&vivo)P[S.page].passo?.(pos,dt);
  requestAnimationFrame(giro);
}
if(T){
  // Trascinare un file sulla finestra
  T.event.listen('tauri://drag-enter',()=>document.body.classList.add('trascina'));T.event.listen('tauri://drag-leave',()=>document.body.classList.remove('trascina'));
  T.event.listen('tauri://drag-drop',e=>{document.body.classList.remove('trascina');const p=e.payload.paths?.[0];if(p&&!S.rec&&!$('#dlg').open){vai('canzoni');nuova(p)}});
}
/** L'apertura resta finché il programma è pronto, e almeno il tempo di leggerla. Un clic o un tasto la salta. */
const apertura=(()=>{
  const e=$('#apertura'),inizio=performance.now();let via=false;
  const chiudi=()=>{if(via)return;via=true;e.classList.add('via');setTimeout(()=>e.remove(),450)};
  setTimeout(chiudi,12000); // se l'avvio si inceppa, l'errore deve potersi leggere
  return{pronta(){const salta=v=>{removeEventListener('keydown',salta,true);v?.stopPropagation?.();chiudi()};
    e.onclick=salta;addEventListener('keydown',salta,true);return new Promise(r=>setTimeout(()=>{salta();r()},Math.max(0,1900-(performance.now()-inizio))))}};
})();
(async()=>{
  await Api.listen(evento);
  const i=await call('init').catch(e=>{errore(e);return null});
  if(i){Object.assign(S,{version:i.version,songs:i.songs,set:i.settings,models:i.models,voice:i.voice,link:i.link,choirs:i.choirs});if(i.open){S.v=i.open}S.party=await call('party').catch(()=>S.party)}
  await Promise.all([['400','Testo'],['500','Testo'],['600','Testo'],['700','Insegna'],['800','Insegna']].map(([w,f])=>document.fonts.load(`${w} 14px ${f}`))).catch(()=>{});disegna();banco();tasti();requestAnimationFrame(giro);await apertura.pronta();
  if(i?.updated)avviso(`Aggiornato alla versione ${i.version}.`,'bene');
  if(i?.engine.error)errore(i.engine.error);
  setTimeout(()=>aggiorna(true),4000);
})();
