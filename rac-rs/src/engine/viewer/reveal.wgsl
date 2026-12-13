// Assembly stage. Rendered with the inventory textures and the live depth buffer.
@vertex fn vs_up(@location(0) p:vec3f,@location(1) uv:vec2f,@location(2) n:vec3f,@location(3) c:vec4f,@location(4) l:vec4f) -> VOut {
    var o:VOut;
    o.pos=vec4f(p,1.0); o.uv=uv; o.n=n; o.c=c; o.l=l; o.w=vec3f(p.x*l.y,p.y,0.0);
    return o;
}
fn up_fade(t:f32)->f32 {return smoothstep(0.0,0.21,t)*(1.0-smoothstep(5.48,5.85,t));}
fn up_bell(x:f32)->f32 {return exp(-x*x);}
fn up_flash(t:f32)->f32 {
    return up_bell((t-3.49)*13.0)+0.43*up_bell((t-2.66)*18.0)+0.21*up_bell((t-0.69)*22.0);
}
fn up_hash(v:vec2f)->f32 {
    var q=fract(vec3f(v.xyx)*vec3f(0.1031,0.1030,0.0973));
    q+=dot(q,q.yzx+33.33);
    return fract((q.x+q.y)*q.z);
}
fn up_noise(p:vec2f)->f32 {
    let v=floor(p); let f=fract(p); let u=f*f*(3.0-2.0*f);
    return mix(mix(up_hash(v),up_hash(v+vec2f(1,0)),u.x),mix(up_hash(v+vec2f(0,1)),up_hash(v+1.0),u.x),u.y);
}
fn up_embers(p:vec2f,t:f32,k:f32)->f32 {
    let st=p*k-vec2f(0.34,0.73)*t;
    let id=floor(st);
    let s=up_hash(id);
    let r=fract(st)-0.25-0.5*vec2f(s,up_hash(id+71.0));
    let flicker=0.55+0.45*cos(32.0*s+t*4.8);
    let l=length(r*vec2f(1.0,0.68));
    return step(0.58,s)*flicker*(up_bell(l*29.0)+0.28*exp(-l*10.0));
}
fn up_inspect(t:f32)->f32{
    return smoothstep(0.20,0.50,t)*(1.0-smoothstep(3.21,3.54,t));
}
// The menu art in modern.rs is premultiplied. Keep that representation
// until the last composite, including the translucent glows on the rim.
fn up_over(front:vec4f,back:vec4f)->vec4f {
    return front+back*(1.0-front.a);
}
fn up_art(i:VOut,origin:vec2f,size:vec2f,xy:vec2f)->vec4f {
    let uv=(origin+clamp(xy,vec2f(0.5),size-0.5))/vec2f(2048.0,1024.0);
    let sampleColor=textureSample(tex, samp, uv);
    let edge=min(xy,size-xy);
    return sampleColor*step(0.0,min(edge.x,edge.y));
}
fn up_frame(i:VOut)->vec4f {
    let p=i.w.xy; let aspect=i.l.y;
    // Match skin2::frame at 1440 design pixels. Preserve the 380px corners
    // and extend the central steel strips to the live viewport edges.
    let margin=(vec2f(aspect,1.0)-abs(p))*720.0;
    let mid=max(vec2f(1.0),vec2f(aspect,1.0)*720.0-380.0);
    let xy=min(margin,vec2f(380.0))+8.0*max(margin-380.0,vec2f(0.0))/mid;
    let top=p.y>0.0;
    let rim=up_art(i,vec2f(select(1112.0,720.0,top),152.0),vec2f(388.0),vec2f(xy.x,select(388.0-xy.y,xy.y,top)));
    let cap=up_art(i,vec2f(select(1328.0,720.0,top),552.0),vec2f(600.0,90.0),vec2f(300.0+p.x*720.0,margin.y));
    return up_over(cap,rim);
}
fn up_panel(i:VOut,local:vec2f,size:vec2f)->vec4f {
    // SidePanel mip 1 has 84.5px corners and an 8px stretchable centre.
    let border=min(0.065,size.x*0.25);
    let edge=min(local,size-local);
    let inset=min(edge,vec2f(border))*(84.5/border)+8.0*max(edge-border,vec2f(0.0))/(size-2.0*border);
    let xy=select(inset,vec2f(177.0)-inset,local>0.5*size);
    let plate=up_art(i,vec2f(1512.0,152.0),vec2f(177.0),xy);
    let badgeCentre=vec2f(size.x*0.121875,size.y*0.5);
    let badgeSize=min(0.146,size.x*0.20);
    let badge=up_art(i,vec2f(1704.0,152.0),vec2f(128.0),64.0+(local-badgeCentre)*(128.0/badgeSize));
    return up_over(badge,plate);
}
fn up_paper(p:vec2f,t:f32)->vec3f {
    let cell=abs(fract(p*10.0+0.5)-0.5);
    let grid=1.0-smoothstep(0.001,0.013,min(cell.x,cell.y));
    let plus=step(max(cell.x,cell.y),0.033)*step(min(cell.x,cell.y),0.009);
    return up_inspect(t)*(vec3f(0.005,0.043,0.069)+vec3f(0.19,0.82,1.0)*(0.066*grid+0.084*plus));
}
fn up_route(p:vec2f,a:vec2f,b:vec2f)->f32 {
    let h=b-a;
    return length(p-a-h*clamp(dot(p-a,h)/max(0.000001,dot(h,h)),0.0,1.0));
}
fn up_write(t:f32,idx:f32)->f32{
    let start=0.32+0.155*idx;
    return smoothstep(start,start+0.28,t)*up_inspect(t);
}
fn up_pointer(p:vec2f,end:vec2f,outer:vec2f,t:f32,idx:f32)->vec2f {
    let a=up_write(t,idx);
    let elbow=outer*vec2f(0.80,1.0);
    let stop=mix(elbow,end,a);
    let d=min(up_route(p,outer,elbow),up_route(p,elbow,stop));
    let r=length(p-end);
    let sight=(1.0-smoothstep(0.001,0.004,abs(r-0.017)))+(1.0-smoothstep(0.004,0.008,r));
    let wire=(1.0-smoothstep(0.0007,0.0031,d))*smoothstep(0.016,0.023,r);
    let focus=smoothstep(0.83,1.0,a);
    let inview=1.0-smoothstep(0.81,0.9,abs(end.y));
    return vec2f(0.83*wire*a,sight*focus)*inview;
}
fn up_notes(i:VOut)->vec4f {
    let p=i.w.xy; let t=i.l.x;
    let aspect=min(i.l.y,1.92);
    let column=aspect*0.522;
    let reach=aspect*0.406;
    let right=p.x>0.0;
    let row=select(2.0,0.0,p.y>0.0)+select(0.0,1.0,right);
    let axis=select(-0.49,0.49,p.y>0.0);
    let local=p.y-axis;
    let u=(p.x-select(-column-reach,column,right))/reach;
    let v=0.5-local/0.173;
    let atlas=(vec2f(clamp(u,0.001,0.999)*639.0,152.0+128.0*row+clamp(v,0.001,0.999)*127.0)+0.5)/vec2f(2048.0,1024.0);
    let mark=textureSample(tex, samp, atlas);
    let reveal=up_write(t,row);
    let bounds=step(0.0,min(u,v))*step(max(u,v),1.0);
    // The title and leader arrive together. Type the detail on its own
    // clock using the original glyph order, including spaces and kerning.
    let age=t-(0.51+0.155*row);
    let keys=age*30.0;
    let count=clamp(floor(keys),0.0,31.0);
    let lookup=(vec2f(672.0+count,152.0+128.0*row)+0.5)/vec2f(2048.0,1024.0);
    let pen=round(textureSample(tex, samp, lookup).rgb*255.0);
    let detail=v>0.5 && u>0.21;
    let ordinal=clamp(round(mark.r*32.0/max(mark.a,0.0039)),1.0,31.0);
    let visible=select(1.0,max(step(ordinal,count),step(pen.b,count)),detail);
    let alpha=mark.a*bounds*reveal*visible;
    let ink=select(mark.rgb,vec3f(mark.g*(201.0/215.0),mark.gb),detail);
    let fresh=select(0.0,1.0-smoothstep(0.0,2.1,keys-ordinal),detail);
    let textColor=mix(ink,vec3f(0.93,1.0,1.0),fresh*0.68);
    // A slim amber caret follows the pen, then fades after the final key.
    let penX=pen.r+256.0*pen.g+4.0;
    let caretX=1.0-smoothstep(1.6,3.4,abs(u*639.0-penX));
    let caretY=1.0-smoothstep(14.0,16.0,abs(v*127.0-92.0));
    let caret=caretX*caretY*reveal*bounds*smoothstep(-0.06,0.0,age)*(1.0-smoothstep(1.6,5.1,keys-pen.b));
    let plate=up_panel(i,vec2f(u*reach,0.104-local),vec2f(reach,0.208));
    let d0=up_pointer(p,i.c.xy,vec2f(-column,0.49),t,0.0);
    let d1=up_pointer(p,i.c.zw,vec2f(column,0.49),t,1.0);
    let d2=up_pointer(p,i.n.xy,vec2f(-column,-0.49),t,2.0);
    let d3=up_pointer(p,i.uv,vec2f(column,-0.49),t,3.0);
    let d=max(max(d0,d1),max(d2,d3));
    let gold=vec3f(1.0,0.784,0.27);
    let lineColor=mix(vec3f(0.35,0.88,1.0),gold,d.y);
    let wire=vec4f(lineColor,1.0)*max(d.x,d.y);
    let labels=up_over(vec4f(gold,1.0)*caret,vec4f(textColor,1.0)*alpha);
    let panel=up_over(labels,plate*reveal);
    let layers=up_over(panel,wire);
    return vec4f(layers.rgb/max(0.00001,layers.a),layers.a);
}
@fragment fn fs_up_back(i:VOut)->@location(0) vec4f {
    let p=i.w.xy; let t=i.l.x;
    let q=p-vec2f(0.0,0.14);
    let shaft=vec2f(p.x+0.48*p.y-0.08*t,p.y-0.09*t);
    let rays=up_noise(shaft*vec2f(6.7,0.65))+0.41*up_noise(shaft*vec2f(29.0,1.1));
    let mist=0.25+0.45*up_noise(shaft*3.0)+0.21*up_noise(shaft*7.0)+0.09*up_noise(shaft*20.0);
    let halo=exp(-dot(q,q)*1.78);
    let key=vec3f(0.06,0.44,0.63)*(0.58+0.55*rays)*exp(-1.4*length(p-vec2f(-0.49,0.7)));
    let fill=vec3f(0.78,0.23,0.062)*exp(-1.85*length(p-vec2f(0.71,0.12)));
    let dust=up_embers(q,t,11.0)+0.53*up_embers(q,t*0.68,5.5);
    let rim=vec3f(0.09,0.40,0.61)*halo*(0.39+0.29*rays+up_flash(t));
    let fog=vec3f(0.009,0.019,0.046)+(key+fill+rim)*mist*1.28;
    let ember=mix(vec3f(0.22,0.82,1.0),vec3f(1.0,0.51,0.13),smoothstep(-0.5,0.3,p.x));
    let vignette=1.0-0.68*smoothstep(0.54,1.31,length(p*vec2f(0.62,1.0)));
    let grain=(up_hash(floor(i.pos.xy))-0.5)*0.018;
    return vec4f((fog+ember*dust)*vignette+grain+up_paper(p,t),up_fade(t));
}
fn up_paint(id:i32,raw:vec3f)->vec3f {
    switch id {
        case 1:{return vec3f(0.105,0.14,0.19);}
        case 2:{return vec3f(0.32,0.405,0.49);}
        case 3:{return vec3f(0.69,0.77,0.8);}
        case 4:{return vec3f(1.0,0.32,0.047);}
        case 5:{return vec3f(1.0,0.62,0.115);}
        case 6:{return vec3f(0.032,0.046,0.062);}
        case 7:{return vec3f(0.0,0.42,0.55);}
        case 8:{return vec3f(1.0,0.89,0.59);}
        default:{return raw;}
    }
}
@fragment fn fs_up_model(i:VOut)->@location(0) vec4f {
    let t=i.l.x; let p=i.w.xy;
    let raw=textureSample(tex, samp, i.uv).rgb;
    let id=i32(i.l.z+0.5);
    let eye=normalize(vec3f(-p*0.20,-1.0));
    let norm=normalize(i.n+vec3f(0.00001));
    let n=select(-norm,norm,dot(norm,eye)>=0.0);
    let refdir=reflect(-eye,n);
    let fres=pow(max(0.0,1.0-dot(n,eye)),3.0);
    let uv=i.c.xy+i.c.z*vec2f(0.32,0.71);
    let brush=up_noise(uv*vec2f(83.0,1700.0))-0.5;
    let paint=up_paint(id,raw)*(1.0+brush*0.105);
    let metal=select(0.46,1.0,id==1 || id==2 || id==3 || id==5);
    let key=max(0.0,dot(n,normalize(vec3f(-0.51,0.82,-0.58))));
    let cool=max(0.0,dot(n,normalize(vec3f(-0.87,0.21,0.47))));
    let warm=max(0.0,dot(n,normalize(vec3f(0.86,0.24,0.52))));
    let stripe=refdir.y+0.27*refdir.x+0.16*p.x;
    let overhead=up_bell((stripe-0.74)*5.7)+0.62*up_bell((stripe-0.53)*25.0);
    let bounce=up_bell((stripe+0.64)*9.6);
    let spec=pow(max(dot(n,normalize(eye+vec3f(-0.62,0.70,-0.31))),0.0),36.0);
    let sweep=up_bell((p.x-0.36*p.y+1.43-(t-3.56)*2.46)*6.0);
    let cyan=vec3f(0.23,0.76,1.0); let gold=vec3f(1.0,0.44,0.09);
    let kick=up_flash(t);
    let light=vec3f(0.36,0.41,0.50)+key*0.83+0.12*n.y+kick*0.52;
    let side=cyan*(cool*0.47+fres*0.48)+gold*warm*0.83;
    let refl=(0.45*overhead+0.54*spec+0.21*sweep)*vec3f(0.96,0.98,1.0)+cyan*bounce*0.24;
    let shade=smoothstep(0.04,0.22,length(i.c.yz));
    let occlusion=select(1.0,0.68+0.32*shade,i.c.x>0.38 && i.c.x<0.63);
    var rgb=(paint*light+side*(0.44+metal*0.61)+refl*metal)*occlusion;
    let power=smoothstep(0.56,1.56,t)+kick*0.5;
    if id==7 {rgb=mix(paint*0.42,vec3f(0.23+0.46*kick,0.985,1.0),power);}
    if id==8 {rgb=vec3f(1.0,0.99,0.89)*power;}
    // The projected scanner traverses the actual moving surfaces. The grid
    // stays in model space so the camera orbit reveals depth.
    let scan=p.x-0.18*p.y+1.32-2.64*smoothstep(0.13,1.42,t);
    let coord=i.c.xyz*18.0;
    let rate=fwidth(coord);
    let grid=abs(fract(coord+0.5)-0.5)/max(rate,vec3f(0.0001))+select(vec3f(0.0),vec3f(2.0),rate<vec3f(0.00001));
    let wire=1.0-smoothstep(0.0,1.24,min(min(grid.x,grid.y),grid.z));
    let wave=0.07*cos(p.y*730.0);
    let blueprint=vec3f(0.012,0.19,0.30)*(0.77+key+wave)+vec3f(0.15,0.83,1.0)*(0.60*wire+0.72*fres)+0.13*rgb;
    let trace=vec3f(0.49,0.95,1.0)*(exp(-abs(scan)*36.0)+0.28*exp(-abs(scan)*9.0));
    rgb=mix(rgb,blueprint,smoothstep(-0.02,0.02,scan))+trace;
    let seal=up_bell((p.x+0.18*p.y-1.11+(t-3.13)*3.95)*10.0);
    rgb+=vec3f(0.18,0.68,0.94)*seal*(0.29+0.67*wire+0.46*fres);
    let ignition=smoothstep(0.04,0.37,t);
    return vec4f(rgb*(0.56+ignition*0.44),up_fade(t)*ignition);
}
// Ballistic arcs from the two hard stops, with individual falloff and length.
fn up_shower(pos:vec2f,age:f32)->f32 {
    if age<0.0 || age>1.17 {return 0.0;}
    let p=pos+vec2f(0.0,age*age*0.86);
    let radius=length(p);
    let sector=atan2(p.y,p.x+0.00001)*14.96;
    let id=floor(sector);
    let seed=up_hash(vec2f(id,11.0));
    let offset=(fract(sector)-0.25-0.5*seed)*radius;
    let travel=radius-0.23-age*(0.6+seed*3.32);
    let s=up_bell(travel*21.0);
    return s*(up_bell(offset*21.0)+0.23*up_bell(offset*5.0))*(1.0-smoothstep(0.14,1.14,age));
}
@fragment fn fs_up_front(i:VOut)->@location(0) vec4f {
    let t=i.l.x; let p=i.w.xy;
    let gold=vec3f(1.0,0.784,0.27);
    let q=p-vec2f(0.0,0.14);
    let kick=up_flash(t);
    let sparks=up_shower(q,t-3.46)+0.67*up_shower(p-vec2f(0.46,0.07),t-2.64);
    let halo=exp(-dot(q,q)*1.48);
    let flare=kick*(0.38*halo+0.51*exp(-abs(q.y+0.03*q.x)*56.0));
    let scanline=p.x-0.18*p.y+1.32-2.64*smoothstep(0.13,1.42,t);
    let scanGate=smoothstep(0.24,0.54,t)*(1.0-smoothstep(1.05,1.37,t))*(1.0-smoothstep(0.48,0.87,abs(p.y)));
    let beam=scanGate*(0.54*up_bell(scanline*255.0)+0.16*exp(-abs(scanline)*24.0));
    let burst=mix(vec3f(0.55,0.98,1.0),gold,min(sparks*2.0,1.0));
    let top=p.y>0.0;
    let intro=select(3.71,3.54,top);
    let open=smoothstep(intro,intro+0.32,t);
    let uv=vec2f(0.5+0.25*p.x,0.5-0.5*p.y)+vec2f(0.0,select(-0.034,0.025,top)*(1.0-open));
    let textel=textureSample(tex, samp, uv);
    let shadow=textureSample(tex, samp, uv-vec2f(0.001,0.007)).a;
    let y=abs(p.y-0.789);
    let x=abs(p.x)-0.594-0.18*(1.0-open);
    let wings=step(y,0.0025)*step(0.06,x)*step(x,0.46)*(1.0-smoothstep(0.09,0.46,x));
    let arrows=step(y,0.024)*step(min(abs(x+y*0.68),abs(x+y*0.68-0.038)),0.009);
    let rail=step(abs(p.y+0.862),0.006)*step(abs(p.x),0.34)*step(0.058,fract((p.x+0.34)/0.136))*smoothstep(3.93,4.11,t);
    let fill=step(p.x+0.34,0.136*mix(i.l.z,i.l.w,smoothstep(4.05,4.38,t)));
    let mark=max(rail,max(wings,arrows));
    let tint=select(gold,mix(vec3f(0.16,0.39,0.50),gold,fill),rail>0.0);
    let shine=up_bell((p.x-0.32*p.y+1.23-(t-4.0)*2.22)*8.0);
    let opacity=open*(1.0-smoothstep(5.30,5.61,t))*select(1.0,0.0,uv.y>0.14 && uv.y<0.665);
    let ink=mix(mix(vec3f(0.006,0.019,0.04),textel.rgb+0.3*shine,textel.a),tint,mark);
    let a=max(max(shadow*0.84,textel.a),mark)*opacity;
    let notes=up_notes(i);
    let normal=max(a,min(1.0,sparks+flare+beam));
    let base=vec4f(mix(burst,ink,a),1.0)*normal;
    let art=up_over(vec4f(notes.rgb,1.0)*notes.a,base);
    let result=up_over(up_frame(i),art);
    return vec4f(result.rgb/max(0.00001,result.a),up_fade(t)*result.a);
}
