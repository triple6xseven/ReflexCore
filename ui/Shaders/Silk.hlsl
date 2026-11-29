// Coordinates describe a continuous sheet; the shoulders stay apart through every phase.
float phase : register(c0);
float profile : register(c1);
float4 accent : register(c2);
float4 reflection : register(c3);
float intensity : register(c4);

float4 fabric(float2 uv, float offset, float3 hue)
{
    float x = uv.x;
    float t = phase * .23 + offset;
    float sweep = x * (profile < .5 ? 7.1 : (profile>1.5?4.9:5.8));
    float crest = .5 + .21 * sin(sweep + .63*sin(t)) + .085*sin(1.7*sweep-t*.65+offset);
    crest+=.115*sin(sweep*.64+t*.3+offset*2.2);
    float breadth = (profile<.5 ? .32 : .25) + .07 * sin(sweep - t*.6 + offset);
    float u = (uv.y-crest)/breadth;
    float rim = abs(u);
    float face = (1-smoothstep(1-max(.025,fwidth(u)),1+max(.025,fwidth(u)),rim));
    float strand=46*u + 1.4*sin(sweep + 3*u);
    float filament=(.5+.5*cos(strand))*saturate(1-fwidth(strand)*.22);
    float light = .5+.5*cos(sweep-t+offset-1.2);
    float edge = exp2(-abs(u-.94)/clamp(fwidth(u),.018,.13));
    float fold = exp2(-4*abs(u+.28-.42*cos(sweep-t)));
    float bloom = exp2(-5*abs(u-.84));
    float energy = face*(.085+.31*fold+.10*pow(filament,4)*light+.58*edge*light)+.12*bloom*light;
    float pool=.26+.74*pow(.5+.5*cos(uv.x*8.8-t*.49-4.4),2);
    energy*=profile<.5?(.56+.44*pool):1;
    hue=lerp(hue,reflection.rgb,smoothstep(.48,.93,x)*.62);
    float3 color = lerp(hue, float3(.79,1,.98), edge*light*.85);
    float alpha = saturate(energy*intensity);
    return float4(color*alpha, alpha);
}

float4 main(float2 uv : TEXCOORD0) : COLOR
{
    float4 rear=fabric(uv,1.9,lerp(reflection.rgb,float3(.45,.32,.92),.38));
    float4 front=fabric(uv,.16,accent.rgb);
    float fade=smoothstep(0,.16,uv.y)*smoothstep(0,.16,1-uv.y);
    return (front+rear*(1-front.a))*fade;
}
