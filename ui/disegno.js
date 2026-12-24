// Quello che si disegna: le note, l'onda del brano e il palco del mix.
'use strict';
const TINTE={riga:'#3b1826',ottava:'#54283a',nome:'#c492a0',melodia:'#b98fd6',melodiaFatta:'#6d4a86',contro:'#7d8fd0',controFatto:'#454d7c',voce:'#ffc65c',menta:'#5ee3ba',testina:'#fff3e8',onda:'#6d3448'};
function tela(c){const r=c.getBoundingClientRect(),k=devicePixelRatio||1,w=Math.round(r.width*k),h=Math.round(r.height*k);if(c.width!==w||c.height!==h){c.width=w;c.height=h}const g=c.getContext('2d');g.setTransform(k,0,0,k,0,0);return[g,r.width,r.height]}

/** Di quanto spostare una voce, a ottave intere, per vederla sopra la linea che segue. */
function ottava(v,rif){
  if(v.su==null){const d=[];for(let i=0;i<v.length;i+=4)if(v[i]&&rif[i])d.push(Math.round((rif[i]-v[i])/12));d.sort((a,b)=>a-b);v.su=12*(d[d.length>>1]||0)}
  return v.su;
}
const accordo=c=>NOTE[c.root]+c.kind;
/** Quale accordo va scritto sopra quale parola: chiave "riga,parola". */
function suParole(l,ac){
  const m=new Map();if(!ac.length)return m;
  for(const c of ac){let i=l.findIndex(x=>c.start<x.end-.05);if(i<0)continue;
    // L'accordo già in corso all'inizio di una riga si scrive sulla prima parola
    if(c.start<l[i].start&&c.end<l[i].start+.15)continue;
    const w=l[i].words;let k=w.findIndex((x,j)=>c.start<(w[j+1]?.start??x.end)-.08);if(k<0)k=w.length-1;const q=i+','+k,n=accordo(c);
    if(!m.has(q))m.set(q,n);else if(!m.get(q).split(' ').includes(n))m.set(q,m.get(q)+' '+n)}
  l.forEach((x,i)=>{const q=i+',0';if(!m.has(q)){const c=ac.find(c=>c.start<=x.start&&c.end>x.start+.15);if(c)m.set(q,accordo(c))}});
  return m;
}
/** Le righe del testo. In un duetto ogni riga ha il colore di chi la canta. */
const righeTesto=(l,ac,duetto)=>l.map((x,i)=>`<li data-l="${i}" ${duetto?`class="w${x.who||0}"`:''}>${x.words.map((w,k)=>{const a=ac.get(i+','+k);return`<span class="p" ${a?`data-a="${esc(a)}"`:''} ${duetto&&x.who===2?`style="--canta:color-mix(in srgb,var(--menta) ${Math.round(100*k/Math.max(1,x.words.length-1))}%,var(--oro))"`:''}>${esc(w.text)}</span>`}).join(' ')}</li>`).join('');
/** Le note che toccano a chi sta cantando. */
const mia=n=>{const s=S.v.song,d=s.duet;if(!d||!s.lyrics.length)return true;const t=(n.start+n.end)/2,l=s.lyrics.find(l=>t<l.end+.4)||s.lyrics[s.lyrics.length-1];return(l.who||0)===2||(l.who||0)===d.now};
const tintaMia=()=>S.v.song.duet?.now?TINTE.menta:TINTE.voce;
/** Le note nel tempo: melodia, controcanto, voce. */
class Carta{
  constructor(c){this.c=c;this.t0=0;this.span=9;this.drag=null;this.px=14;this.cima=0}
  estremi(v,note){
    const m=[];(note||v.guideNotes).forEach(n=>m.push(n.to??n.midi));if(!m.length)v.voice?.notes.forEach(n=>m.push(n.midi,n.to));
    if(!m.length)return[48,72];m.sort((a,b)=>a-b);const a=m[Math.floor(m.length*.02)],b=m[Math.ceil(m.length*.98)-1];const c=(a+b)/2,h=Math.max(6.5,(b-a)/2+2.5);return[c-h,c+h];
  }
  x(t){return this.L+(t-this.t0)/this.span*(this.w-this.L)}
  y(m){return this.h-(m-this.lo)/(this.hi-this.lo)*(this.h-this.cima)}
  t(x){return this.t0+(x-this.L)/(this.w-this.L)*this.span}
  m(y){return this.lo+(this.h-y)/(this.h-this.cima)*(this.hi-this.lo)}
  /** `naturali`: solo le righe dei tasti bianchi, senza la griglia del tempo. */
  fondo(naturali){
    const[g,w,h]=tela(this.c);this.g=g;this.w=w;this.h=h;this.L=this.px*4.15;g.clearRect(0,0,w,h);
    const nere=[1,3,6,8,10],alta=(this.h-this.cima)/(this.hi-this.lo);
    for(let m=Math.ceil(this.lo);m<=this.hi;m++){const y=this.y(m),k=((m%12)+12)%12;if(nere.includes(k)&&(naturali||alta<14))continue;
      g.strokeStyle=k===0?TINTE.ottava:TINTE.riga;g.lineWidth=1;g.beginPath();g.moveTo(this.L,y);g.lineTo(w,y);g.stroke();
      if(!nere.includes(k)&&(alta>=this.px*1.2||(alta>this.px*.85&&![4,11].includes(k))||[0,7].includes(k))&&y>9&&y<h-9){g.fillStyle=TINTE.nome;g.font=`400 ${this.px}px Testo`;g.textAlign='right';g.textBaseline='middle';g.fillText(nome(m),this.L-this.px,y)}}
    if(!naturali){const st=this.span>40?10:this.span>16?5:1;for(let t=Math.ceil(this.t0/st)*st;t<this.t0+this.span;t+=st){const x=this.x(t);g.strokeStyle=TINTE.riga;g.beginPath();g.moveTo(x,0);g.lineTo(x,h);g.stroke()}}
    g.save();g.beginPath();g.rect(this.L,0,w-this.L,h);g.clip();
  }
  /** Mette in luce un tratto del brano. */
  tratto(a,b){const g=this.g,x=this.x(a),y=this.x(b);g.fillStyle='#fff3e80f';g.fillRect(x,0,y-x,this.h)}
  linea(c,col,l,dash,su=0){
    const g=this.g,a=Math.max(0,Math.floor(this.t0/.016)),b=Math.min(c.length,Math.ceil((this.t0+this.span)/.016));g.strokeStyle=col;g.lineWidth=l;g.lineJoin=g.lineCap='round';g.setLineDash(dash||[]);g.beginPath();let on=false,p=0;
    for(let i=a;i<b;i++){const m=c[i];if(!m||(on&&Math.abs(m-p)>4)){on=false;if(!m)continue}const x=this.x(i*.016),y=this.y(m+su);on?g.lineTo(x,y):g.moveTo(x,y);on=true;p=m}
    g.stroke();g.setLineDash([]);
  }
  /** Una nota. `alta`: spessore in pixel. */
  barra(n,m,col,alta,bordo){const g=this.g,x=this.x(n.start),w=Math.max(4,this.x(n.end)-x-3),y=this.y(m)-alta/2;g.beginPath();g.roundRect(x,y,w,alta,Math.min(alta/2,w/2));g.fillStyle=col;g.fill();if(bordo){g.strokeStyle=bordo;g.lineWidth=2;g.stroke()}return[x,y,w,alta]}
  vede(n){return n.end>this.t0&&n.start<this.t0+this.span}
  /** I nomi degli accordi in alto, dove cambiano. Quello che suona adesso è acceso. */
  accordi(l,pos){if(!l.length)return;const g=this.g,k=this.px*1.45,h=k*1.7;g.fillStyle='#1c0811c0';g.fillRect(this.L,0,this.w-this.L,h);g.font=`700 ${k}px Insegna`;g.textAlign='left';g.textBaseline='middle';
    l.forEach((c,i)=>{if(!this.vede(c))return;const x=Math.max(this.x(c.start),this.L),n=accordo(c),w=g.measureText(n).width,fine=Math.min(this.x(c.end),l[i+1]?this.x(l[i+1].start):1e9);if(x+w+6>fine&&x<=this.L)return;g.fillStyle=pos>=c.start&&pos<c.end?TINTE.testina:TINTE.nome;g.fillText(n,x+6,h/2);if(this.x(c.start)>this.L){g.fillStyle=TINTE.ottava;g.fillRect(x,4,1,h-8)}})}
  testina(pos,y,tinta){const g=this.g,x=this.x(pos);g.restore();if(x<this.L)return;g.fillStyle=TINTE.testina;g.fillRect(x-1,0,2,this.h);
    if(y!=null){g.fillStyle=tinta||TINTE.voce;g.strokeStyle='#1c0811';g.lineWidth=3;g.beginPath();g.arc(x,Math.min(this.h-8,Math.max(8,y)),9,0,7);g.fill();g.stroke()}}
}

/** Il brano intero: la parte già ascoltata è accesa. `win`: il tratto che si vede nella pagina Intonazione. */
function onda(c,peaks,dur,pos,win,tratti){
  const[g,w,h]=tela(c);g.clearRect(0,0,w,h);if(!peaks?.length||!dur)return;
  const n=Math.floor(w/6),k=peaks.length/n;peaks.max??=Math.max(8,...peaks.map(p=>Math.max(-p[0],p[1])));
  if(win){g.fillStyle='#fff3e81c';g.beginPath();g.roundRect(win[0]/dur*w,0,Math.max(6,(win[1]-win[0])/dur*w),h,8);g.fill()}
  const qui=pos/dur*n;
  for(let i=0;i<n;i++){let v=0;for(let j=Math.floor(i*k);j<Math.max(i*k+1,Math.floor((i+1)*k));j++){const p=peaks[j];if(p)v=Math.max(v,-p[0],p[1])}
    const a=Math.max(3,v/peaks.max*(h-6));g.fillStyle=i<qui?TINTE.voce:TINTE.onda;g.beginPath();g.roundRect(i*6,(h-a)/2,4,a,2);g.fill()}
  // Dove il controcanto c'è già
  tratti?.forEach(([a,b])=>{g.fillStyle=TINTE.contro;g.beginPath();g.roundRect(a/dur*w,h-4,Math.max(4,(b-a)/dur*w),4,2);g.fill()});
}

/** Il palco del mix. Ognuno ha il suo posto: in avanti si sente più forte, indietro più piano. */
const Palco={
  // Dalla distanza al volume e ritorno. Base e voce in decibel, cori da 0 a 1
  y:(p,v)=>p.coro?284+(v-.5)*130:p.casa+(v>0?v*7:Math.max(-66,v*3.2)),
  v:(p,y)=>{if(p.coro)return Math.min(1,Math.max(0,(y-284)/130+.5));const d=y-p.casa,v=d>0?d/7:d/3.2;return v<=-20?-60:Math.min(6,Math.abs(v)<.5?0:Math.round(v*2)/2)},
  r:(p,v)=>p.coro?15+v*30:(p.id==='voce'?50:p.duo!=null?44:46)*Math.min(1.14,Math.max(.4,1+v/44)),
  dice:(p,v)=>p.coro?`${Math.round(v*100)}%${Math.abs(p.pan)<.03?'':p.pan<0?', sinistra':', destra'}`:v<=-40?'muto':v===0?'0 dB':(v>0?'+':'−')+Math.abs(v).toFixed(1).replace('.',',')+' dB',
  gente(s){return[{id:'base',nome:'Base',casa:132,v:s.mix.base_db,c:'#b98fd6'},...s.choirs.map((c,i)=>({id:'c'+i,i,coro:true,nome:CORI[c.kind].join(' '),v:c.gain,pan:c.pan,on:c.on,c:c.kind.startsWith('midi')?'#7d8fd0':c.kind==='tua'?'#f0b27a':'#d58a9c'})).filter(c=>c.on),...(s.duet?s.duet.names.map((n,i)=>({id:'duo'+i,duo:i,nome:n,casa:392,v:s.duet.db[i],pan:s.duet.pan[i],c:i?TINTE.menta:TINTE.voce})):[{id:'voce',nome:'Tu',casa:392,v:s.mix.voice_db,c:TINTE.voce}])]},
  html(s){
    return `<svg viewBox="0 0 850 520" role="group" aria-label="Il palco"><path d="M70 474Q425 560 780 474L690 74Q425 26 160 74Z" fill="#371524"/><path d="M104 326Q425 388 746 326M134 192Q425 240 716 192" fill="none" stroke="#5a2a3d" stroke-width="1.5"/><path d="M425 46V506" stroke="#5a2a3d" stroke-width="1.5" stroke-dasharray="3 8"/>
    ${this.gente(s).map(p=>`<g class="v ${p.id==='voce'?'tu':''}" data-v="${p.id}" tabindex="0" role="slider" aria-label="Volume di ${esc(p.nome)}"><circle class="a"/><circle class="b" fill="${p.c}"/><text>${esc(p.nome)}</text><text class="d"></text></g>`).join('')}</svg>`;
  },
  // I posti vicini al centro sono i più affollati: lì un passo a lato conta di più
  x:p=>p.pan!=null?425+Math.sign(p.pan)*Math.abs(p.pan)**.7*290:425,
  pan:x=>{const k=(x-425)/290;return Math.max(-1,Math.min(1,Math.sign(k)*Math.abs(k)**(1/.7)))},
  posa(g,p){
    const x=this.x(p),y=this.y(p,p.v),r=this.r(p,p.v),[a,b]=$$('circle',g),[n,d]=$$('text',g);
    for(const[c,q]of[[a,r+9],[b,r]]){c.setAttribute('cx',x);c.setAttribute('cy',y);c.setAttribute('r',q)}
    n.setAttribute('x',x);d.setAttribute('x',x);d.textContent=this.dice(p,p.v);
    g.setAttribute('aria-valuetext',this.dice(p,p.v));g.setAttribute('aria-valuenow',Math.round(p.coro?p.v*100:p.v));
  },
  /** Il nome va sotto, o sopra se sotto c'è già qualcuno. */
  nomi(svg,gente){
    const messi=[],tondi=gente.map(p=>({p,x:this.x(p),y:this.y(p,p.v),r:this.r(p,p.v)}));
    for(const t of[...tondi].sort((a,b)=>!!a.p.coro-!!b.p.coro||b.r-a.r)){
      const g=$(`[data-v="${t.p.id}"]`,svg),[n,d]=$$('text',g),w=t.p.nome.length*4.3+4,sotto=t.y+t.r+(t.p.coro?6:15),sopra=t.y-t.r-44;
      const urta=y=>messi.reduce((a,m)=>a+(Math.abs(m.x-t.x)<m.w+w&&Math.abs(m.y-y)<38?1:0),0)+tondi.reduce((a,q)=>{if(q===t)return a;const dx=Math.max(0,Math.abs(q.x-t.x)-w),dy=Math.max(y-q.y,q.y-y-36,0);return a+(Math.hypot(dx,dy)<q.r+(q.p.id==='voce'?10:2)?1:0)},0);
      const y=!t.p.coro||urta(sotto)<=urta(sopra)?sotto:sopra;messi.push({x:t.x,y,w});n.setAttribute('y',y+14);d.setAttribute('y',y+33);
    }
  },
  /** `cambia(p,fine)` riceve chi si è mosso. */
  lega(r,s,cambia){
    const svg=$('svg',r),gente=this.gente(s),qui=e=>{const q=new DOMPoint(e.clientX,e.clientY).matrixTransform(svg.getScreenCTM().inverse());return[q.x,q.y]};
    $$('.v',svg).forEach(g=>{const p=gente.find(p=>p.id===g.dataset.v);this.posa(g,p);const posa=()=>{this.posa(g,p);this.nomi(svg,gente)};
      g.onpointerdown=e=>{g.setPointerCapture(e.pointerId);const[x0,y0]=qui(e),dx=this.x(p)-x0,dy=this.y(p,p.v)-y0;let mosso=false;
        const va=(e,fine)=>{const[x,y]=qui(e);if(!mosso&&Math.hypot(x-x0,y-y0)<3)return;mosso=true;p.v=this.v(p,y+dy);if(p.pan!=null){p.pan=this.pan(x+dx);if(Math.abs(p.pan)<.03)p.pan=0}posa();cambia(p,fine)};
        g.onpointermove=e=>va(e);g.onpointerup=g.onpointercancel=e=>{g.onpointermove=g.onpointerup=null;va(e,true)}};
      g.ondblclick=()=>{p.v=p.coro?.5:0;posa();cambia(p,true)};
      g.onkeydown=e=>{const k=e.key;if(k==='ArrowUp'||k==='ArrowDown'){const s=k==='ArrowUp'?1:-1;p.v=p.coro?Math.min(1,Math.max(0,p.v+s*.05)):p.v<=-40&&s>0?-20:Math.min(6,p.v+s)<-20?-60:Math.min(6,p.v+s)}
        else if(p.pan!=null&&(k==='ArrowLeft'||k==='ArrowRight'))p.pan=Math.min(1,Math.max(-1,p.pan+(k==='ArrowLeft'?-.1:.1)));else return;e.preventDefault();e.stopPropagation();posa();cambia(p,true)};
    });
    this.nomi(svg,gente);
  }
};
