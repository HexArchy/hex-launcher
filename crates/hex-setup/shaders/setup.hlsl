// The picture of the setup: a dark room, light through a stack of hexagonal openings, dust in it, and the Hex mark as five pieces of
// glass. Everything is linear light until final_ps. Lengths are in halves of the window's height, y up, the middle of the window is 0.

cbuffer Frame : register(b0) {
    float2 res; float time; float aspect;
    float2 centre; float ring; float energy;
    float pulse; float pulse_r; float flood; float travel;
    float4 tint;
    float gather; float dust; float frame; float fade;
    float sweep; float seed_light; float2 words;   // words: how much stands on the left, how much below the mark
    float4x4 view;
    float4x4 piece_m[5];
    float4 piece_p[5];      // lit, alpha, flash, -
    float4 colour[5];
};
Texture2D tex : register(t0);
SamplerState smp : register(s0);

struct Full { float4 pos : SV_Position; float2 uv : TEXCOORD0; };
Full full_vs(uint id : SV_VertexID) {
    Full o;
    o.uv = float2((id << 1) & 2, id & 2);
    o.pos = float4(o.uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}
float2 place(float2 uv) { return (uv * 2 - 1) * float2(aspect, -1); }

float hash1(float3 p) { p = frac(p * .1031); p += dot(p, p.zyx + 31.32); return frac((p.x + p.y) * p.z); }
float noise(float3 p) {
    float3 i = floor(p), f = frac(p);
    f = f * f * (3 - 2 * f);
    float4 a = float4(hash1(i), hash1(i + float3(1, 0, 0)), hash1(i + float3(0, 1, 0)), hash1(i + float3(1, 1, 0)));
    float4 b = float4(hash1(i + float3(0, 0, 1)), hash1(i + float3(1, 0, 1)), hash1(i + float3(0, 1, 1)), hash1(i + float3(1, 1, 1)));
    float4 c = lerp(a, b, f.z);
    float2 d = lerp(c.xz, c.yw, f.x);
    return lerp(d.x, d.y, f.y);
}
// 1 on the outline of the mark (corner on top), 0 in the middle
float hexd(float2 q) { q = abs(q); return max(q.x, q.x * .5 + q.y * .8660254) / .8660254; }

// the colours of the mark around it, each on the side of its piece; mixed in the middle, where there is no side
float3 around(float2 q) {
    static const float2 D[5] = { float2(0, 1), float2(1, 0), float2(.5, -.87), float2(-.5, -.87), float2(-1, 0) };
    float2 d = q / (.55 + length(q));
    float3 c = 0; float s = 0;
    [unroll] for (int k = 0; k < 5; k++) { float w = exp(3.2 * dot(d, D[k])); c += colour[k].rgb * w; s += w; }
    return c / s;
}
// a hint of colour that wanders slowly from piece to piece while the mark is still clear glass
float hint(int k) { float a = .5 + .5 * sin(time * .42 - k * 1.2566); return .42 + .72 * a * a; }

float4 space_ps(Full i) : SV_Target {
    float2 p = place(i.uv);
    float2 q = (p - centre) / ring;
    float len = length(q);
    float2 dir = q / max(len, 1e-3);

    float3 cold = float3(.52, .68, 1.0), warm = float3(1.0, .985, .965);
    // words stand on the left when the mark stands on the right: it is quieter there
    // no edge of an opening may cross them, so the openings end before the words begin
    float quiet = lerp(1, smoothstep(-.02, .50, p.x), words.x) * lerp(1, smoothstep(-.16, .22, p.y), words.y);
    float3 near = around(q);
    float3 col = float3(.00055, .00075, .0013) + float3(.0010, .0014, .0026) * smoothstep(1.1, -1.2, p.y) * energy;

    // the light behind the mark: a small bright heart and a wide, weak breath around it
    col += (exp(-len * 1.55) * .034 + exp(-len * .52) * .0125) * energy * lerp(cold, warm, exp(-len * 1.2) * .3);
    // colour comes through the glass and hangs in the air around it, brighter here and there, and slowly somewhere else
    float h = hexd(q);
    float haze = noise(float3(q * .85 + float2(time * .021, -time * .013), time * .045));
    float ringed = exp(-abs(h - 1.02) * 2.3) * .064 + exp(-len * .62) * .020;
    col += near * ringed * (.35 + 1.30 * smoothstep(.25, .85, haze)) * energy * (1 - .75 * saturate(tint.a)) * lerp(1, .25, words.y);
    // two broad shafts of light from above, far behind
    float2 s = float2(p.x - centre.x + p.y * .42, p.y);
    float shaft = exp(-pow((s.x - .52 - .05 * sin(time * .07)) * 2.3, 2)) + .7 * exp(-pow((s.x + .38 + .06 * sin(time * .05 + 2)) * 3.4, 2));
    col += shaft * smoothstep(-1.15, 1.2, p.y) * smoothstep(-.9, .5, p.x - centre.x + 1 - words.x) * .0062 * (.6 + .8 * noise(float3(s.x * 5, p.y * .6, time * .08))) * energy * lerp(cold, near * 1.6, .45);

    // openings, one behind the other; `travel` moves through them. Light falls on a part of each edge only
    float k = frac(travel);
    [loop] for (int n = 0; n < 7; n++) {
        float t = (n + k) / 7;
        float r = 1.50 * pow(1.52, n + k);
        float e = (h - r) / r;
        float seed = n - floor(travel);
        float lit = noise(float3(dir * 1.05 + seed * 5.3, time * .06 + seed));
        lit = smoothstep(.40, .88, lit);
        float inside = exp(min(e, 0) * 6.0) * smoothstep(.004, -.004, e);
        float edge = exp(-abs(e) * 150);
        float f = smoothstep(0, .14, t) * pow(1 - t, .9);
        col += (inside * .0165 + edge * .055) * lit * lit * f * quiet * energy * lerp(cold, warm, lit * .75);
    }

    // a wave of light when something is done: a bright front, a soft trail behind it
    float w = (h - pulse_r) / (.30 + pulse_r * .16);
    float wave = w > 0 ? exp(-w * w * 160) : exp(w * 3.4);
    float reach = exp(-max(pulse_r - 1, 0) * .26);
    col += wave * quiet * pulse * reach * lerp(cold, warm, .6) * (.050 + .11 * exp(-w * w * 420)) * (.55 + .45 * noise(float3(dir * 1.6, time * .3)));
    // the first light: a spark in the middle of the dark
    col += seed_light * (exp(-len * 7.5) * .75 + exp(-len * 2.1) * .055) * lerp(cold, warm, .8);
    // in the colours of the mark: white in this dark only makes a grey fog
    col += flood * (near * near * 1.5 + near * .35) * exp(-len * .95) * 1.5;
    col += tint.rgb * tint.a * (exp(-len * 1.05) * .070 + exp(-len * .36) * .0085);
    return float4(col, 1);
}

float4 copy_ps(Full i) : SV_Target { return tex.SampleLevel(smp, i.uv, 0); }

// ---- dust: hexagonal spots of light, out of focus
struct Mote { float4 pos : SV_Position; float2 q : TEXCOORD0; nointerpolation float3 a : TEXCOORD1; };
Mote mote_vs(uint id : SV_VertexID, uint inst : SV_InstanceID) {
    static const float2 C[6] = { float2(-1, -1), float2(-1, 1), float2(1, 1), float2(-1, -1), float2(1, 1), float2(1, -1) };
    float s = inst + 1;
    float4 h = float4(hash1(float3(s, 1.7, 3.1)), hash1(float3(s, 5.3, 9.7)), hash1(float3(s, 11.9, 2.3)), hash1(float3(s, 7.1, 13.3)));
    bool coming = inst < 90;
    float2 p; float a, r;
    if (coming) {
        float g = saturate(gather * 1.75 - h.z * .75);
        float e = g * g * (3 - 2 * g);
        float ang = h.x * 6.2831853 + (1 - e) * (1.1 + h.y * .8);
        float rad = lerp(1.0 + h.y * 1.5, ring * .86, e);
        p = centre * e + float2(cos(ang), sin(ang)) * rad * float2(lerp(1.25, 1, e), 1);
        a = smoothstep(0, .25, g) * smoothstep(1, .86, g) * (.5 + 1.6 * h.w);
        r = lerp(.004 + h.w * h.w * .022, .0028, e);
    } else {
        float2 v = float2(h.w - .5, .35 + h.z) * .010;
        p = frac(h.xy + v * time) * 2.3 - 1.15;
        p.x *= aspect;
        p += (h.zw - .5) * .06 * sin(time * .11 + h.x * 20);
        float tw = .55 + .45 * sin(time * (.18 + h.y * .3) + h.x * 40);
        a = dust * tw * (.25 + h.w * .75) * smoothstep(1.15, .85, abs(p.y)) * lerp(1, smoothstep(-.15, .45, p.x), words.x)
            * (1 - words.y * smoothstep(.80, .55, abs(p.x)) * smoothstep(.08, -.10, p.y));   // a speck beside a letter looks like dirt
        r = .0022 + h.z * h.z * h.z * .030;
    }
    Mote o;
    float2 q = C[id] * 1.3;
    o.q = q;
    float soft = saturate(r / .02);
    o.a = float3(a * lerp(.95, .045, sqrt(soft)), 1.5 / (r * res.y), soft);
    o.pos = float4((p + q * r) / float2(aspect, 1), 0, 1);
    return o;
}
float4 mote_ps(Mote i) : SV_Target {
    float d = hexd(i.q);
    float w = lerp(.55, .10, i.a.z) + i.a.y;
    float disc = smoothstep(1 + w * .5, 1 - w, d) * lerp(1, .72 + .5 * d * d, i.a.z);
    return float4(float3(.86, .92, 1.0) * disc * i.a.x, 0);
}

// ---- the mark
struct MarkIn { float3 pos : POSITION; float3 nrm : NORMAL; float piece : TEXCOORD0; };
// centroid: at the rim of a piece a sample must not read a normal from beyond it
struct Mark { float4 pos : SV_Position; centroid float3 w : TEXCOORD0; centroid float3 n : TEXCOORD1; centroid float3 l : TEXCOORD2; centroid float3 f : TEXCOORD3; centroid float3 axis : TEXCOORD4; nointerpolation float piece : TEXCOORD5; };
Mark mark_vs(MarkIn v) {
    Mark o;
    int k = (int)(v.piece + .5);
    float4 w = mul(piece_m[k], float4(v.pos, 1));
    o.w = w.xyz;
    o.n = mul((float3x3)piece_m[k], v.nrm);
    o.l = v.pos;
    o.f = v.nrm;
    o.axis = mul((float3x3)piece_m[k], float3(v.pos.xy, 0)) / max(length(piece_m[k]._m00_m10_m20), 1e-4);
    o.piece = v.piece;
    o.pos = mul(view, w);
    return o;
}
float box(float x, float at, float half_w, float soft) { return smoothstep(half_w + soft, half_w - soft, abs(x - at)); }
// the lamps of the studio around the mark
float3 studio(float3 r) {
    float up = r.y * .5 + .5;
    float3 c = lerp(float3(.012, .014, .020), float3(.055, .065, .085), up * up);
    c += box(r.y, .72, .13, .10) * box(r.x, -.10, .52, .20) * float3(1.0, .985, .96) * 2.6;      // softbox above
    c += box(r.x, -.86, .07, .06) * box(r.y, .05, .60, .25) * float3(.74, .85, 1.0) * 1.5;       // strip on the left
    c += box(r.x, .90, .05, .05) * box(r.y, -.10, .45, .25) * float3(.90, .94, 1.0) * 1.0;       // strip on the right
    c += box(r.y, -.80, .08, .10) * float3(.60, .70, .95) * .28;                                 // from the floor
    c += box(r.x + r.y * .45, sweep, .10, .12) * float3(1, 1, 1) * 1.15;                         // the light that passes
    return c;
}
float4 mark_ps(Mark i) : SV_Target {
    int k = (int)(i.piece + .5);
    float3 n = normalize(i.n), v = normalize(float3(0, 0, 7.2) - i.w);
    float4 st = piece_p[k];
    float bevel = saturate(1 - abs(i.f.z)) * saturate(abs(i.f.z) * 3.5);
    float faceon = smoothstep(.90, 1, abs(i.f.z));
    // the faces are a little hollow, so a lamp draws a gradient on them and not a flat grey
    float3 r = reflect(-v, normalize(n + faceon * i.axis * .34));
    float nv = saturate(dot(n, v));
    float fres = .05 + .95 * pow(1 - nv, 5);

    // a light stands in the middle of the ring: the pieces are bright where they look at it
    float h = hexd(i.l.xy);
    float heart = exp(-max(h - .56, 0) * 4.6);
    float wall = saturate(-dot(normalize(i.l.xy + 1e-4), i.f.xy)) * (1 - faceon);

    float2 uv = i.pos.xy / res;
    float3 lamps = studio(r);
    float3 cold = float3(.62, .76, 1.0);

    // glass: the room behind, bent and darker, with the light of the heart in it
    float3 c = colour[k].rgb;
    float3 behind = tex.SampleLevel(smp, uv + float2(n.x, -n.y) * .10 * float2(1 / aspect, 1), 0).rgb;
    float3 glass = behind * .55 + float3(.0014, .0018, .0030) + cold * (heart * .046 + wall * .15) * energy + lamps * (fres * .9 + .030 + faceon * .026) + bevel * (.034 + .10 * lamps);
    // the colour that sleeps in it: in the inner walls and the cut edges
    float drift = noise(float3(i.l.xy * 2.1 + float2(time * .05, time * .03), time * .10 + k * 3.7));
    glass += c * hint(k) * (wall * .66 + bevel * .27 + heart * .125 + faceon * .070 * smoothstep(.30, .85, drift)) * energy * lerp(1, .22, saturate(tint.a * 5));   // once pieces are lit, only lit ones have colour

    // colour: the light goes through the piece
    float3 deep = c * c * .55 + c * .10;
    float3 full = deep * (.55 + .45 * saturate(.5 + i.l.y * .6)) + c * heart * .75 + (c * .6 + .4) * heart * heart * .22
                + c * wall * 1.3 + lamps * (fres * .9 + .035 + faceon * .035) * (c * .35 + .65) + bevel * (c * .30 + .05 + lamps * .16);
    float3 col = lerp(glass, full, st.x);
    col += st.z * (bevel * 1.5 + .09 + heart * .30 + wall * .5) * lerp(float3(.90, .95, 1) * .55 + c * .6, c * .8 + .25, st.x * .7);
    float a = saturate(st.y);
    return float4(col * a, a);
}

// ---- to the screen
float grain(float2 p) { return frac(52.9829189 * frac(dot(p, float2(.06711056, .00583715)))); }
float4 final_ps(Full i) : SV_Target {
    float3 c = tex.SampleLevel(smp, i.uv, 0).rgb * fade;
    float2 p = place(i.uv);
    c *= 1 - .50 * smoothstep(.70, 2.2, length(p * float2(.92, 1.12)));
    c = c * (1 + c * .18) / (1 + c * .62);
    c = pow(saturate(c), 1 / 2.2);
    // 8 bits are too few for this dark: half a step of triangular noise hides the steps
    float2 q = i.pos.xy + 5.588238 * frame;
    float g = grain(q) + grain(q + float2(47.0, 17.0)) - 1;
    return float4(c + g / 255, 1);
}
