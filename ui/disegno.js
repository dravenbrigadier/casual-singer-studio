// Strumenti disegnati: VU meter, bobine, registratore a carta.
'use strict';
const css=n=>getComputedStyle(document.documentElement).getPropertyValue(n).trim();
function tela(c){const r=c.getBoundingClientRect(),k=devicePixelRatio||1,w=Math.round(r.width*k),h=Math.round(r.height*k);if(c.width!==w||c.height!==h){c.width=w;c.height=h}const g=c.getContext('2d');g.setTransform(k,0,0,k,0,0);return[g,r.width,r.height]}

/** Quadrante VU: la lancetta ha l'inerzia di quelle vere (circa 300 ms). */
class Vu{
  constructor(c){this.c=c;this.p=0;this.v=0;this.face=null}
  quadrante(w,h){
    const k=devicePixelRatio||1,o=document.createElement('canvas');o.width=w*k;o.height=h*k;const g=o.getContext('2d');g.scale(k,k);
    const b=g.createRadialGradient(w/2,h*1.05,10,w/2,h*.8,w*.8);b.addColorStop(0,'#fff3cc');b.addColorStop(.5,'#fbdc97');b.addColorStop(1,'#d79c48');g.fillStyle=b;g.fillRect(0,0,w,h);
    const cx=w/2,cy=h*1.12,R=h*.86;g.lineCap='butt';
    const arc=(a,z,r,col,l)=>{g.beginPath();g.arc(cx,cy,r,-Math.PI/2+a,-Math.PI/2+z);g.strokeStyle=col;g.lineWidth=l;g.stroke()};
    arc(Vu.a(-20),Vu.a(0),R,'#2a2014',1.6);arc(Vu.a(0),Vu.a(3),R+2,'#c22a17',5);
    g.textAlign='center';g.textBaseline='middle';
    for(const d of[-20,-10,-7,-5,-3,-1,0,1,2,3]){const a=Vu.a(d),s=Math.sin(a),q=-Math.cos(a),red=d>0;g.strokeStyle=red?'#c22a17':'#2a2014';g.lineWidth=1.5;g.beginPath();g.moveTo(cx+s*R,cy+q*R);g.lineTo(cx+s*(R+7),cy+q*(R+7));g.stroke();
      if(![-1,1,2].includes(d)){g.fillStyle=red?'#b02312':'#2a2014';g.font=`600 ${Math.round(h*.105)}px Targa`;g.fillText(Math.abs(d),cx+s*(R+15),cy+q*(R+15))}}
    g.fillStyle='#2a2014';g.font=`800 ${Math.round(h*.16)}px Targa`;g.fillText('VU',cx,h*.66);
    return o;
  }
  static a(d){const k=Math.pow(10,d/20)/Math.pow(10,3/20);return(-46+92*Math.min(1.04,k))*Math.PI/180}
  passo(l,dt){
    // 0 VU corrisponde a -12 dBFS di picco
    const t=Math.min(1.45,l/.25),n=Math.max(1,Math.round(dt/8));
    for(let i=0;i<n;i++){this.v+=((t-this.p)*.035-this.v*.19);this.p+=this.v}
    const[g,w,h]=tela(this.c);if(!w)return;
    if(!this.face||this.w!==w){this.face=this.quadrante(w,h);this.w=w}
    g.drawImage(this.face,0,0,w,h);
    const a=Vu.a(20*Math.log10(Math.max(1e-4,this.p))),cx=w/2,cy=h*1.12,R=h*.95;
    g.strokeStyle='#0004';g.lineWidth=2;g.beginPath();g.moveTo(cx+3,cy+3);g.lineTo(cx+3+Math.sin(a)*R,cy+3-Math.cos(a)*R);g.stroke();
    g.strokeStyle='#17120c';g.lineWidth=1.7;g.beginPath();g.moveTo(cx,cy);g.lineTo(cx+Math.sin(a)*R,cy-Math.cos(a)*R);g.stroke();
    g.fillStyle='#1b1e1f';g.beginPath();g.arc(cx,h*1.06,h*.17,0,7);g.fill();
    const s=g.createLinearGradient(0,0,w*.7,h);s.addColorStop(0,'#ffffff40');s.addColorStop(.35,'#ffffff10');s.addColorStop(.36,'#fff0');g.fillStyle=s;g.fillRect(0,0,w,h);
  }
}

/** Le due bobine: quella di sinistra si svuota, quella di destra si riempie. */
class Bobine{
  constructor(c){this.c=c;this.a=[0,1]}
  passo(f,v,rec){
    const[g,w,h]=tela(this.c);if(!w)return;g.clearRect(0,0,w,h);
    const R=Math.min(w*.235,h*.42),y=h*.44,xs=[R+3,w-R-3],full=R*.93,hub=R*.36;
    const r=[Math.sqrt(hub**2+(full**2-hub**2)*(1-f)),Math.sqrt(hub**2+(full**2-hub**2)*f)];
    this.a[0]-=v*46/r[0];this.a[1]-=v*46/r[1];
    // nastro, dalla prima bobina alle testine alla seconda
    g.strokeStyle='#5b3018';g.lineWidth=2;g.beginPath();g.moveTo(xs[0]-r[0]*.7,y+r[0]*.72);g.lineTo(w*.36,h*.93);g.lineTo(w*.64,h*.93);g.lineTo(xs[1]+r[1]*.7,y+r[1]*.72);g.stroke();
    g.fillStyle='#8d9698';g.fillRect(w*.37,h*.855,w*.26,h*.13);g.fillStyle='#1a1d1e';for(let i=0;i<3;i++)g.fillRect(w*.405+i*w*.07,h*.885,w*.045,h*.075);
    if(rec){g.fillStyle='#ff4a2a';g.shadowColor='#ff4a2a';g.shadowBlur=9;g.beginPath();g.arc(w/2,h*.79,4,0,7);g.fill();g.shadowBlur=0}
    xs.forEach((x,i)=>{
      g.fillStyle='#0006';g.beginPath();g.arc(x+1,y+4,R,0,7);g.fill();
      const t=g.createRadialGradient(x,y,hub,x,y,r[i]);t.addColorStop(0,'#3d1f10');t.addColorStop(1,'#6d3b1e');g.fillStyle=t;g.beginPath();g.arc(x,y,r[i],0,7);g.fill();
      g.save();g.translate(x,y);g.rotate(this.a[i]);
      const m=g.createLinearGradient(-R,-R,R,R);m.addColorStop(0,'#f2f3f0');m.addColorStop(.5,'#aab0b0');m.addColorStop(1,'#dfe2df');g.fillStyle=m;
      g.beginPath();g.arc(0,0,R,0,7);for(let k=0;k<3;k++){const a=k*2.0944;g.moveTo(Math.cos(a+.38)*R*.84,Math.sin(a+.38)*R*.84);g.arc(0,0,R*.84,a+.38,a+1.72);g.arc(0,0,R*.42,a+1.52,a+.58,true);g.closePath()}g.fill('evenodd');
      g.fillStyle='#262a2b';g.beginPath();g.arc(0,0,R*.19,0,7);g.fill();g.fillStyle='#d8dbd8';for(let k=0;k<3;k++){g.save();g.rotate(k*2.0944);g.fillRect(-1.5,-R*.17,3,R*.09);g.restore()}
      g.restore();
    });
  }
}

/** Carta da registratore: note dell'originale, voce cantata e voce corretta. */
class Carta{
  constructor(c){this.c=c;this.t0=0;this.span=9;this.notes=[];this.drag=null}
  estremi(v,note){
    const m=[];(note||v.guideNotes).forEach(n=>m.push(n.to??n.midi));if(!m.length)v.voice?.notes.forEach(n=>m.push(n.midi,n.to));
    if(!m.length)return[48,72];m.sort((a,b)=>a-b);const a=m[Math.floor(m.length*.02)],b=m[Math.ceil(m.length*.98)-1];const c=(a+b)/2,h=Math.max(8,(b-a)/2+3);return[c-h,c+h];
  }
  x(t){return this.L+(t-this.t0)/this.span*(this.w-this.L)}
  y(m){return this.h-(m-this.lo)/(this.hi-this.lo)*this.h}
  t(x){return this.t0+(x-this.L)/(this.w-this.L)*this.span}
  m(y){return this.lo+(this.h-y)/this.h*(this.hi-this.lo)}
  fondo(pos){
    const[g,w,h]=tela(this.c);this.g=g;this.w=w;this.h=h;this.L=46;g.clearRect(0,0,w,h);
    const sharp=[1,3,6,8,10];
    for(let m=Math.ceil(this.lo);m<=this.hi;m++){const y=this.y(m),k=((m%12)+12)%12;
      if(sharp.includes(k)){g.fillStyle='#1f5c860d';g.fillRect(this.L,this.y(m+.5),w,this.y(m-.5)-this.y(m+.5))}
      g.strokeStyle=k===0?'#1f5c8666':'#1f5c8622';g.lineWidth=1;g.beginPath();g.moveTo(this.L,y);g.lineTo(w,y);g.stroke();
      if(this.h/(this.hi-this.lo)>11||[0,4,7].includes(k)){g.fillStyle='#4c565c';g.font='400 13px Targa';g.textAlign='right';g.textBaseline='middle';g.fillText(nome(m),this.L-7,y)}}
    const st=this.span>40?10:this.span>16?5:1;for(let t=Math.ceil(this.t0/st)*st;t<this.t0+this.span;t+=st){const x=this.x(t);g.strokeStyle='#1f5c8622';g.beginPath();g.moveTo(x,0);g.lineTo(x,h);g.stroke()}
    g.save();g.beginPath();g.rect(this.L,0,w-this.L,h);g.clip();
  }
  linea(c,col,l,dash){
    const g=this.g,a=Math.max(0,Math.floor(this.t0/.016)),b=Math.min(c.length,Math.ceil((this.t0+this.span)/.016));g.strokeStyle=col;g.lineWidth=l;g.lineJoin='round';g.setLineDash(dash||[]);g.beginPath();let on=false,p=0;
    for(let i=a;i<b;i++){const m=c[i];if(!m||(on&&Math.abs(m-p)>4)){on=false;if(!m)continue}const x=this.x(i*.016),y=this.y(m);on?g.lineTo(x,y):g.moveTo(x,y);on=true;p=m}
    g.stroke();g.setLineDash([]);
  }
  barra(n,m,col,bordo,alta=.42){const g=this.g,x=this.x(n.start),w=Math.max(3,this.x(n.end)-x-1),y=this.y(m+alta),h=this.y(m-alta)-y;g.beginPath();g.roundRect(x,y,w,h,Math.min(4,h/2));g.fillStyle=col;g.fill();if(bordo){g.strokeStyle=bordo;g.lineWidth=1.6;g.stroke()}return[x,y,w,h]}
  testina(pos){const g=this.g,x=this.x(pos);g.restore();if(x>=this.L){g.fillStyle='#d0301f';g.fillRect(x-1,0,2,this.h);g.beginPath();g.moveTo(x-6,0);g.lineTo(x+6,0);g.lineTo(x,8);g.fill()}}
}
function panorama(c,peaks,dur,pos,win,extra){
  const[g,w,h]=tela(c);g.clearRect(0,0,w,h);
  const onda=(p,col,k)=>{g.fillStyle=col;const n=p.length;for(let x=0;x<w;x++){const v=p[Math.floor(x/w*n)]||[0,0];const a=h/2-v[1]/100*h/2*k,b=h/2-v[0]/100*h/2*k;g.fillRect(x,a,1,Math.max(1,b-a))}};
  if(peaks)onda(peaks,'#1f5c8655',.95);if(extra)onda(extra,'#d0301f99',.9);
  if(win){g.fillStyle='#ffe14d55';g.fillRect(win[0]/dur*w,0,Math.max(3,(win[1]-win[0])/dur*w),h);g.strokeStyle='#8a7413';g.strokeRect(win[0]/dur*w+.5,.5,Math.max(3,(win[1]-win[0])/dur*w)-1,h-1)}
  g.fillStyle='#d0301f';g.fillRect(pos/dur*w-1,0,2,h);
}
