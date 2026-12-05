// Янтарное сияние — медленные ленты света над тёмным горизонтом.
float hash(vec2 p){ return fract(sin(dot(p, vec2(41.3, 289.1))) * 15731.743); }
float noise(vec2 p){
    vec2 i = floor(p), f = fract(p); vec2 u = f*f*(3.0-2.0*f);
    return mix(mix(hash(i), hash(i+vec2(1,0)), u.x), mix(hash(i+vec2(0,1)), hash(i+vec2(1,1)), u.x), u.y);
}
void mainImage(out vec4 fragColor, in vec2 fragCoord){
    vec2 uv = fragCoord / iResolution.xy;
    float ar = iResolution.x / iResolution.y;
    float t = iTime * 0.08;
    vec3 col = mix(vec3(0.07, 0.04, 0.03), vec3(0.015, 0.012, 0.018), uv.y);
    for (int i = 0; i < 4; i++){
        float fi = float(i);
        float x = uv.x * ar * (1.2 + fi * 0.3);
        float y = 0.55 + 0.12 * fi * 0.5
                + 0.10 * sin(x * 1.3 + t * (1.0 + fi * 0.3) + fi * 2.0)
                + 0.06 * (noise(vec2(x * 1.7, t * 2.0 + fi * 10.0)) - 0.5);
        float band = exp(-pow((uv.y - y) * (14.0 - fi * 2.0), 2.0));
        float rays = 0.6 + 0.4 * noise(vec2(x * 22.0, t * 3.0 + fi));
        float above = smoothstep(y - 0.02, y + 0.25, uv.y) * smoothstep(y + 0.4, y, uv.y);
        vec3 c = mix(vec3(0.96, 0.55, 0.22), vec3(0.98, 0.78, 0.5), fi / 3.0);
        col += c * (band * 0.45 + above * 0.12 * rays) * (0.9 - fi * 0.15);
    }
    // звёзды
    vec2 sg = fragCoord / 3.0; float s = hash(floor(sg));
    col += vec3(1.0, 0.9, 0.8) * step(0.9985, s) * smoothstep(0.35, 0.9, uv.y) * (0.5 + 0.5 * sin(iTime * 2.0 + s * 100.0));
    // силуэт холмов
    float hill = 0.16 + 0.05 * sin(uv.x * ar * 2.1 + 1.0) + 0.03 * sin(uv.x * ar * 5.3);
    col = mix(col, vec3(0.025, 0.018, 0.015), smoothstep(hill + 0.003, hill - 0.003, uv.y));
    fragColor = vec4(col, 1.0);
}
