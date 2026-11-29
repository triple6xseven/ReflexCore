// Inverse projection of a twisted annular strip. Each sample returns eye-space
// depth for compositing intersections between planes. Output is premultiplied.
float phase : register(c0);
float profile : register(c1);
float4 accent : register(c2);
float4 reflection : register(c3);
float intensity : register(c4);
struct Layer { float4 rgba; float z; };

Layer orbit(float2 p,float2 axes,float angle,float seed,float3 hue)
{
    float s,c;
    sincos(angle,s,c);
    float2 q=float2(c*p.x+s*p.y,-s*p.x+c*p.y)/axes;
    float r=max(length(q),.001);
    float2 n=q/r;
    float t=phase*.21+seed;
    float2 twist=float2(cos(t),sin(t));
    float bend=(n.x*n.x-n.y*n.y)*twist.x+2*n.x*n.y*twist.y;
    // The two boundaries exchange sides as the fabric twists through the
    // plane of view. The fan of longitudinal fibres converges at the fold.
    float width=.10+.19*bend+.035*n.x;
    float u=(r-1-.065*bend)/(sign(width+.00001)*max(abs(width),.012));
    float depth=n.y*sqrt(saturate(1-axes.y*axes.y/(axes.x*axes.x)));
    float aa=clamp(fwidth(u),.025,.24);
    float face=saturate((1-abs(u))/aa+.5);
    float gloss=saturate(dot(n,float2(.86,-.50))*.5+.5);
    float crest=exp2(-abs(u-.97)/max(.025,aa*.82));
    float fold=exp2(-3*abs(u+.27+.55*bend));
    float threadPhase=u*21+4*bend;
    float thread=(.5+.5*cos(threadPhase))*saturate(1-fwidth(threadPhase)*.23);
    float halo=exp2(-3.8*abs(u-.88));
    float glint=pow(gloss,16);
    float strength=face*(.075+.19*fold+.16*pow(thread,3)+crest*(.28+.58*gloss))+.13*halo*gloss;
    strength*=.74+.30*depth+.58*glint;
    float3 silk=lerp(hue, float3(.84,1,1), saturate(crest*.67+glint*.7));
    float alpha=saturate(strength*intensity);
    Layer layer;
    layer.rgba=float4(silk*alpha,alpha);
    layer.z=depth+u*.08*bend;
    return layer;
}
void order(inout Layer a,inout Layer b) { if(a.z>b.z){Layer temp=a;a=b;b=temp;} }
float4 main(float2 uv:TEXCOORD0):COLOR
{
    float2 p=(uv-.5)*float2(2.32,1.39);
    float wobble=sin(phase*.22);
    Layer a=orbit(p,float2(.95,.315),-.08,.2,lerp(reflection.rgb,float3(.48,.43,.93),.48));
    Layer b=orbit(p,float2(.76,.30),.32+.07*wobble,2.5,accent.rgb);
    Layer c=orbit(p,float2(.54,.41),-1.05+.06*cos(phase*.19),4.1,lerp(reflection.rgb,float3(.50,.43,.96),.25));
    order(a,b);order(b,c);order(a,b);
    float overlap=max(a.rgba.a*max(b.rgba.a,c.rgba.a),b.rgba.a*c.rgba.a);
    float4 layers=c.rgba+(1-c.rgba.a)*(b.rgba+(1-b.rgba.a)*a.rgba);
    float2 hot=(p-float2(.47,-.21))*float2(8,11);
    float2 cold=(p-float2(-.59,.16))*float2(7,10);
    float halo=.31*exp2(-dot(hot,hot))+.22*exp2(-dot(cold,cold))+.12*exp2(-dot(p,p)*14);
    float sparkle=saturate(overlap*1.3);
    layers.rgb=lerp(layers.rgb,layers.a*float3(.81,1,.99),sparkle);
    // Warm and cool caustics sit at textile crossings, including the halo
    // outside the surface. Their motion follows the planes' slow precession.
    float2 star=(p-float2(.39+.04*wobble,-.28))*float2(19,24);
    float2 star2=(p-float2(.68,.19+.03*wobble))*float2(18,23);
    float shine=.55*exp2(-dot(star,star))+.43*exp2(-dot(star2,star2));
    layers=layers+(1-layers.a)*float4(float3(.54,1,.92)*shine,shine);
    return layers+(1-layers.a)*float4(accent.rgb*halo,halo);
}
