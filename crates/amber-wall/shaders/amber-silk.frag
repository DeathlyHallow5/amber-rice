// Янтарный шёлк — мягкие текучие волны тёплого света.
float hash(vec2 p){ return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float noise(vec2 p){
    vec2 i = floor(p), f = fract(p);
    vec2 u = f*f*(3.0-2.0*f);
    return mix(mix(hash(i), hash(i+vec2(1,0)), u.x), mix(hash(i+vec2(0,1)), hash(i+vec2(1,1)), u.x), u.y);
}
float fbm(vec2 p){ float v = 0.0, a = 0.5; for (int i = 0; i < 5; i++){ v += a*noise(p); p = p*2.03 + 17.0; a *= 0.5; } return v; }

void mainImage(out vec4 fragColor, in vec2 fragCoord){
    vec2 uv = fragCoord / iResolution.xy;
    vec2 p = (fragCoord - 0.5*iResolution.xy) / iResolution.y;
    float t = iTime * 0.06;
    vec2 q = vec2(fbm(p*1.6 + vec2(0.0, t)), fbm(p*1.6 + vec2(5.2, -t)));
    vec2 r = vec2(fbm(p*1.8 + 3.0*q + vec2(1.7, 9.2) + t*1.3), fbm(p*1.8 + 3.0*q + vec2(8.3, 2.8) - t));
    float f = fbm(p*1.4 + 2.5*r);
    vec3 deep  = vec3(0.055, 0.035, 0.028);
    vec3 brown = vec3(0.24, 0.12, 0.05);
    vec3 amber = vec3(0.96, 0.63, 0.35);
    vec3 col = mix(deep, brown, smoothstep(0.2, 0.8, f));
    col = mix(col, amber, pow(smoothstep(0.55, 0.95, f*f*1.6 + 0.3*length(r)), 2.0) * 0.85);
    // тонкие блики-нити
    float lines = abs(sin((f + r.x*0.6) * 22.0));
    col += amber * 0.08 * pow(1.0 - lines, 12.0);
    col *= 1.0 - 0.55 * pow(length(uv - 0.5) * 1.25, 2.2); // виньетка
    fragColor = vec4(col, 1.0);
}
