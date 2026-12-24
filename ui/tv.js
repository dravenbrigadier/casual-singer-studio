// Testo e melodia a schermo intero per la TV. Segue la finestra principale e non comanda nulla.
'use strict';
const song=()=>S.v?.song;
const W=T?.window.getCurrentWindow();
let finale=null,carta,ora=-2,votoT,conta,riletto=0;
const stato=s=>{document.body.dataset.stato=s};
const ritmo=()=>performance.now();
async function rileggi(){
  const n=++riletto,v=await call('view').catch(()=>null);if(n!==riletto)return;
  const stessa=v&&S.v&&v.song.id===song().id&&JSON.stringify(v.song.lyrics)===JSON.stringify(song().lyrics);
  const altra=!v||S.v?.song.id!==v.song.id,acc=store.get('accordi',false)&&v?.chords||[],pari=JSON.stringify(acc)===JSON.stringify(S.acc)&&!v?.song.duet===!S.v?.song.duet;S.acc=acc;
  S.v=v;S.sporco=4;if(!v)return stato('attesa');
  $('#titolo').textContent=v.song.title;$('#artista').textContent=v.song.duet?v.song.duet.names.join(' e '):v.song.artist;
  if(!stessa||!pari){const m=suParole(v.song.lyrics,S.acc);$('.righe').classList.toggle('con-accordi',m.size>0);$('#testo').innerHTML=righeTesto(v.song.lyrics,m,!!v.song.duet);ora=-2;if(altra)S.live=[]}
  carta=new Carta($('#note'));[carta.lo,carta.hi]=carta.estremi(v,v.second?[...v.guideNotes,...v.second.notes]:null);
  if(document.body.dataset.stato==='attesa')stato('testo');
}
function centra(){const e=$('#testo').children[ora],b=$('.righe');if(e)requestAnimationFrame(()=>{$('#testo').style.transform=`translateY(${b.clientHeight*.4-e.offsetTop-e.offsetHeight/2}px)`})}
addEventListener('resize',()=>{centra();S.sporco=4});
function disegnaTesto(pos){
  const l=song().lyrics,ol=$('#testo');if(!l.length)return $('#pronti').classList.remove('su');
  let i=l.findIndex(x=>pos<x.end+.15);if(i<0)i=l.length-1;
  if(i!==ora){ora=i;[...ol.children].forEach((e,k)=>{e.classList.toggle('ora',k===i);e.classList.toggle('fatta',k<i);if(k!==i)$$('.p',e).forEach(p=>p.style.setProperty('--f',0))});centra()}
  $$('.p',ol.children[i]).forEach((p,k)=>{const w=l[i].words[k];if(w)p.style.setProperty('--f',Math.min(1,Math.max(0,(pos-w.start)/Math.max(.05,w.end-w.start))).toFixed(3))});
  // Dopo una pausa lunga le luci dicono quando attaccare
  const prima=i?l[i-1].end:-9,manca=l[i].start-pos,su=S.play&&manca>0&&manca<=3&&l[i].start-prima>=3.2;
  $('#pronti').classList.toggle('su',su);if(su)[...$('#pronti').children].forEach((e,k)=>e.classList.toggle('via',manca<=2-k));
}
function disegnaNote(pos){
  const c=carta,v=S.v,d=v.second;c.px=Math.max(14,$('#note').clientHeight/13);c.span=9;c.t0=pos-2.6;c.cima=S.acc?.length?c.px*2.5:0;c.fondo(true);
  const alta=Math.min(34,Math.max(10,(c.h-c.cima)/(c.hi-c.lo)*.95));
  if(!d)v.lines.flat().forEach(n=>{if(c.vede(n))c.barra(n,n.midi,pos>n.end?TINTE.controFatto:TINTE.contro,alta*.38)});
  (d?d.notes:v.guideNotes).forEach(n=>{if(c.vede(n))c.barra(n,n.midi,d?(pos>n.end?TINTE.controFatto:TINTE.contro):pos>n.end?TINTE.melodiaFatta:TINTE.melodia,alta)});
  let punto=null,q=null;const g=c.g,io=tintaMia();
  if(v.song.duet&&v.duo.sung.length)c.linea(v.duo.sung,(v.song.duet.now?TINTE.voce:TINTE.menta)+'aa',4,null,ottava(v.duo.sung,v.melody));
  c.accordi(S.acc,pos);
  g.strokeStyle=io;g.lineWidth=Math.max(4,c.h/42);g.lineCap=g.lineJoin='round';g.beginPath();
  for(const p of S.live){if(p.t<c.t0||p.t>c.t0+c.span)continue;const x=c.x(p.t),y=c.y(p.y);q&&p.t-q.t<.12&&Math.abs(p.y-q.y)<3?g.lineTo(x,y):(g.moveTo(x,y),g.lineTo(x+.1,y));q=p}
  g.stroke();if(q&&pos-q.t<.18)punto=c.y(q.y);
  c.testina(pos,punto,io);
}
/** Il voto a tutto schermo, contando fino al risultato. */
function mostraVoto(t){
  clearTimeout(votoT);clearInterval(conta);const s=t?.score;if(!s)return stato('testo');
  $('#voto').classList.remove('lavora');stato('voto');
  $('#dice').textContent=s.total>=90?'Fantastico!':s.total>=75?'Bravissimo!':s.total>=55?'Bene, si può fare ancora meglio':'La prossima andrà meglio';
  const da=ritmo();conta=setInterval(()=>{const f=Math.min(1,(ritmo()-da)/1400);$('#punti').textContent=Math.round(s.total*(1-Math.pow(1-f,3)));if(f===1)clearInterval(conta)},33);
  // In una serata il voto resta finché non tocca al prossimo
  votoT=setTimeout(()=>{if(finale)mostraFinale(finale);else if(!$('#poi').textContent)stato('testo')},finale?9000:20000);
}
/** La classifica della serata. */
function mostraFinale(l){finale=null;clearTimeout(votoT);$('#finale ol').innerHTML=l.slice(0,7).map((x,i)=>`<li><i>${i+1}</i><span>${esc(x.nome)}</span><strong>${x.media??'–'}</strong></li>`).join('');stato('finale')}
function evento(e,d){
  if(e==='tv'&&d.vedi)rileggi();
  if(e==='tv'&&d.turno){clearTimeout(votoT);finale=null;$('#poi').textContent='';$('#chi').textContent=d.turno.nome;$('#tocca').textContent='Tocca '+aChi(d.turno.nome).split(' ')[0];$('#cosa').textContent=d.turno.titolo;stato('turno')}
  if(e==='tv'&&d.poi)$('#poi').textContent=`Poi tocca ${aChi(d.poi.nome)}, ${d.poi.titolo}`;
  if(e==='tv'&&d.classifica)mostraFinale(d.classifica);
  if(e==='tv'&&d.fine){finale=d.fine;if(document.body.dataset.stato!=='voto')mostraFinale(finale);else{clearTimeout(votoT);votoT=setTimeout(()=>finale&&mostraFinale(finale),9000)}}
  if(e==='tick'){
    const now=ritmo(),mio=S.pos+(S.play?(now-S.at)/1000*(S.vel||1):0);S.vel=d.speed||1;
    if(d.play&&!S.play){S.live=[];if(['voto','turno','finale'].includes(document.body.dataset.stato)){clearTimeout(votoT);finale=null;$('#poi').textContent='';stato('testo')}}
    if(d.laps!==S.giri){S.giri=d.laps;S.live=[]}
    S.play=d.play;S.pos=!d.play||Math.abs(mio-d.pos)>.06?d.pos:mio+(d.pos-mio)*.1;S.at=now;S.sporco=4;
    if(S.rec!==d.rec){S.rec=d.rec;document.body.classList.toggle('canta',d.rec)}
    S.giro=d.loop;
  }
  if(e==='nota'&&d.t!=null&&S.v&&(S.rec||S.giro)){const k=Math.round(d.t/.016),g=S.v.second?.curve[k]||S.v.melody[k]||S.last;let m=d.m;if(g){S.last=g;m+=12*Math.round((g-m)/12)}S.live.push({t:d.t,y:m});if(S.live.length>9000)S.live.splice(0,2000)}
  if(e==='job'&&d.kind==='ripresa'&&document.body.dataset.stato!=='voto'){$('#voto').classList.add('lavora');$('#punti').textContent='E il voto è…';$('#dice').textContent='';stato('voto')}
  if(e==='job-end'){rileggi().then(()=>{if(d.kind==='ripresa')d.ok?mostraVoto(song()?.takes.find(t=>t.id===song().active)):stato(S.v?'testo':'attesa')})}
}
function giro(){
  if(S.v&&carta&&!document.hidden&&(S.play||S.sporco>0)){if(S.sporco>0)S.sporco--;const pos=S.pos+(S.play?(ritmo()-S.at)/1000*(S.vel||1):0);disegnaTesto(pos);disegnaNote(pos)}
  requestAnimationFrame(giro);
}
let mT;addEventListener('mousemove',()=>{document.body.classList.add('mouse');clearTimeout(mT);mT=setTimeout(()=>document.body.classList.remove('mouse'),1800)});
addEventListener('keydown',e=>{if(e.key==='Escape')W?W.close():window.close();if(['Space','KeyR'].includes(e.code)&&!e.repeat){e.preventDefault();call('tv',{tasto:e.code}).catch(()=>{})}});
addEventListener('dblclick',async()=>{if(W)W.setFullscreen(!await W.isFullscreen())});
addEventListener('contextmenu',e=>e.preventDefault());
(async()=>{await Api.listen(evento);await Promise.all([['500','Testo'],['700','Insegna'],['800','Insegna']].map(([w,f])=>document.fonts.load(`${w} 14px ${f}`))).catch(()=>{});await rileggi();call('tv',{ciao:true}).catch(()=>{});requestAnimationFrame(giro)})();
