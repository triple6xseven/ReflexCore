// Broad environmental irradiance. Local silk carries the high frequencies.
float phase : register(c0);
float profile : register(c1);
float4 accent : register(c2);
float4 reflection : register(c3);
float intensity : register(c4);
float4 main(float2 uv:TEXCOORD0):COLOR
{
    float t=phase*.18;
    float2 drift=float2(.11*sin(t),.09*cos(t*.81));
    float2 a=(uv-float2(.29,.19)-drift)*float2(1.7,2.1);
    float2 b=(uv-float2(.82,.81)+drift)*float2(1.8,1.42);
    float edge=uv.y-.39-.25*sin(uv.x*6.6+.65*cos(t));
    float fold=exp2(-26*edge*edge);
    float green=.23*exp2(-dot(a,a)*4)+.11*fold*saturate(1.1-uv.x);
    float blue=.25*exp2(-dot(b,b)*3);
    float violet=.09*exp2(-18*abs(edge+.16));
    float alpha=(green+blue+violet)*intensity*.7;
    return float4((accent.rgb*green+reflection.rgb*blue+float3(.39,.25,.73)*violet)*intensity*.7,alpha);
}
