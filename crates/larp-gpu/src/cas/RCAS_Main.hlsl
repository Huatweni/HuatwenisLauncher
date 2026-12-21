// AMD FidelityFX Robust Contrast Adaptive Sharpening (RCAS), sharpen-only
// compute pass on DLSS's output. The FsrRcasF algorithm (FidelityFX FSR 1,
// MIT) with FSR_RCAS_DENOISE on: a 5-tap cross, a lobe limited so no pixel
// rings past its neighbours, damped where the cross looks like noise.
// Same root constants as CAS_Main.hlsl; kSharpness carries RCAS's `con`
// (exp2(-stops)), computed on the host from the layer's strength.

cbuffer RcasConfig : register(b0)
{
    uint kWidth;
    uint kHeight;
    float kSharpness;
    uint kHdrMode;
    // LARP_SPEC_CLAMP: perceptual margin an isolated pixel may stand above
    // its brightest cross neighbour (0 = off). Tames headlight speckles and
    // specular fireflies before RCAS would sharpen them further.
    float kSpecMargin;
    // LARP_YELLOW_CAST: 0..1 luma-preserving shift of yellow towards neutral.
    float kYellow;
};

Texture2D<float4> in_texture : register(t0);
RWTexture2D<float4> out_texture : register(u0);

static const float RCAS_FP16_MAX = 65504.0f;
static const float RCAS_HDR_U_MAX = 0.9961081f;
// FSR_RCAS_LIMIT: 0.25 - 1/16.
static const float RCAS_LIMIT = 0.1875f;

float3 RcasSanitize(float3 c)
{
    float3 f = float3(isfinite(c.x) ? c.x : 0.0f, isfinite(c.y) ? c.y : 0.0f, isfinite(c.z) ? c.z : 0.0f);
#if RCAS_HDR_MODE == 1
    return clamp(f, 0.0f, RCAS_FP16_MAX);
#else
    return saturate(f);
#endif
}

float3 RcasIn(float3 c)
{
    float3 s = RcasSanitize(c);
#if RCAS_HDR_MODE == 1
    float3 r = sqrt(max(s, 0.0f));
    return r / (1.0f + r);
#else
    return s;
#endif
}

float3 RcasOut(float3 u)
{
#if RCAS_HDR_MODE == 1
    float3 c = clamp(u, 0.0f, RCAS_HDR_U_MAX);
    float3 s = c / max(1.0f - c, 1e-4f);
    return min(s * s, RCAS_FP16_MAX);
#else
    return saturate(u);
#endif
}

float3 RcasLoad(int2 coord, int2 maxCoord)
{
    return RcasIn(in_texture.Load(int3(clamp(coord, int2(0, 0), maxCoord), 0)).rgb);
}

float RcasLuma(float3 c)
{
    return c.b * 0.5f + (c.r * 0.5f + c.g);
}

// Isolated-speckle clamp: a pixel brighter than all four cross neighbours
// by more than the margin is pulled down to that limit. Lines and edges keep
// a bright neighbour along them, so only lone dots are touched.
float3 RcasSpecClamp(float3 e, float3 mx4, float margin)
{
    return margin > 0.0f ? min(e, mx4 + margin) : e;
}

// Yellow-cast reduction on the linear output: the part of red and green
// above blue moves towards blue, then luma (Rec. 709) is restored.
float3 RcasYellow(float3 c, float amount)
{
    if (!(amount > 0.0f))
    {
        return c;
    }
    float y = max(min(c.r, c.g) - c.b, 0.0f) * saturate(amount) * 0.5f;
    float3 s = c + float3(-0.5f * y, -0.5f * y, y);
    const float3 w = float3(0.2126f, 0.7152f, 0.0722f);
    float before = dot(c, w);
    float after = dot(s, w);
    s *= after > 1e-6f ? before / after : 1.0f;
    return max(s, 0.0f);
}

[numthreads(8, 8, 1)]
void main(uint3 dispatchThreadId : SV_DispatchThreadID)
{
    if (dispatchThreadId.x >= kWidth || dispatchThreadId.y >= kHeight)
    {
        return;
    }
    int2 pos = int2(dispatchThreadId.xy);
    int2 maxCoord = int2((int)kWidth - 1, (int)kHeight - 1);
    float4 centerRaw = in_texture.Load(int3(pos, 0));
    float con = kSharpness;
    bool extras = kSpecMargin > 0.0f || kYellow > 0.0f;
    if (!(con > 0.0f) && !extras)
    {
        out_texture[pos] = centerRaw;
        return;
    }

    //   b
    // d e f
    //   h
    float3 b = RcasLoad(pos + int2(0, -1), maxCoord);
    float3 d = RcasLoad(pos + int2(-1, 0), maxCoord);
    float3 e = RcasIn(centerRaw.rgb);
    float3 f = RcasLoad(pos + int2(1, 0), maxCoord);
    float3 h = RcasLoad(pos + int2(0, 1), maxCoord);
    e = RcasSpecClamp(e, max(max(b, d), max(f, h)), kSpecMargin);
    if (!(con > 0.0f))
    {
        out_texture[pos] = float4(RcasYellow(RcasOut(e), kYellow), centerRaw.a);
        return;
    }

    // Noise detection (FSR_RCAS_DENOISE).
    float bL = RcasLuma(b), dL = RcasLuma(d), eL = RcasLuma(e), fL = RcasLuma(f), hL = RcasLuma(h);
    float nz = 0.25f * (bL + dL + fL + hL) - eL;
    float range = max(max(max(bL, dL), max(eL, fL)), hL) - min(min(min(bL, dL), min(eL, fL)), hL);
    nz = saturate(abs(nz) * rcp(max(range, 1e-6f)));
    nz = -0.5f * nz + 1.0f;

    // Min and max of the ring, and the lobe that keeps the result inside them.
    float3 mn4 = min(min(b, d), min(f, h));
    float3 mx4 = max(max(b, d), max(f, h));
    float3 hitMin = min(mn4, e) * rcp(max(4.0f * mx4, 1e-6f));
    float3 hitMax = (1.0f - max(mx4, e)) * rcp(min(4.0f * mn4 - 4.0f, -1e-6f));
    float3 lobeRGB = max(-hitMin, hitMax);
    float lobe = max(-RCAS_LIMIT, min(max(max(lobeRGB.r, lobeRGB.g), lobeRGB.b), 0.0f)) * con;
    lobe *= nz;

    float rcpL = rcp(4.0f * lobe + 1.0f);
    float3 outU = ((b + d + f + h) * lobe + e) * rcpL;
    // A negative lobe can amplify the isolated highlight again, especially
    // before the nonlinear HDR expansion. Preserve the same perceptual cap.
    outU = RcasSpecClamp(outU, mx4, kSpecMargin);
    out_texture[pos] = float4(RcasYellow(RcasOut(outU), kYellow), centerRaw.a);
}
