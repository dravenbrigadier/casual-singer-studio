// Accordi, parti della canzone, duetto e stili della voce.
'use strict';

// ───────────────────────── Accordi ─────────────────────────
const accordi=()=>store.get('accordi',false)&&S.v?.chords||[];
AZ.accordi=async()=>{
  const v=!store.get('accordi',false);store.set('accordi',v);
  if(v&&!S.v.chords){if(S.job){store.set('accordi',false);return errore('Un momento: c\'è un lavoro in corso.')}await prova(()=>call('chords'))}
  disegna();if(S.tv)call('tv',{vedi:true}).catch(()=>{});
};
AZ.correggi=async()=>{
  const tipi=[['','maggiore'],['m','minore'],['7','settima'],['m7','minore settima'],['maj7','settima maggiore'],['sus4','quarta sospesa'],['dim','diminuito']];
  const righe=()=>S.v.chords.map((c,i)=>`<div data-i="${i}"><button type="button" class="t" title="Ascolta da qui">${mmss(c.start)}</button><select data-r aria-label="Nota">${NOTE.map((n,k)=>`<option value="${k}" ${k===c.root?'selected':''}>${n}</option>`).join('')}</select><select data-k aria-label="Tipo">${tipi.map(([v,n])=>`<option value="${v}" ${v===c.kind?'selected':''}>${n}</option>`).join('')}</select><button type="button" class="link" data-via>Togli</button></div>`).join('')||'<p class="nota">Non ho trovato accordi in questa canzone.</p>';
  await finestra(`<h2>Correggi gli accordi</h2><p class="nota">Il programma li ricava ascoltando la base${song().midi?' e leggendo le note del MIDI':''}: negli arrangiamenti pieni qualcuno può essere sbagliato. Clicca il tempo per ascoltare quel punto.</p><div class="testi accordi">${righe()}</div>`,{ok:'',no:'Chiudi',dopo:d=>{
    const l=$('.testi',d),fai=o=>prova(async()=>{const y=l.scrollTop;S.v=await call('chord_set',o);l.innerHTML=righe();l.scrollTop=y});
    l.onchange=e=>{const r=e.target.closest('[data-i]');fai({i:+r.dataset.i,root:+$('[data-r]',r).value,kind:$('[data-k]',r).value})};
    l.onclick=e=>{const r=e.target.closest('[data-i]');if(!r)return;if(e.target.className==='t'){cerca(Math.max(0,S.v.chords[r.dataset.i].start-.3));if(!S.play)play()}if('via'in e.target.dataset)fai({i:+r.dataset.i})};
  }});
  disegna();if(S.tv)call('tv',{vedi:true}).catch(()=>{});
};

// ───────────────────────── Chi canta cosa ─────────────────────────
const duo=()=>song()?.duet;
/** Le strofe: righe vicine nel tempo, senza mescolare strofa e ritornello. */
function strofe(){
  const l=song().lyrics,r=S.v.refrain,out=[];
  l.forEach((x,i)=>{if(!i||x.start-l[i-1].end>2.4||r[i]!==r[i-1])out.push({da:i,a:i,rit:r[i]});else out[out.length-1].a=i});return out;
}
/** Tre modi per dividere la canzone senza toccare le righe una per una. */
const DIVIDI={
  strofa:()=>{const w=[];let k=0;const s=strofe(),r=s.some(x=>x.rit)&&s.some(x=>!x.rit);
    // Senza stacchi riconoscibili si va a coppie di righe
    if(s.length<3)return song().lyrics.map((_,i)=>(i>>1)%2);
    s.forEach(x=>{const chi=r&&x.rit?2:k++%2;for(let i=x.da;i<=x.a;i++)w[i]=chi});return w},
  riga:()=>{let k=0;return song().lyrics.map((_,i)=>S.v.refrain[i]?2:k++%2)},
  insieme:()=>song().lyrics.map(()=>2)
};
async function parti(){
  const s=song(),d=duo();
  if(!s.lyrics.length)return errore('Per il duetto serve il testo: aggiungilo, poi si divide riga per riga.');
  let w=d?s.lyrics.map(l=>l.who||0):DIVIDI.strofa();
  const nomi=d?.names||[ripresa()?.singer||store.get('firma','')||S.party.names[0]||'',store.get('compagno','')],n=()=>$$('#dlg [data-nome]').map((x,i)=>x.value.trim()||['Primo','Secondo'][i]);
  const righe=()=>s.lyrics.map((l,i)=>`<div data-i="${i}" data-w="${w[i]}"><span>${esc(l.words.map(x=>x.text).join(' '))}</span><div class="scelta stretto" role="group">${[...n(),'Insieme'].map((x,k)=>`<button type="button" data-k="${k}" aria-pressed="${w[i]===k}">${esc(x)}</button>`).join('')}</div></div>`).join('');
  let via=false;
  const r=await finestra(`<h2>${d?'Chi canta cosa':'Duetto'}</h2>${d?'':'<p>Ognuno registra la sua parte quando vuole, ascoltando in cuffia l\'altro. Alla fine il programma le mette insieme e dà un voto a testa.</p>'}
    <div class="nomi"><label class="c w0">Il primo<input type="text" name="a" data-nome maxlength="24" required value="${esc(nomi[0])}" placeholder="Nome" list="nomi-d"></label><label class="c w1">Il secondo<input type="text" name="b" data-nome maxlength="24" required value="${esc(nomi[1])}" placeholder="Nome" list="nomi-d"></label><datalist id="nomi-d">${S.party.names.map(x=>`<option value="${esc(x)}">`).join('')}</datalist></div>
    <div class="riga"><span>Dividi</span><button type="button" class="tasto piccolo" data-d="strofa">Una strofa a testa</button><button type="button" class="tasto piccolo" data-d="riga">Una riga a testa</button><button type="button" class="tasto piccolo" data-d="insieme">Tutto insieme</button></div>
    <div class="testi parti"></div>${d?'<button type="button" class="link via" data-via style="align-self:start">Torna a cantare da solo</button>':''}`,{ok:d?'Fatto':'Comincia il duetto',largo:true,dopo:q=>{
      const l=$('.parti',q),su=()=>{const y=l.scrollTop;l.innerHTML=righe();l.scrollTop=y};su();
      $$('[data-nome]',q).forEach(x=>x.oninput=su);
      $$('[data-d]',q).forEach(b=>b.onclick=()=>{w=DIVIDI[b.dataset.d]();su()});
      l.onclick=e=>{const b=e.target.closest('[data-k]');if(b){w[+b.closest('[data-i]').dataset.i]=+b.dataset.k;su()}};
      const x=$('[data-via]',q);if(x)x.onclick=()=>{via=true;q.close()}}});
  if(via){if(!await chiedi('Togliere il duetto?','Tutte e due le voci restano tra le riprese, ma se ne ascolta una alla volta.','Togli il duetto'))return;return prova(async()=>{S.v=await call('duet',{});disegna();await call('duet_vote')})}
  if(!r)return;
  store.set('compagno',r.b.trim());if(!d)store.set('firma',r.a.trim());
  await prova(async()=>{await call('duet',{names:[r.a.trim(),r.b.trim()]});S.v=await call('parts',{who:w});S.live=[];disegna();if(song().takes.length)await call('duet_vote')});
}
AZ.duetto=()=>S.rec?0:S.job?errore('Un momento: sto ancora lavorando la ripresa.'):parti();
const cantaOra=p=>prova(async()=>{if(S.rec||S.job&&!MUTI.includes(S.job.kind))return;await libera();S.live=[];duo().now=p;await call('duet_now',{part:p})});
P.filaDuetto=()=>{
  const d=duo(),x=d.takes,manca=x[1-d.now]===0&&x[d.now]!==0;
  if(S.rec)return `<strong class="w${d.now}">Canta ${esc(d.names[d.now])}</strong>`;
  return `<div class="scelta stretto chi" role="group" aria-label="Chi canta">${d.names.map((n,i)=>`<button data-duo="${i}" class="w${i}" aria-pressed="${d.now===i}">${esc(n)}</button>`).join('')}</div>${manca?`<button class="tasto piccolo oro" data-duo="${1-d.now}">Ora tocca ${esc(aChi(d.names[1-d.now]))}</button>`:''}<button class="tasto piccolo" data-act="duetto">Chi canta cosa</button>`;
};
document.addEventListener('click',e=>{const b=e.target.closest('[data-duo]');if(b&&+b.dataset.duo!==duo()?.now)cantaOra(+b.dataset.duo)});
/** I due voti, uno sotto l'altro. */
P.votoDuo=()=>{const d=duo(),v=d.takes.map(id=>song().takes.find(t=>t.id===id)?.score?.total);return v.some(x=>x!=null)?`<div class="voti-duo">${d.names.map((n,i)=>`<div class="w${i}"><b>${v[i]??'–'}</b><span>${esc(n)}</span></div>`).join('')}</div>`:''};

// ───────────────────────── Stili della voce ─────────────────────────
const CHIAVI=['reverb','space','echo','warm','wide','push','thin'];
const STILI_VOCE={
  naturale:['Naturale',.3,'piastra',.1,.25,0,0,0],
  intima:['Intima',.08,'stanza',0,.5,0,.5,0],
  ballata:['Ballata',.52,'sala',.16,.35,.12,.1,0],
  radio:['Radio',.12,'piastra',.03,.3,.12,.85,0],
  vivo:['Dal vivo',.6,'stanza',.12,.12,0,.35,0],
  ottanta:['Anni 80',.5,'piastra',.34,.2,.8,.25,0],
  telefono:['Telefono',.1,'stanza',.08,.4,0,0,1]
};
const stile=k=>Object.fromEntries(CHIAVI.map((c,i)=>[c,STILI_VOCE[k][i+1]]));
const qualeStile=m=>m&&Object.keys(STILI_VOCE).find(k=>{const s=stile(k);return CHIAVI.every(c=>typeof s[c]==='string'?s[c]===m[c]:Math.abs(s[c]-(m[c]||0))<.006)});
P.spazio=()=>{
  const s=song(),m=s.mix,ora=qualeStile(m),rit=s.refrain,ro=qualeStile(rit),q=(id,n,def)=>pot({id,nome:n,v:m[id]||0,def}),ha=S.v.refrain.some(x=>x);
  return `<section class="gruppo"><h2>Stile della voce</h2><div class="scelta stili" data-stili="mix">${Object.entries(STILI_VOCE).map(([k,[n]])=>`<button data-stile="${k}" aria-pressed="${k===ora}">${n}</button>`).join('')}</div>
    <label class="campo rit"><span>Nei ritornelli</span><select data-rit ${s.lyrics.length?'':'disabled'}><option value="">Come nel resto</option>${Object.entries(STILI_VOCE).map(([k,[n]])=>`<option value="${k}" ${k===ro?'selected':''}>${n}</option>`).join('')}${rit&&!ro?'<option value="mio" selected>A modo tuo</option>':''}</select></label>
    ${s.lyrics.length?`<div class="riga">${ha&&S.v.voice?'<button class="link" data-act="senti-rit">Ascolta il ritornello</button>':''}<button class="link" data-act="ritornelli">${ha?'Quali righe sono il ritornello':'Non ho riconosciuto il ritornello: segnalo tu'}</button></div>`:'<p class="nota">Con il testo della canzone si può dare ai ritornelli uno stile diverso.</p>'}
    <details ${store.get('fino',false)||!ora?'open':''} data-fino><summary>Regola a mano</summary><div class="scelta" data-s="space">${AMBIENTI.map(([x,n])=>`<button data-v="${x}" aria-pressed="${m.space===x}">${n}</button>`).join('')}</div><div class="pots doppi">${q('reverb','Riverbero',.3)}${q('echo','Eco a tempo',.1)}${q('warm','Calore',.25)}${q('wide','Raddoppio',0)}${q('push','Presenza',0)}${q('thin','Telefono',0)}</div></details></section>`;
};
P.legaStili=r=>{
  r.addEventListener('click',e=>{const b=e.target.closest('[data-stile]');if(!b)return;Object.assign(song().mix,stile(b.dataset.stile));regola('mix');disegna()});
  r.addEventListener('change',e=>{if(!('rit'in e.target.dataset)||e.target.value==='mio')return;song().refrain=e.target.value?stile(e.target.value):null;regola('refrain');disegna()});
  const d=$('[data-fino]',r);if(d)d.ontoggle=()=>store.set('fino',d.open);
};
AZ['senti-rit']=()=>{const i=S.v.refrain.indexOf(true);if(i<0)return;cerca(Math.max(0,song().lyrics[i].start-2.5));if(!S.play)play()};
AZ.ritornelli=async()=>{
  const v=[...S.v.refrain],r=await finestra(`<h2>Quali righe sono il ritornello</h2><p class="nota">Il programma cerca le righe che tornano uguali. Accendi o spegni quelle che non ha indovinato.</p><div class="testi rit">${song().lyrics.map((l,i)=>`<label class="leva"><input type="checkbox" data-i="${i}" ${v[i]?'checked':''}><span>${esc(l.words.map(x=>x.text).join(' '))}</span></label>`).join('')}</div>`,{ok:'Fatto',dopo:d=>{$('.testi',d).onchange=e=>v[e.target.dataset.i]=e.target.checked}});
  if(r)prova(async()=>{S.v=await call('parts',{refrain:v});disegna();if(song().refrain)lavora()});
};
