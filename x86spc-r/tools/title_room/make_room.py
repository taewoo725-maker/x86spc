# X86SPC 부팅 타이틀의 방 그림을 굽는 페이지를 만든다.
# X86MSX(NEWmsx docs/시스템보기_3D시안/방3D_실물_만들기.py, 2026-12-27)를 복사해 가운데 책상의 본체만 SPC-1000 으로 바꾼 것.
# 쓰는 법은 이 폴더의 README.md
import re, sys, io
src = io.open(r"D:\클로드 작업\내 방 3D.html", encoding="utf-8").read()

def cut(s, a, b):
    i, j = s.index(a), s.index(b)
    return s[:i], s[i:j], s[j:]

BAKE = r'''
// ── 굽기: 서 있는 자리에서 본 둥근 띠 그림(원통 파노라마) 한 장 + 기기별 조각. 주소 # 뒤 {"bake":1} 일 때만 쓴다 ──
window.__bake={state:'idle',log:[]};
window.bake=async function(o={}){const B=window.__bake;B.state='run';
 const PPD=24,STRIP=2,SW=PPD*STRIP,NS=o.ns||136,A0=-NS*STRIP/2,F=PPD*180/Math.PI,TOP=.32,H=1602,BOT=H/F-TOP,W=NS*SW,SS=2,MG=2,RW=(2*MG+1)*SW;
 const EYE=V(-.33,1.55,1.55),n=.05,f=40,put=(name,body)=>fetch('/out/'+name,{method:'PUT',body}).then(r=>{if(!r.ok)throw new Error(name+' '+r.status);});
 const tick=()=>new Promise(r=>setTimeout(r,0)),say=t=>{B.log.push(t);B.now=t;};
 renderer.setAnimationLoop(null);renderer.setPixelRatio(1);renderer.setSize(RW*SS,H*SS,false);composer.setPixelRatio&&composer.setPixelRatio(1);composer.setSize(RW*SS,H*SS);
 camera.near=n;camera.far=f;camera.position.copy(EYE);
 camera.projectionMatrix.makePerspective(-n*RW/2/F,n*RW/2/F,n*TOP,-n*BOT,n,f);camera.projectionMatrixInverse.copy(camera.projectionMatrix).invert();
 hands[0].rotation.z=-(10+10/60)/12*Math.PI*2;hands[1].rotation.z=-10/60*Math.PI*2;hands[2].rotation.z=-35/60*Math.PI*2;blinkDraw(false);
 const aim=i=>{camera.rotation.set(0,-(A0+(i+.5)*STRIP)*Math.PI/180,0);camera.updateMatrixWorld(true);};
 const show=ids=>{for(const k in LAY)LAY[k].visible=ids.includes(k);};
 const mk=(w)=>{const c=document.createElement('canvas');c.width=w;c.height=H;const x=c.getContext('2d',{willReadFrequently:true});x.imageSmoothingQuality='high';return x;};
 const shot=(x,i,i0)=>x.drawImage(cv,MG*SW*SS,0,SW*SS,H*SS,(i-i0)*SW,0,SW,H);
 // 1) 바탕 (기기 없음, 본체·모니터만)
 show([]);const pano=mk(W);
 for(let i=0;i<NS;i++){aim(i);composer.render();shot(pano,i,0);if(i%8===7){say('바탕 '+(i+1)+'/'+NS);await tick();}}
 await put('pano.png',await new Promise(r=>pano.canvas.toBlob(r,'image/png')));
 // 2) 기기별 조각: (같이 있어야 하는 것만 둔 그림)과 (그 기기를 더한 그림)의 차이 + 기기 자리 가리개
 const DEP={fdA_d:['fdA'],fdB:['fdA'],fdB_d:['fdA','fdB'],midi1mt:['midi0mt'],midi1gm:['midi0mt'],midi2mt:['midi0mt','midi1mt'],midi2gm:['midi0mt','midi1mt']};
 for(let c=1;c<=2;c++)for(let j=0;j<4;j++)DEP['e'+c+'c'+j]=['exp'+c];
 const HALF=o.half||14,i0=NS/2-HALF,i1=NS/2+HALF,LW=(i1-i0)*SW,refs={};
 const pass=(ids)=>{show(ids);const x=mk(LW);for(let i=i0;i<i1;i++){aim(i);composer.render();shot(x,i,i0);}return x.getImageData(0,0,LW,H).data;};
 const white=new THREE.MeshBasicMaterial({color:0xffffff,toneMapped:false}),black=new THREE.MeshBasicMaterial({color:0,toneMapped:false});
 const maskPass=(id,dep)=>{show([id,...dep]);const keep=[],bg=scene.background,tm=renderer.toneMapping;scene.background=new THREE.Color(0);renderer.toneMapping=THREE.NoToneMapping;
   const inL=new Set();LAY[id].traverse(q=>inL.add(q));
   scene.traverse(q=>{if(q.isMesh){keep.push([q,q.material,q.visible]);if(q.material.transparent&&!inL.has(q))q.visible=false;q.material=inL.has(q)?white:black;}});
   const x=mk(LW);for(let i=i0;i<i1;i++){aim(i);renderer.setRenderTarget(null);renderer.render(scene,camera);shot(x,i,i0);}
   keep.forEach(([q,m,v])=>{q.material=m;q.visible=v;});scene.background=bg;renderer.toneMapping=tm;return x.getImageData(0,0,LW,H).data;};
 const meta={W,H,F,A0,TOP,PPD,eye:EYE.toArray(),x0:i0*SW,layers:{},tags:{},labels:{}};
 const ids=o.only||Object.keys(LAY);let k=0;
 for(const id of ids){const dep=DEP[id]||[],key=dep.join('+');say('조각 '+(++k)+'/'+ids.length+' '+id);await tick();
   const R=refs[key]||(refs[key]=pass(dep)),Wd=pass([...dep,id]),Mk=maskPass(id,dep);
   const out=new Uint8Array(LW*H*4);let x0=LW,y0=H,x1=-1,y1=-1;
   for(let p=0,q=0;p<LW*H;p++,q+=4){const a=Mk[q]/255;let m=255,cr=0,cg=0,cb=0;
     const dr=Wd[q]-R[q],dg=Wd[q+1]-R[q+1],db=Wd[q+2]-R[q+2];
     if(a>.004||Math.abs(dr)>5||Math.abs(dg)>5||Math.abs(db)>5){
       let r=Math.min(1,(Wd[q]+2)/(R[q]+2),(Wd[q+1]+2)/(R[q+1]+2),(Wd[q+2]+2)/(R[q+2]+2))*(1-a);
       cr=Math.max(0,Wd[q]-R[q]*r);cg=Math.max(0,Wd[q+1]-R[q+1]*r);cb=Math.max(0,Wd[q+2]-R[q+2]*r);m=Math.round(r*255);
       const px=p%LW,py=(p-px)/LW;if(px<x0)x0=px;if(px>x1)x1=px;if(py<y0)y0=py;if(py>y1)y1=py;}
     out[q]=cr;out[q+1]=cg;out[q+2]=cb;out[q+3]=m;}
   if(x1<0){meta.layers[id]={x:0,y:0,w:0,h:0};continue;}
   const w=x1-x0+1,h=y1-y0+1,crop=new Uint8Array(w*h*4);for(let y=0;y<h;y++)crop.set(out.subarray(((y0+y)*LW+x0)*4,((y0+y)*LW+x0+w)*4),y*w*4);
   meta.layers[id]={x:i0*SW+x0,y:y0,w,h};await put('L_'+id+'.rgba',crop);}
 // 3) 자리 표: 이름표·카트리지 라벨·모니터 화면 (둥근 띠 그림 위의 칸·줄)
 const at=p=>{const dx=p.x-EYE.x,dy=p.y-EYE.y,dz=p.z-EYE.z;return [(Math.atan2(dx,-dz)*180/Math.PI-A0)*PPD,(TOP-dy/Math.hypot(dx,dz))*F];};
 for(const k2 in TAG3)meta.tags[k2]=at(TAG3[k2]);for(const k2 in LABEL)meta.labels[k2]=at(LABEL[k2]);
 meta.screen=window.SCREEN.map(p=>p.toArray());
 await put('meta.json',JSON.stringify(meta));B.meta=meta;B.state='done';say('끝');};
// ── 부팅 타이틀용 정면 한 장: 눈높이에서 곧게 본 그림(세로선이 서 있고 모니터 화면이 반듯한 네모) + 화면 자리 가리개. 모니터는 꺼진 채로 굽는다 ──
window.titleShot=async function(o={}){const W=o.w||1920,H=o.h||1080,SS=o.ss||2,n=.05,f=40,S=window.SCREEN;
 const put=(name,body)=>fetch('/out/'+name,{method:'PUT',body}).then(r=>{if(!r.ok)throw new Error(name+' '+r.status);});
 const cx=(S[0].x+S[1].x)/2,cy=(S[0].y+S[2].y)/2,EYE=V(cx,o.ey||1.55,o.ez||1.55),d=EYE.z-S[0].z;
 const fw=o.fw||1.39,fh=fw*H/W,yt=cy+(o.up||.40)*fh,yb=yt-fh,xl=cx-fw/2,xr=cx+fw/2;
 renderer.setAnimationLoop(null);renderer.setPixelRatio(1);renderer.setSize(W*SS,H*SS,false);composer.setPixelRatio&&composer.setPixelRatio(1);composer.setSize(W*SS,H*SS);
 camera.near=n;camera.far=f;camera.position.copy(EYE);camera.rotation.set(0,0,0);camera.updateMatrixWorld(true);
 camera.projectionMatrix.makePerspective(n*(xl-EYE.x)/d,n*(xr-EYE.x)/d,n*(yt-EYE.y)/d,n*(yb-EYE.y)/d,n,f);camera.projectionMatrixInverse.copy(camera.projectionMatrix).invert();
 hands[0].rotation.z=-(10+10/60)/12*Math.PI*2;hands[1].rotation.z=-10/60*Math.PI*2;hands[2].rotation.z=-35/60*Math.PI*2;
 const ids=o.show||['fdA'];for(const k in LAY)LAY[k].visible=ids.includes(k);
 let scr=null;const wp=V(0,0,0);scene.traverse(q=>{if(q.isMesh&&q.geometry.type==='PlaneGeometry'&&q.material.map){q.getWorldPosition(wp);if(Math.hypot(wp.x-cx,wp.y-cy,wp.z-S[0].z)<.03)scr=q;}
   if(q.isPointLight&&q.color.getHex()===0x5566ff)q.intensity=0;});
 if(!scr)throw new Error('화면 판을 못 찾음');
 const white=new THREE.MeshBasicMaterial({color:0xffffff,toneMapped:false}),black=new THREE.MeshBasicMaterial({color:0,toneMapped:false});
 const mk=()=>{const c=document.createElement('canvas');c.width=W;c.height=H;const x=c.getContext('2d');x.imageSmoothingQuality='high';return x;};
 const keepM=scr.material;scr.material=new THREE.MeshBasicMaterial({color:0x020204});
 const a=mk();composer.render();a.drawImage(cv,0,0,W*SS,H*SS,0,0,W,H);await put('title_rgb.png',await new Promise(r=>a.canvas.toBlob(r,'image/png')));
 const keep=[],bg=scene.background,tm=renderer.toneMapping;scene.background=new THREE.Color(0);renderer.toneMapping=THREE.NoToneMapping;
 scene.traverse(q=>{if(q.isMesh){keep.push([q,q.material,q.visible]);if(q.material.transparent&&q!==scr)q.visible=false;q.material=q===scr?white:black;}});
 const b=mk();renderer.setRenderTarget(null);renderer.render(scene,camera);b.drawImage(cv,0,0,W*SS,H*SS,0,0,W,H);await put('title_mask.png',await new Promise(r=>b.canvas.toBlob(r,'image/png')));
 keep.forEach(([q,m,v])=>{q.material=m;q.visible=v;});scr.material=keepM;scene.background=bg;renderer.toneMapping=tm;
 const px=x=>(x-xl)/fw*W,py=y=>(yt-y)/fh*H,meta={w:W,h:H,screen:[px(S[0].x),py(S[0].y),px(S[1].x),py(S[2].y)],show:ids};
 await put('title.json',JSON.stringify(meta));return meta;};
if(HASH.bake)window.__bakeReady=true;
'''

HELP = r'''
// ── 더한 도구 (실물 모양용) ──
const HASH=(()=>{try{return JSON.parse(decodeURIComponent(location.hash.slice(1))||'{}');}catch(e){return {};}})();
const lab=(p,t,w,h,x,y,z,bg,fg)=>{const m=textPlane(p,t,w,h,x,y,z,bg,fg);m.rotation.x=-Math.PI/2;return m;};
// 옆에서 본 모양(pts: [앞뒤 z, 높이 y])을 폭 w 로 뽑은 몸통 — 기울어진 자판 받침 같은 것
function prism(p,pts,w,mat,x=0,y=0,z=0,r=.003){const s=new THREE.Shape();pts.forEach(([a,b],i)=>i?s.lineTo(a,b):s.moveTo(a,b));s.closePath();
  const g=new THREE.ExtrudeGeometry(s,{depth:w-2*r,bevelEnabled:true,bevelSize:r,bevelThickness:r,bevelSegments:2});g.translate(0,0,-(w-2*r)/2);g.rotateY(-Math.PI/2);return add(p,g,mat,x,y,z);}
const kcap=new RoundedBoxGeometry(.016,.011,.016,2,.003);
'''

APPLE = r'''// ── ① 애플 II (실물 387×457×114 mm, 디스크 II 152×215×83 mm) ──
{const g=group(scene,-1.5,DY,-.5),cs=M2.cream,kb=std(0x3b2c22,.5);
 prism(g,[[-.2285,0],[.2285,0],[.2285,.038],[.085,.08],[.06,.114],[-.2285,.114]],.387,cs);
 const kg=group(g,0,.0615,.157);kg.rotation.x=.276;
 box(kg,.3,.004,.125,std(0x4a3f36,.7),0,-.002,0);
 keyGrid(kg,4,13,-.118,-.04,.019,.019,.006,kb,.004,kcap);rbox(kg,.15,.011,.016,kb,0,.006,.04,.003);
 rbox(kg,.016,.008,.016,std(0xf3f0e6,.4),-.138,.004,.04,.003);
 lab(g,'apple ][',.07,.015,-.11,.1146,.03,'#d8d0bb','#2a2a2a');
 [0x61bb46,0xfdb827,0xf5821f,0xe03a3e,0x963d97,0x009ddc].forEach((c,i)=>box(g,.003,.0008,.013,std(c,.5),-.166+i*.003,.1146,.03).castShadow=false);
 [-1,1].forEach(s=>{for(let i=0;i<5;i++)box(g,.003,.045,.012,M.beigeD,s*.193,.075,-.19+i*.05).castShadow=false;});
 const m=group(g,0,.114,-.09);m.scale.setScalar(.82);
 crt(m,scrTex(512,384,c=>{c.fillStyle='#031006';c.fillRect(0,0,512,384);c.fillStyle='#4dff7a';c.font='22px monospace';
   [']CATALOG','','*A 006 HELLO','*B 034 X86APPLEII',' A 012 GAMES','',']RUN HELLO',']_'].forEach((l,i)=>c.fillText(l,40,56+i*30));crtFx(c);}),cs);
 [0,1].forEach(i=>{const d=group(g,.3,i*.085,-.06);rbox(d,.152,.083,.215,cs,0,.0415,0,.006);
   box(d,.14,.05,.004,M.black,0,.033,.1075);box(d,.112,.008,.004,std(0x050505,.3),0,.04,.1085);box(d,.03,.022,.008,M.black,0,.03,.11);
   led(d,M.ledR,-.055,.014,.11);textPlane(d,'disk II',.04,.011,.045,.07,.1078,'#e8e0cc','#333');
   [0x61bb46,0xfdb827,0xe03a3e,0x009ddc].forEach((c,k)=>box(d,.003,.008,.001,std(c,.5),-.06+k*.003,.07,.108).castShadow=false);});
 tagG(g,'애플 II + 디스크 II 두 대',.5);}

'''

BAKE_TAIL = BAKE

MSXSET = r'''// ── ② X86MSX 자리: 기기마다 제자리가 있고(다른 기기가 있든 없든 같은 자리), 기기별로 따로 구울 수 있게 묶음(LAY)으로 나눈다 ──
const LAY={},TAG3={},LABEL={};let ROOT=scene,CUR='',blinkDraw;
const SHOW=HASH.show||['hd','fdA','fdA_d','fdB','tape','exp1','exp2','e1c0','e1c2','e2c1','e2c3','midi0mt','midi1gm','mouse','joy1','joy2'];
const layer=(id,fn)=>{const g=new THREE.Group();scene.add(g);LAY[id]=g;const keep=ROOT;ROOT=g;CUR=id;fn(g);ROOT=keep;CUR='';return g;};
const tag3=(id,g,t,y=.2,x=0,z=0)=>{g.updateWorldMatrix(true,false);const p=g.localToWorld(V(x,y,z));TAG3[id]=p;if(!CUR||SHOW.includes(CUR))tags.push({t,p});};
function cab(pts,r=.003,mat=M.black){return add(ROOT,new THREE.TubeGeometry(new THREE.CatmullRomCurve3(pts.map(p=>V(...p))),40,r,6),mat);}
function route(pts,r=.0035,mat=M.black){const path=new THREE.CurvePath(),c=.012;let prev=V(...pts[0]);
  for(let i=1;i<pts.length;i++){const v=V(...pts[i]);if(i===pts.length-1){path.add(new THREE.LineCurve3(prev,v));break;}
    const n=V(...pts[i+1]),a=v.clone().add(prev.clone().sub(v).setLength(Math.min(c,prev.distanceTo(v)*.45))),b=v.clone().add(n.clone().sub(v).setLength(Math.min(c,n.distanceTo(v)*.45)));
    path.add(new THREE.LineCurve3(prev,a));path.add(new THREE.QuadraticBezierCurve3(a,v,b));prev=b;}
  return add(ROOT,new THREE.TubeGeometry(path,pts.length*24,r,8),mat);}
const tie=(x,z,w,d)=>box(ROOT,w,.0085,d,std(0xeeeae0,.6),x,DY+.0045,z);
{const CX=-.33,G=DY+.004,bodyM=M.beige,L=.009,grey=std(0x9a9ca2,.7);
 // 카트리지 (이름은 에뮬레이터가 실행 때 적는다 — 라벨 가운데 자리를 적어 둠)
 function cart(id,p,x,y,z,name){rbox(p,.1,.062,.014,std(0x3c3d3a,.55),x,y+.031,z,.004);
   const lb=name?textPlane(p,name,.084,.026,x,y+.036,z+.0073,'#eee6d2','#2a2f36'):box(p,.084,.026,.0006,std(0xeee6d2,.7),x,y+.036,z+.0073);lb.castShadow=false;
   [0xc8322c,0xe09a2a,0x3f9a4a,0x2c5fb8].forEach((c,i)=>box(p,.084,.0022,.0005,std(c,.5),x,y+.058-i*.0026,z+.0073).castShadow=false);
   p.updateWorldMatrix(true,false);LABEL[id]=p.localToWorld(V(x,y+.036,z+.0076));}
 // 모니터 (늘 있음): 화면 자리는 에뮬레이터가 지금 MSX 화면으로 채운다
 const g=group(scene,CX,DY,-.72);
 const sc=document.createElement('canvas');sc.width=512;sc.height=384;const sg=sc.getContext('2d');
 const tex=new THREE.CanvasTexture(sc);tex.colorSpace=THREE.SRGBColorSpace;
 blinkDraw=cur=>{sg.fillStyle='#1b1bb0';sg.fillRect(0,0,512,384);sg.fillStyle='#3a3ae0';sg.fillRect(28,24,456,336);sg.fillStyle='#fff';sg.font='20px monospace';
   ['MSX BASIC version 3.0','Copyright 1988 by Microsoft','23430 Bytes free','Disk BASIC version 1.0','Ok'].forEach((l,i)=>sg.fillText(l,44,58+i*28));
   if(cur)sg.fillRect(44,182,13,20);sg.fillText('color  auto   goto   list   run',44,344);crtFx(sg);tex.needsUpdate=true;};blinkDraw(true);
 crt(g,tex);textPlane(g,'SPC-1000   COLOR MONITOR',.1,.011,-.09,.075,.1915,'#d6ccb2','#444');
 [0xc8322c,0xe09a2a,0x3f9a4a,0x2c5fb8].forEach((c,i)=>box(g,.007,.007,.001,std(c,.5),.02+i*.008,.075,.1915).castShadow=false);
 const glow=new THREE.PointLight(0x5566ff,.25,1.2);glow.position.set(0,.2,.4);g.add(glow);
 g.updateWorldMatrix(true,false);window.SCREEN=[[-.145,.3125],[.145,.3125],[-.145,.0975]].map(([x,y])=>g.localToWorld(V(x,y,.192)));
 // 본체 (늘 있음)
 const pc=group(scene,CX,DY,-.36),white=std(0xffffff,.5),kg=0x64686e,kw=0xf2f1ea;
 // SPC-1000: 상아색 쐐기 몸통, 왼쪽에 자판, 오른쪽에 내장 카세트 데크, 뒤쪽 턱에 통풍 홈과 이름표
 const ivory=std(0xe7e2d3,.55,0,{bumpMap:grain,bumpScale:.2}),kd=0x6f675e,brown=std(0x2e2823,.6);
 prism(pc,[[-.1525,0],[.1475,0],[.1475,.026],[-.055,.06],[-.07,.072],[-.1525,.072]],.47,ivory);
 const kb=group(pc,-.078,.0462,.046);kb.rotation.x=.166;
 box(kb,.3,.003,.16,brown,0,.0005,-.004);
 keyGrid(kb,4,14,-.1235,-.03,.019,.019,.006,white,.003,kcap,(r,c)=>new THREE.Color(c===0||c>=13||(r===3&&c>=12)?kd:kw));
 rbox(kb,.15,.011,.016,std(kw,.5),-.01,.006,.05,.003);[[-.115,kd],[-.094,kd],[.074,kd],[.095,kd]].forEach(([x,c])=>rbox(kb,.018,.011,.016,std(c,.5),x,.006,.05,.003));
 for(let i=0;i<5;i++)rbox(kb,.034,.009,.013,std(i<1?0xc8322c:kd,.5),-.118+i*.04,.005,-.068,.003);
 for(let i=0;i<3;i++)rbox(kb,.024,.009,.013,std(kd,.5),.085+i*.027,.005,-.068,.003);
 // 내장 카세트 데크
 const cg=group(pc,.158,.0432,.046);cg.rotation.x=.166;
 rbox(cg,.132,.004,.16,brown,0,.001,-.004,.003);rbox(cg,.112,.005,.078,M.dark,0,.004,-.036,.003);
 rbox(cg,.09,.002,.05,std(0xe9e4d4,.5),0,.0066,-.036,.002);
 [-.021,.021].forEach(x=>{cyl(cg,.012,.012,.003,M.black,x,.0075,-.036);cyl(cg,.0055,.0055,.004,M.light,x,.008,-.036);});
 add(cg,new THREE.PlaneGeometry(.104,.07),M2.glass,0,.0095,-.036).rotation.x=-Math.PI/2;
 for(let i=0;i<6;i++)rbox(cg,.0175,.01,.026,i?M.grey:M.red,-.05+i*.02,.006,.045,.002);
 box(cg,.026,.002,.009,M.black,.04,.0036,.016);lab(cg,'DATA RECORDER',.05,.007,-.03,.0036,.016,'#2e2823','#d8d0bb');
 // 뒤쪽 턱
 for(let i=0;i<16;i++)box(pc,.004,.002,.05,M.beigeD,.02+i*.012,.0742,-.11).castShadow=false;
 lab(pc,'SAMSUNG   SPC-1000',.13,.012,-.14,.0754,-.112,'#e7e2d3','#2a2f36');
 [0xc8322c,0xe09a2a,0x3f9a4a,0x2c5fb8].forEach((c,i)=>box(pc,.009,.0008,.004,std(c,.5),-.222+i*.01,.0754,-.09).castShadow=false);
 led(pc,M.ledR,-.045,.0752,-.112);
 const SX=[.085,.185];
 tag3('body',pc,'X86SPC',.2,0,.1);
 route([[CX,DY+.02,-.59],[CX,G,-.575],[CX,G,-.53],[CX,DY+.03,-.512]],.0045,grey);
 // 본체 슬롯에 바로 꽂힌 카트리지
 SX.forEach((x,i)=>layer('s'+(i+1),r=>{const p=group(r,CX,DY,-.36);cart('s'+(i+1),p,x,.0685,-.1,'');}));
 // 뒤쪽 선 길: 왼쪽(하드·드라이브 A·B)과 오른쪽(MIDI 1~3)은 저마다 제 줄이 있다. 줄마다 타이 자리에 흰 띠를 둘러, 나란히 놓이면 한 묶음으로 보인다
 const lane=(s,k,side)=>{const zb=(side<0?-.83:-.86)-L*k,xl=CX+side*(side<0?.42:.385)-L*k*(side<0?1:1),zt=-.535-L*k,px=CX+side*(.2+(side<0?-.022*k:.015-.022*k));
   route([s,[s[0],s[1],zb],[s[0],G,zb],[xl,G,zb],[xl,G,zt],[px,G,zt],[px,G,-.527],[px,DY+.03,-.512]]);
   tie(xl,side<0?-.76:-.78,L+.002,.006);tie(xl,-.63,L+.002,.006);tie(CX+side*.31,zt,.006,L+.002);};
 // 왼쪽 뒤: 하드 (제자리), 그 오른쪽에 드라이브 A(아래)·B(위)
 layer('hd',r=>{const h=group(r,CX-.67,DY,-.66);rbox(h,.21,.077,.24,bodyM,0,.0385,0,.006);
   for(let i=0;i<6;i++)box(h,.11,.003,.003,M.beigeD,-.035,.032+i*.007,.1205).castShadow=false;
   textPlane(h,'MSX   HARD DISK',.07,.01,-.055,.015,.1205,'#d6ccb2','#333');led(h,M.ledG,.045,.016,.121);led(h,new THREE.MeshBasicMaterial({color:0xffb020}),.06,.016,.121);
   rbox(h,.03,.014,.005,M.beigeD,.08,.05,.121,.002);tag3('hd',h,'하드',.13);lane([CX-.6,DY+.03,-.78],2,-1);});
 [0,1].forEach(i=>{const id='fd'+'AB'[i],y=i*.048;
   layer(id,r=>{const d=group(r,CX-.45,DY+y,-.66);rbox(d,.19,.046,.23,bodyM,0,.023,0,.005);
     box(d,.175,.034,.003,M.beigeD,0,.023,.1155);box(d,.1,.005,.004,M.black,-.015,.028,.117);led(d,M.dark,.055,.012,.1175);
     rbox(d,.022,.009,.006,M.grey,.07,.026,.118,.002);textPlane(d,'SPC  FDD '+'AB'[i],.045,.008,-.06,.012,.1172,'#b9ae94','#333');
     tag3(id,d,'드라이브 '+'AB'[i],i?.1:.02,-.02,.14);lane([CX-.4-.03*i,DY+y+.02,-.775],i,-1);});
   layer(id+'_d',r=>{const d=group(r,CX-.45,DY+y,-.66);rbox(d,.088,.003,.03,M.blue,-.015,.028,.125,.001);led(d,M.ledR,.055,.012,.1182);});});
 // 왼쪽 앞: 데이터 레코더
 layer('tape',q=>{const r=group(q,CX-.56,DY,-.27);rbox(r,.2,.05,.26,bodyM,0,.025,0,.008);
   rbox(r,.135,.004,.105,M.dark,-.02,.051,-.035,.003);rbox(r,.1,.002,.058,std(0xe9e4d4,.5),-.02,.0535,-.035,.002);
   [-.022,.022].forEach(x=>{cyl(r,.013,.013,.003,M.black,-.02+x,.0545,-.035);cyl(r,.006,.006,.004,M.light,-.02+x,.055,-.035);});
   add(r,new THREE.PlaneGeometry(.12,.085),M2.glass,-.02,.057,-.035).rotation.x=-Math.PI/2;
   for(let i=0;i<6;i++)rbox(r,.027,.013,.036,i?M.grey:M.red,-.08+i*.031,.056,.1,.003);
   box(r,.03,.002,.012,M.black,.072,.051,-.07);for(let i=0;i<8;i++)box(r,.002,.002,.03,M.beigeD,.058+i*.004,.051,-.105).castShadow=false;
   lab(r,'DATA RECORDER',.07,.009,-.045,.0508,-.108,'#d6ccb2','#333');tag3('tape',r,'데이터 레코더',.12);
   route([[CX-.5,DY+.025,-.4],[CX-.5,DY+.025,-.42],[CX-.5,G,-.44],[CX-.5,G,-.47],[CX-.27,G,-.47],[CX-.237,DY+.018,-.47]],.003);});
 // 오른쪽 뒤: MIDI 기계 세 칸 (아래부터, 칸 높이는 같음). 칸마다 두 가지 모양
 [0,1,2].forEach(i=>{const y=i*.047;
   layer('midi'+i+'mt',r=>{const u=group(r,CX+.56,DY+y,-.7);rbox(u,.305,.045,.22,std(0x26272b,.5,0,{bumpMap:grain,bumpScale:.2}),0,.0225,0,.005);
     add(u,new THREE.PlaneGeometry(.1,.022),new THREE.MeshBasicMaterial({map:scrTex(400,88,c=>{c.fillStyle='#8fbf2a';c.fillRect(0,0,400,88);c.fillStyle='#10260a';c.font='700 34px monospace';c.fillText('1 2 3 4 5 R',14,36);c.fillText('|Vol:100',14,76);})}),.01,.024,.1105).castShadow=false;
     cyl(u,.013,.013,.012,M.dark,-.095,.023,.115).rotation.x=Math.PI/2;cyl(u,.004,.004,.013,M.light,-.095,.031,.115).rotation.x=Math.PI/2;
     for(let b=0;b<12;b++)rbox(u,.017,.008,.004,std(0x3a3c42,.5),.082+(b%6)*.02-.02,.03-Math.floor(b/6)*.014,.111,.002);
     textPlane(u,'MULTI TIMBRE SOUND MODULE',.09,.007,-.095,.008,.1105,'#26272b','#b8b8b0');textPlane(u,'MT-32',.035,.01,-.13,.038,.1105,'#26272b','#e8e8e0');
     tag3('midi'+i,u,'MIDI '+(i+1),.02,.2,.11);lane([CX+.5-.03*i,DY+y+.02,-.81],i,1);});
   layer('midi'+i+'gm',r=>{const u=group(r,CX+.56,DY+y,-.7);rbox(u,.218,.045,.233,std(0xc9cacc,.5,0,{bumpMap:grain,bumpScale:.2}),0,.0225,0,.005);
     add(u,new THREE.PlaneGeometry(.085,.026),new THREE.MeshBasicMaterial({map:scrTex(340,104,c=>{c.fillStyle='#e2600a';c.fillRect(0,0,340,104);c.fillStyle='#1a0a00';c.font='700 30px monospace';c.fillText('001 Piano 1',10,34);for(let b=0;b<16;b++)c.fillRect(120+b*13,96-(8+(b*37%50)),10,8+(b*37%50));c.fillText('A01',10,84);})}),-.005,.023,.1172).castShadow=false;
     cyl(u,.01,.01,.01,M.dark,-.08,.022,.12).rotation.x=Math.PI/2;
     for(let b=0;b<8;b++)rbox(u,.014,.008,.004,std(0x8a8d92,.5),.055+(b%4)*.017,.03-Math.floor(b/4)*.014,.118,.002);
     textPlane(u,'SOUND CANVAS',.05,.007,-.075,.037,.1172,'#c9cacc','#333');lane([CX+.5-.03*i,DY+y+.02,-.82],i,1);});});
 // 오른쪽 앞: 4슬롯 확장 박스 (슬롯 1 것은 왼쪽 자리, 슬롯 2 것은 오른쪽 자리) — 본체의 연결 카드와 띠선도 같이
 [0,1].forEach(c=>{const ex=CX+(c?.6:.37);
   layer('exp'+(c+1),r=>{const p=group(r,CX,DY,-.36),x=SX[c];rbox(p,.092,.03,.012,std(0x2b2c2e,.5),x,.083,-.1,.003);box(p,.07,.005,.01,std(0x8a8a86,.6),x,.1005,-.1);
     const e=group(r,ex,DY,-.33);rbox(e,.2,.056,.2,std(0x1b1c1e,.5,0,{bumpMap:grain,bumpScale:.2}),0,.028,0,.006);
     for(let j=0;j<4;j++){const z=.062-j*.044;box(e,.124,.002,.026,std(0x2c6a3a,.6),0,.0565,z);box(e,.112,.003,.014,std(0x080808,.4),0,.0568,z);}
     textPlane(e,'4SLOT EXPANDER',.1,.012,-.02,.032,.1005,'#1b1c1e','#e8e8e8');textPlane(e,'SLOT '+(c+1),.036,.01,-.052,.015,.1005,'#1b1c1e','#ff8a1e');
     led(e,M.ledR,-.086,.032,.101);tag3('exp'+(c+1),e,'확장 슬롯 '+(c+1),.02,0,.14);
     const zl=-.475-.014*c,yl=G+.004+(c?0:.012),xd=CX+.262+.012*c;
     route([[CX+x,DY+.103,-.46],[CX+x,DY+.103,zl-.03],[xd,DY+.075,zl-.03],[xd,yl,zl-.03],[xd,yl,zl],[ex,yl,zl],[ex,yl,-.45],[ex,DY+.03,-.432]],.006,grey);});
   for(let j=0;j<4;j++)layer('e'+(c+1)+'c'+j,r=>{const e=group(r,ex,DY,-.33);cart('e'+(c+1)+'c'+j,e,0,.056,.062-j*.044,'');});});
 // 조이스틱·마우스
 [CX-.11,CX+.05].forEach((x,q)=>layer('joy'+(q+1),r=>{const j=group(r,x,DY,-.13);rbox(j,.12,.034,.14,bodyM,0,.017,0,.01);
   cyl(j,.022,.03,.016,M.dark,0,.042,-.02);const s2=group(j,0,.044,-.02);s2.rotation.z=.1;cyl(s2,.006,.006,.085,M.metal,0,.0425,0);add(s2,new THREE.SphereGeometry(.019,24,18),M.red,0,.09,0);
   [-.035,.035].forEach(bx=>cyl(j,.012,.012,.01,M.red,bx,.038,.035));lab(j,'MSX',.03,.01,0,.0345,.058,'#d6ccb2','#333');tag3('joy'+(q+1),j,'조이스틱 '+(q+1),.0,0,.1);
   cab([[x,DY+.015,-.2],[x,DY+.005,-.225],[CX+(q?.04:-.04),DY+.005,-.235],[CX+(q?.03:-.03),DY+.017,-.215]],.003);}));
 layer('mouse',r=>{const mx=CX+.36,mz=-.13;rbox(r,.2,.003,.17,std(0x2c3a4a,.95,0,{bumpMap:wallBump,bumpScale:1.2}),mx,DY+.0015,mz,.001);
   const m=group(r,mx,DY+.003,mz);rbox(m,.062,.028,.1,bodyM,0,.014,0,.012);[-.016,.016].forEach(x=>rbox(m,.028,.005,.04,M.light,x,.027,-.028,.002));
   cab([[mx,DY+.015,mz-.05],[mx,DY+.006,mz-.08],[CX+.27,DY+.006,-.2],[CX+.238,DY+.017,-.3]],.003);tag3('mouse',m,'마우스',.0,0,.1);});
 // 주소의 # 뒤 {"show":[...]} 로 보일 묶음을 고른다 (없으면 본보기 구성)
 for(const k in LAY)LAY[k].visible=SHOW.includes(k);
}

'''

SIDE = r'''// ── ④ 옆 책상: 8비트 컬렉션 (실물 치수) ──
const offTex=scrTex(256,192,c=>{const v=c.createRadialGradient(110,80,10,128,96,170);v.addColorStop(0,'#232a27');v.addColorStop(1,'#0b0e0d');c.fillStyle=v;c.fillRect(0,0,256,192);});
function onSide(z,body=M.beige){const g=group(scene,2.12,DY,z);g.rotation.y=-Math.PI/2;
  const m=group(g,0,0,-.34);m.scale.setScalar(.68);crt(m,offTex,body,false);return g;}
{// ZX 스펙트럼 48K: 233×144×30 mm, 검은 몸통·회색 고무 자판·오른쪽 아래 무지개 띠
 let g=onSide(.2,M.dark);const zx=std(0x18191b,.42);
 rbox(g,.233,.022,.144,zx,0,.011,0,.008);rbox(g,.233,.03,.034,zx,0,.015,-.055,.006);
 box(g,.215,.0008,.1,std(0x0d0d0e,.25,.6),0,.0224,.015).castShadow=false;
 keyGrid(g,4,10,-.09,-.02,.0195,.024,.025,std(0x8d93a0,.95),.003,new RoundedBoxGeometry(.0155,.006,.0115,2,.002));
 [0xd0202a,0xe8d020,0x20a040,0x20a0d0].forEach((c,i)=>{const b=box(g,.0045,.0008,.04,std(c,.5),.078+i*.0062,.0226,.05);b.rotation.y=-.62;b.castShadow=false;});
 lab(g,'sinclair   ZX Spectrum',.09,.009,-.06,.0303,-.055,'#18191b','#e8e8e8');tagG(g,'ZX 스펙트럼 48K',.31);
 // 아타리 800XL: 375×218×57 mm, 크림색 몸통·갈색 자판·오른쪽 알루미늄 띠의 기능 단추 다섯
 g=onSide(.66,M2.cream);const at=std(0xe6dfcf,.6,0,{bumpMap:grain,bumpScale:.25}),ak=std(0x33271f,.5);
 prism(g,[[-.109,0],[.109,0],[.109,.03],[-.04,.05],[-.05,.057],[-.109,.057]],.375,at);
 box(g,.345,.003,.045,M.black,0,.0572,-.082);for(let i=0;i<9;i++)box(g,.335,.0015,.002,M.dark,0,.0592,-.1+i*.0048).castShadow=false;
 box(g,.11,.002,.032,std(0x3a2e26,.6),0,.0592,-.082);lab(g,'ATARI   800XL',.07,.009,-.13,.0595,-.068,'#141517','#d8d8d0');
 const ka=group(g,-.02,.0405,.035);ka.rotation.x=.134;box(ka,.3,.003,.105,std(0x4a3a2e,.7),-.005,0,0);
 keyGrid(ka,4,14,-.135,-.036,.0195,.0195,.007,ak,.003,kcap);rbox(ka,.15,.011,.016,ak,-.01,.007,.043,.003);
 const al=group(g,.157,.0405,.035);al.rotation.x=.134;box(al,.045,.003,.105,M2.silver,0,0,0);for(let i=0;i<5;i++)rbox(al,.028,.007,.013,M.metal,0,.004,-.04+i*.02,.003);
 led(g,M.ledR,.157,.052,-.03);tagG(g,'아타리 800XL',.31);
 // 샤프 MZ-800 (MZ-821): 440×305×109 mm, 밝은 회색·오른쪽 위에 내장 데이터 레코더·파란 기능 키
 g=onSide(1.14);const mz=std(0xe4e6e2,.55,0,{bumpMap:grain,bumpScale:.25}),mk=std(0x565b62,.5);
 prism(g,[[-.1525,0],[.1525,0],[.1525,.035],[-.02,.062],[-.04,.1],[-.1525,.1]],.44,mz);
 const k2=group(g,0,.0475,.066);k2.rotation.x=.155;
 keyGrid(k2,4,14,-.165,-.036,.019,.019,.007,mk,.003,kcap);rbox(k2,.14,.011,.016,mk,-.03,.007,.042,.003);
 for(let i=0;i<5;i++)rbox(k2,.03,.01,.013,std(0x3d6fb5,.5),-.16+i*.034,.007,-.058,.003);
 [[.165,-.03],[.146,-.011],[.184,-.011],[.165,.008]].forEach(([x,z])=>rbox(k2,.016,.011,.016,std(0x8a8f98,.5),x,.007,z,.003));
 rbox(g,.14,.006,.095,M.dark,.13,.101,-.095,.003);add(g,new THREE.PlaneGeometry(.09,.04),M2.glass,.13,.1045,-.105).rotation.x=-Math.PI/2;
 [-.02,.02].forEach(x=>cyl(g,.008,.008,.002,M.light,.13+x,.1042,-.105));
 for(let i=0;i<6;i++)rbox(g,.018,.008,.014,i?M.grey:M.red,.075+i*.022,.104,-.05,.002);
 lab(g,'SHARP   MZ-800',.09,.012,-.12,.1006,-.06,'#e4e6e2','#2a4f8a');
 for(let i=0;i<10;i++)box(g,.12,.0015,.003,M.beigeD,-.12,.1006,-.14+i*.006).castShadow=false;tagG(g,'샤프 MZ-800',.31);
 // 대우 IQ-2000 (CPC-300, MSX2): 검은 몸통·밝은 자판·뒤쪽 턱에 슬롯
 g=onSide(1.63,M.beigeD);const iq=std(0x26272b,.5,0,{bumpMap:grain,bumpScale:.25});
 prism(g,[[-.13,0],[.13,0],[.13,.03],[-.03,.05],[-.045,.072],[-.13,.072]],.4,iq);
 const k3=group(g,-.015,.04,.05);k3.rotation.x=.124;
 keyGrid(k3,5,14,-.15,-.05,.019,.019,.007,std(0xffffff,.5),.003,kcap,(r,c)=>new THREE.Color(c===0||c===13||r===0?0x9a9ea6:0xe6e7e2));
 [[.165,-.02],[.146,-.001],[.184,-.001],[.165,.018]].forEach(([x,z])=>rbox(k3,.016,.011,.016,std(0x9a9ea6,.5),x,.007,z,.003));
 box(g,.13,.002,.016,M.black,.1,.0725,-.088);rbox(g,.11,.05,.012,M.red,.1,.095,-.088,.003);box(g,.4,.002,.004,M.blue,0,.0725,-.05);
 lab(g,'IQ-2000',.06,.012,-.13,.0728,-.088,'#26272b','#e8e8e8');lab(g,'MSX2',.03,.009,-.06,.0728,-.088,'#26272b','#ffffff');tagG(g,'대우 IQ-2000 (MSX2)',.31);}

'''

s = src
s = s.replace('<title>내 방 3D</title>', '<title>X86SPC 방 3D (굽기용)</title>')
# 도구는 책상 앞에
a = '// ── 책상 (ㄱ자) ──'
assert a in s
s = s.replace(a, HELP + '\n' + a)
h, _, t = cut(s, '// ── ① 애플 II 풍 세트 (왼쪽) ──', '// ── ② MSX 본진 ──'); s = h + APPLE + t
h, _, t = cut(s, '// ── ② MSX 본진 ──', '// ── ③ 요즘 PC'); s = h + MSXSET + t
h, pc, t = cut(s, '// ── ③ 요즘 PC', '// ── ④ 옆 책상: 8비트 컬렉션 ──')
pc = re.sub(r" const sm=group\(scene,\.2,DY,-\.6\);.*?tagG\(sm,'FPGA MSX \(SM-X\)',\.14\);\n", "", pc, flags=re.S)
assert 'SM-X' not in pc
pc = pc.replace('group(scene,', 'group(PCG,').replace('rbox(scene,', 'rbox(PCG,').replace('add(scene,', 'add(PCG,')
pc = pc.replace('{const g=group(PCG,.72,DY,-.62);', '{const PCG=group(scene,.08,0,0);const g=group(PCG,.72,DY,-.62);', 1)
assert 'const PCG' in pc
s = h + pc + t
h, _, t = cut(s, '// ── ④ 옆 책상: 8비트 컬렉션 ──', '// ── 벽 선반 · 포스터 · 시계 ──'); s = h + SIDE + t
# 주소 # 뒤 JSON: 서는 자리·각도, 화면 단추 숨김
a = 'addEventListener(\'resize\',resize);resize();home();cv.focus();'
assert a in s
s = s.replace(a, a + "\nif(HASH.cam)Object.assign(st,HASH.cam);if(HASH.fov){camera.fov=HASH.fov;camera.updateProjectionMatrix();}\nif(HASH.ui===0)for(const q of['#hint','#dpad','#side','#tags'])document.querySelector(q).style.display='none';\nwindow.__st=st;window.__ready=true;")
loop_end = "hands[2].rotation.z=-sec/60*Math.PI*2;"
assert loop_end in s
s = s.replace('</script>\n<script>setTimeout', BAKE + '</script>\n<script>setTimeout', 1)
for out in sys.argv[1:]:
    io.open(out, "w", encoding="utf-8", newline="\n").write(s)
    print("wrote", out, len(s))
