// La webcam: si vede chi canta, e quello che riprende finisce nel video karaoke. Resta tutto sul computer.
'use strict';
S.cam=null;
/** Accende la webcam. Si accende solo quando lo chiede chi usa il programma, e si spegne uscendo da Canta. */
async function accendi(){
  if(S.cam)return S.cam;
  const id=store.get('webcam','');
  const chiedi=v=>navigator.mediaDevices.getUserMedia({audio:false,video:{width:{ideal:1280},height:{ideal:720},frameRate:{ideal:30,max:30},...v}});
  let stream;
  try{if(!navigator.mediaDevices)throw 0;stream=await chiedi(id?{deviceId:{exact:id}}:{}).catch(e=>{if(id&&e.name!=='NotAllowedError')return chiedi({});throw e})}
  catch(e){throw e.name==='NotAllowedError'?'Windows non dà al programma il permesso di usare la webcam. Controlla in Impostazioni di Windows, Privacy e sicurezza, Fotocamera.':e.name==='NotReadableError'?'La webcam è usata da un altro programma: chiudilo e riprova.':e.name==='NotFoundError'?'Non vedo una webcam collegata.':'La webcam non si accende.'}
  const box=document.createElement('div');box.className='specchio';box.innerHTML='<video muted playsinline></video><button data-act="webcam" aria-label="Spegni la webcam" title="Spegni la webcam">✕</button>';
  const v=$('video',box);v.srcObject=stream;
  const c=S.cam={stream,box,v,lat:45,film:null};
  // Quanto tempo passa tra la ripresa e l'arrivo dell'immagine
  const m=(t,d)=>{if(S.cam!==c)return;if(d.captureTime){const x=t-d.captureTime;if(x>0&&x<400)c.lat+=(x-c.lat)*.1}v.requestVideoFrameCallback(m)};v.requestVideoFrameCallback?.(m);
  stream.getVideoTracks()[0].onended=()=>{if(S.cam===c){spegni();errore('La webcam si è scollegata.');if(S.page==='registra')disegna()}};
  const tutte=(await navigator.mediaDevices.enumerateDevices()).filter(d=>d.kind==='videoinput');
  if(tutte.length>1){const b=document.createElement('button');b.className='altra';b.textContent='Cambia webcam';b.onclick=async()=>{if(S.rec)return;const ora=stream.getVideoTracks()[0].getSettings().deviceId,i=tutte.findIndex(d=>d.deviceId===ora);store.set('webcam',tutte[(i+1)%tutte.length].deviceId);spegni();await prova(accendi);specchio()};box.append(b)}
  return c;
}
function spegni(){const c=S.cam;if(!c)return;S.cam=null;c.film?.basta();c.stream.getTracks().forEach(t=>{t.onended=null;t.stop()});c.box.remove()}
/** Mette l'anteprima accanto al testo. */
function specchio(){const l=$('.leggio');if(S.cam&&l){l.append(S.cam.box);S.cam.v.play().catch(()=>{})}}
AZ.webcam=async()=>{if(S.rec)return;if(S.cam){S.vuoleCam=false;spegni()}else{S.vuoleCam=!!await prova(accendi)}if(S.page==='registra')disegna()};

const CODEC=['avc1.42E01F','avc1.42001f','avc1.4D401F'];
/** Un fotogramma nel formato del file: istante, chiave, lunghezza, dati. */
function pezzo(t,chiave,dati){const b=new Uint8Array(13+dati.byteLength),d=new DataView(b.buffer);d.setFloat64(0,t,true);d.setUint8(8,chiave?1:0);d.setUint32(9,dati.byteLength,true);b.set(dati,13);return b}
/** Comincia a filmare. Va chiamato prima di far partire la registrazione della voce. */
async function gira(){
  const c=S.cam;if(!c)return;
  const tr=c.stream.getVideoTracks()[0],st=tr.getSettings(),w=(st.width||1280)&~1,h=(st.height||720)&~1;
  const conf={width:w,height:h,bitrate:w*h>1e6?6e6:4e6,framerate:30,latencyMode:'realtime',avc:{format:'annexb'}};
  let codec=null;
  if(window.VideoEncoder)for(const k of CODEC)if((await VideoEncoder.isConfigSupported({...conf,codec:k}).catch(()=>null))?.supported){codec=k;break}
  const jw=Math.min(960,w)&~1,jh=Math.round(jw*h/w)&~1;
  await call('cam_start',codec?{w,h,jpeg:false}:{w:jw,h:jh,jpeg:true});
  let pezzi=[],peso=0,catena=Promise.resolve(),vivo=true,n=0,guasto=false;
  const manda=()=>{if(!pezzi.length)return;const b=new Uint8Array(peso);let o=0;for(const p of pezzi){b.set(p,o);o+=p.length}pezzi=[];peso=0;catena=catena.then(()=>Api.film(b)).catch(()=>{guasto=true})};
  const metti=(t,k,d)=>{const p=pezzo(t,k,d);pezzi.push(p);peso+=p.length;if(peso>4e5)manda()};
  // Il secondo del brano che chi canta stava sentendo quando è stata presa l'immagine
  const brano=()=>S.pos+(S.play?(performance.now()-S.at-c.lat)/1000:0);
  const tempi=new Map();let enc=null,tela,g;
  if(codec){enc=new VideoEncoder({output:x=>{const t=tempi.get(x.timestamp);tempi.delete(x.timestamp);const d=new Uint8Array(x.byteLength);x.copyTo(d);if(t!=null)metti(t,x.type==='key',d)},error:()=>{guasto=true}});enc.configure({...conf,codec})}
  else{tela=new OffscreenCanvas(jw,jh);g=tela.getContext('2d')}
  let lavora=false,ultimo=0;
  const fotogramma=async f=>{
    const t=brano(),ora=performance.now();
    // Durante il conteggio non si filma; se il computer è in affanno si salta un'immagine
    if(!vivo||!S.play||t<-.3||ora-ultimo<(codec?28:62)){f.close?.();return}
    if(codec){if(enc.state!=='configured'||enc.encodeQueueSize>8){f.close();return}ultimo=ora;tempi.set(f.timestamp,t);enc.encode(f,{keyFrame:n++%60===0});f.close()}
    else{if(lavora){f.close?.();return}ultimo=ora;lavora=true;g.drawImage(f,0,0,jw,jh);f.close?.();try{metti(t,true,new Uint8Array(await(await tela.convertToBlob({type:'image/jpeg',quality:.82})).arrayBuffer()))}finally{lavora=false}}
  };
  if(window.MediaStreamTrackProcessor){const k=tr.clone(),r=new MediaStreamTrackProcessor({track:k}).readable.getReader();(async()=>{for(;;){const{done,value}=await r.read();if(done)break;if(!vivo){value.close();break}await fotogramma(value)}r.cancel().catch(()=>{});k.stop()})().catch(()=>{guasto=true})}
  else{const m=(t,d)=>{if(!vivo)return;fotogramma(new VideoFrame(c.v,{timestamp:Math.round(d.mediaTime*1e6)}));c.v.requestVideoFrameCallback(m)};c.v.requestVideoFrameCallback(m)}
  c.film={basta(){vivo=false},async fine(){vivo=false;await new Promise(r=>setTimeout(r,60));if(enc?.state==='configured')await enc.flush().catch(()=>{guasto=true});if(enc&&enc.state!=='closed')enc.close();manda();await catena;c.film=null;if(guasto)avviso('La webcam ha perso qualche immagine: la voce è a posto.')}};
}
/** Prima di chiudere la registrazione le ultime immagini devono arrivare. */
const taglia=async()=>{const f=S.cam?.film;if(f)await f.fine().catch(()=>{})};
const conImmagini=()=>{const s=song(),d=s.duet;return(d?d.takes:[s.active]).some(id=>s.takes.find(t=>t.id===id)?.shots?.length)};
