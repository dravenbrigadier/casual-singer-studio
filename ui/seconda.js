// Il controcanto cantato da chi usa il programma: una seconda voce sopra la prima, un tratto alla volta.
'use strict';
const due=()=>S.v?.second;
const LINEE={'terza+':'Terza sopra','terza-':'Terza sotto','sesta-':'Sesta sotto',libera:'Libera, senza guida'};
const linee=()=>[...S.v.lines.map((_,i)=>[`midi${i+1}`,S.v.lines.length>1?`Dal MIDI, ${i+1}`:'Dal MIDI']),...Object.entries(LINEE)];
CORI.tua=['Controcanto','tuo'];
const lineaDb=()=>store.get('linea',true)?-4:-60;

async function apriSeconda(){
  if(S.rec)return;
  if(S.job)return errore('Un momento: sto ancora lavorando la ripresa.');
  if(S.play)await play();
  await lascia();
  await prova(async()=>{S.v=await call('second_open');S.live=[];if(S.page!=='registra')vai('registra');else disegna();await call('fader',{i:1,db:lineaDb()})});
}
async function chiudiSeconda(){
  if(!due()||S.rec)return;
  delete S.v.second;S.live=[];if(S.play)await play();
  await call('second_close').catch(()=>{});call('fader',{i:1,db:S.orig??-60}).catch(()=>{});
  if(S.page==='registra')disegna();
}
P.filaDue=()=>{
  const d=due(),s=song().second,l=store.get('linea',true);
  return `<strong>${S.rec?'Canta il controcanto':s?'Controcanto':'Premi il rosso e canta sopra la tua voce'}</strong>
    <select data-linea aria-label="Linea da seguire" ${S.rec?'disabled':''}>${linee().map(([k,n])=>`<option value="${k}" ${k===d.kind?'selected':''}>${n}</option>`).join('')}</select>
    ${d.notes.length?`<button class="tasto piccolo" data-e2="linea" aria-pressed="${l}">Senti la linea</button>`:''}
    ${S.rec?'':`${song().second_undo?'<button class="tasto piccolo" data-e2="annulla">Annulla l\'ultima</button>':''}${s?'<button class="tasto piccolo" data-e2="via">Elimina</button>':''}<button class="tasto piccolo oro spinta" data-e2="fine">Fine</button>`}`;
};
P.legaDue=r=>{const p=$('.pillole',r);
  p.addEventListener('change',e=>{if('linea'in e.target.dataset)prova(async()=>{S.v=await call('second_line',{line:e.target.value});disegna();if(song().second)lavora()})});
  p.addEventListener('click',e=>{const k=e.target.closest('[data-e2]')?.dataset.e2;if(!k)return;
    ({fine:chiudiSeconda,
      linea:()=>{store.set('linea',!store.get('linea',true));call('fader',{i:1,db:lineaDb()}).catch(()=>{});fila()},
      annulla:()=>prova(()=>call('second_undo')),
      via:async()=>{if(await chiedi('Eliminare il controcanto?','Si cancella tutta la seconda voce di questa canzone. La voce principale resta. Non si può annullare.','Elimina',true))prova(()=>call('second_delete'))}})[k]()});
};
/** Il controcanto sulla corsia: la linea in primo piano, la melodia principale dietro. */
P.passoDue=(c,pos,alta)=>{
  const d=due();
  S.v.guideNotes.forEach(n=>{if(c.vede(n))c.barra(n,n.midi,'#6d4a8659',alta*.5)});
  d.notes.forEach(n=>{if(c.vede(n))c.barra(n,n.midi,pos>n.end?TINTE.controFatto:TINTE.contro,alta)});
};
/** Riquadro nella pagina Cori. */
P.cartaDue=()=>{const s=song(),i=s.choirs.findIndex(c=>c.kind==='tua');
  return s.duet?'':i<0?`<div class="coro tua"><button class="tasto oro" data-act="seconda">Canta il controcanto</button><p class="nota">La canti tu, sopra la tua voce, seguendo ${S.v.lines.length?'la linea del MIDI o una terza':'una terza o una linea tua'}. Il programma la pulisce, la intona e la mette nel mix.</p></div>`:'';
};
AZ.seconda=()=>due()?chiudiSeconda():apriSeconda();

// ───────────────────────── Testo sulla TV ─────────────────────────
AZ.tv=async()=>{
  if(S.tv)return prova(()=>Api.tv('chiudi'));
  await prova(async()=>{
    const l=await Api.tv('schermi'),altri=l.map((x,i)=>({...x,i})).filter(x=>!x.qui);
    let i=altri[0]?.i;
    if(!altri.length){if(!await finestra('<h2>Non vedo un secondo schermo</h2><p>Collega la TV con un cavo HDMI, oppure premi Windows + K per collegarla senza fili. Poi premi Windows + P e scegli «Estendi».</p><p class="nota">Senza TV puoi aprire il testo in una finestra e spostarla dove vuoi.</p>',{ok:'Apri in una finestra',no:'Chiudi'}))return;i=-1}
    else if(altri.length>1){const r=await finestra(`<h2>Su quale schermo?</h2><div class="opz">${altri.map((x,k)=>`<label><input type="radio" name="i" value="${x.i}" ${k?'':'checked'}><b>Schermo ${x.i+1}</b><small>${x.w} × ${x.h}</small></label>`).join('')}</div>`,{ok:'Apri'});if(!r)return;i=+r.i}
    await Api.tv('apri',i);S.tv=true;fila();
  });
};
function tvDice(d){if(d.ciao)tvTurno();if(d.chiusa){S.tv=false;fila()}
  if(d.tasto&&!$('#dlg').open){if(d.tasto==='Space')S.rec?rec():play();if(d.tasto==='KeyR')rec()}}
/** La TV rilegge la canzone quando cambia. */
function tvSegui(){if(S.tvVista!==S.v){S.tvVista=S.v;if(S.tv)call('tv',{vedi:true}).catch(()=>{})}}
