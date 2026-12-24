// I progressi: i voti nel tempo, le note che riescono e quelle che scappano.
'use strict';
LIBERE.push('progressi');
S.diario=null;
AZ.progressi=async()=>{const d=await prova(()=>call('progress'));if(!d)return;S.diario=d;vai('progressi')};
const io=n=>n||'Tu';
const media=l=>l.reduce((a,b)=>a+b,0)/l.length;
const giorno=t=>new Date(t*1000).toLocaleDateString('it-IT',{day:'numeric',month:'long',year:'numeric'});
/** Somma le note di più riprese: secondi, quanto erano intonate, tendenza. */
function sommaNote(l){
  const m=new Map();
  for(const e of l)for(const h of e.score.notes||[]){const x=m.get(h.midi)||{midi:h.midi,secs:0,good:0,cents:0};x.secs+=h.secs;x.good+=h.good*h.secs;x.cents+=h.cents*h.secs;m.set(h.midi,x)}
  return[...m.values()].map(x=>({...x,good:x.good/x.secs,cents:x.cents/x.secs})).sort((a,b)=>a.midi-b.midi);
}
/** I voti in ordine di tempo: un punto per ripresa e la media mobile. */
function graficoVoti(l){
  const W=900,H=250,L=38,R=16,A=14,B=28,n=l.length,x=i=>n===1?(L+W-R)/2:L+(W-L-R)*i/(n-1),v=l.map(e=>e.score.total),lo=Math.max(0,Math.floor((Math.min(...v)-8)/20)*20),y=p=>A+(H-A-B)*(1-(p-lo)/(100-lo));
  const m=v.map((_,i)=>media(v.slice(Math.max(0,i-4),i+1))),tacche=[];for(let k=lo;k<=100;k+=lo>=60?10:20)tacche.push(k);
  const r=n>90?2.5:n>40?3.5:5;
  // Il giorno si scrive solo quando cambia, e mai troppo fitto
  let ultimo=-99;const date=l.map((e,i)=>{const d=new Date(e.when*1000).toLocaleDateString('it-IT',{day:'numeric',month:'short'}),p=i&&new Date(l[i-1].when*1000).toLocaleDateString('it-IT',{day:'numeric',month:'short'});if(d===p||x(i)-ultimo<74)return'';ultimo=x(i);return`<text x="${x(i)}" y="${H-6}" text-anchor="${!i&&n>1?'start':i===n-1&&n>1?'end':'middle'}">${d}</text>`}).join('');
  return `<svg class="voti-t" viewBox="0 0 ${W} ${H}" role="img" aria-label="I tuoi voti nel tempo, dal primo all'ultimo">
    ${tacche.map(k=>`<path d="M${L} ${y(k)}H${W-R}"/><text x="${L-10}" y="${y(k)+5}" text-anchor="end">${k}</text>`).join('')}${date}
    ${n>2?`<polyline points="${m.map((p,i)=>`${x(i).toFixed(1)},${y(p).toFixed(1)}`).join(' ')}"/>`:''}
    ${v.map((p,i)=>`<g data-p="${i}"><circle cx="${x(i)}" cy="${y(p)}" r="${r}"/><rect x="${x(i)-Math.max(5,(W-L-R)/n/2)}" y="${A}" width="${Math.max(10,(W-L-R)/n)}" height="${H-A-B}"/></g>`).join('')}</svg>`;
}
/** La tastiera: ogni nota cantata è una colonna alta quanto è intonata. */
function graficoNote(note){
  const a=Math.min(...note.map(n=>n.midi)),b=Math.max(...note.map(n=>n.midi)),t=[];for(let m=a;m<=b;m++)t.push(m);
  const W=900,H=230,k=Math.min(56,W/t.length),x0=(W-k*t.length)/2,A=24,B=54,h=H-A-B,di=new Map(note.map(n=>[n.midi,n]));
  return `<svg class="tasti" viewBox="0 0 ${W} ${H}" role="img" aria-label="Quanto sei intonato su ogni nota"><path d="M${x0} ${A+h+.5}H${W-x0}"/>
    ${t.map((m,i)=>{const n=di.get(m),nero=[1,3,6,8,10].includes(m%12),x=x0+i*k,poco=n&&n.secs<1.5,q=n?Math.max(4,n.good*h):0;
      return `<g data-n="${m}">${n?`<rect class="col ${poco?'poco':''}" x="${x+2}" y="${A+h-q}" width="${k-4}" height="${q}" rx="4"/>${n.good<.7&&!poco||t.length<13?`<text class="v" x="${x+k/2}" y="${A+h-q-7}">${Math.round(n.good*100)}%</text>`:''}`:''}
        <rect class="tasto-p ${nero?'nero':''}" x="${x+1}" y="${A+h+6}" width="${k-2}" height="${nero?20:28}" rx="3"/>${m%12===0||i===0||i===t.length-1||k>=38&&!nero?`<text x="${x+k/2}" y="${H-3}">${nome(m)}</text>`:''}<rect class="presa" x="${x}" y="0" width="${k}" height="${H}"/></g>`}).join('')}</svg>`;
}
P.progressi={
  html(){
    const D=S.diario||{list:[],old:0},chi=[...new Set(D.list.map(e=>e.singer))];if(!chi.includes(S.chi))S.chi=chi.includes('')?'':chi.sort((a,b)=>D.list.filter(e=>e.singer===b).length-D.list.filter(e=>e.singer===a).length)[0]??'';
    const l=this.l=D.list.filter(e=>e.singer===S.chi),testa=`<div class="cima"><h1>${S.chi?'I progressi':'I tuoi progressi'}</h1>${chi.length>1?`<select data-chi aria-label="Di chi">${chi.map(c=>`<option value="${esc(c)}" ${c===S.chi?'selected':''}>${esc(io(c))}</option>`).join('')}</select>`:''}</div>`;
    if(!l.length)return `<div class="pagina scorre"><div class="progressi">${testa}<div class="vuoto"><h2>Ancora nessun voto</h2><p>Canta una canzone con la voce originale o un karaoke MIDI con la melodia: ogni ripresa lascia qui il suo voto, e col tempo si vede come cresci.</p><button class="tasto primo" data-go="canzoni">Vai alla scaletta</button></div></div></div>`;
    const v=l.map(e=>e.score.total),n=v.length,ora=Math.round(media(v.slice(-5))),prima=Math.round(media(v.slice(0,5))),d=ora-prima;
    const note=this.note=sommaNote(l),dure=note.filter(x=>x.secs>=1.5&&x.good<.75).sort((a,b)=>a.good-b.good).slice(0,3),buone=note.filter(x=>x.secs>=1.5&&x.good>=.5);
    const canz=new Map();for(const e of l){const c=canz.get(e.song)||{t:e.title,v:[],q:0};c.v.push(e.score.total);c.q=e.when;c.t=e.title;canz.set(e.song,c)}
    const righe=[...canz.values()].sort((a,b)=>b.q-a.q);
    return `<div class="pagina scorre"><div class="progressi">${testa}
      <p class="intro">${n<6?`${n===1?'Una ripresa':n+' riprese'} finora, media ${Math.round(media(v))}. Con qualche ripresa in più si vedrà come cresci.`:`Nelle ultime 5 riprese la media è ${ora}: ${d>2?`${d} punti in più`:d<-2?`${-d} punti in meno`:'come'} ${Math.abs(d)>2?'delle':'nelle'} prime 5. Il voto più alto è ${Math.max(...v)}.`}</p>
      <section><h2>I voti</h2><div class="telaio">${graficoVoti(l)}<div class="cartellino" hidden></div></div>${n>2?'<p class="nota">Ogni punto è una ripresa. La linea è la media delle ultime cinque.</p>':''}</section>
      ${note.length?`<section><h2>Nota per nota</h2><div class="telaio">${graficoNote(note)}<div class="cartellino" hidden></div></div>
        <p class="nota">Più la colonna è alta, più sei intonato su quella nota. Le colonne scure sono note cantate troppo poco per giudicarle.</p>
        <p>${dure.length?`Le note più difficili: ${dure.map(x=>`<b>${nome(x.midi)}</b>, giusta il ${Math.round(x.good*100)}% del tempo${Math.abs(x.cents)>=12?x.cents<0?' e un po\' calante':' e un po\' crescente':''}`).join('; ')}.`:'Nessuna nota ti mette davvero in difficoltà.'}${buone.length>1?` Canti intonato da <b>${nome(buone[0].midi)}</b> a <b>${nome(buone[buone.length-1].midi)}</b>.`:''}</p></section>`:''}
      ${D.old?`<div class="pannello riga"><span style="flex:1">${D.old===1?'Una ripresa fatta':D.old+' riprese fatte'} prima di questa versione ${D.old===1?'non ha':'non hanno'} il dettaglio delle note.</span><button class="tasto" data-act="impara">Riascoltale</button></div>`:''}
      <section><h2>Canzone per canzone</h2><table><thead><tr><th>Canzone</th><th>Riprese</th><th>Prima</th><th>Ultima</th><th>Migliore</th></tr></thead><tbody>${righe.map(c=>`<tr><td>${esc(c.t)}</td><td>${c.v.length}</td><td>${c.v[0]}</td><td>${c.v[c.v.length-1]}</td><td><b>${Math.max(...c.v)}</b></td></tr>`).join('')}</tbody></table></section>
      <button class="link via" data-act="dimentica">Ricomincia da zero</button></div></div>`;
  },
  lega(r){
    r.onchange=e=>{if('chi'in e.target.dataset){S.chi=e.target.value;disegna()}};
    // Il cartellino segue il punto o la nota sotto il mouse
    $$('.telaio',r).forEach(t=>{const c=$('.cartellino',t);
      t.onpointermove=e=>{const p=e.target.closest('g[data-p]'),n=e.target.closest('g[data-n]');$$('.su',t).forEach(x=>x.classList.remove('su'));
        let h='';if(p){const x=this.l[p.dataset.p];h=`<b>${x.score.total}</b> ${esc(x.title)}<br><span>${giorno(x.when)}</span>`}
        if(n){const x=this.note.find(q=>q.midi==n.dataset.n);h=x?`<b>${nome(x.midi)}</b> giusta il ${Math.round(x.good*100)}%<br><span>${x.secs<10?x.secs.toFixed(1).replace('.',','):Math.round(x.secs)} secondi cantati${Math.abs(x.cents)>=5?`, ${Math.round(Math.abs(x.cents))} centesimi ${x.cents<0?'sotto':'sopra'}`:''}</span>`:''}
        c.hidden=!h;if(!h)return;(p||n).classList.add('su');c.innerHTML=h;const q=t.getBoundingClientRect(),x=e.clientX-q.left;c.style.left=Math.min(q.width-c.offsetWidth,Math.max(0,x-c.offsetWidth/2))+'px';c.style.top=Math.max(-8,e.clientY-q.top-c.offsetHeight-16)+'px'};
      t.onpointerleave=()=>{c.hidden=true;$$('.su',t).forEach(x=>x.classList.remove('su'))}});
  }
};
AZ.impara=()=>prova(()=>call('progress_learn'));
AZ.dimentica=async()=>{if(await chiedi('Ricominciare da zero?','Il diario dei progressi si svuota per tutti i cantanti e riparte da adesso. Le riprese e i loro voti restano nelle canzoni.','Svuota il diario',true))prova(async()=>{S.diario=await call('progress_clear');disegna()})};
