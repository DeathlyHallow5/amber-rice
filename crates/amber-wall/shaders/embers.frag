// Угольки — тёплые искры медленно поднимаются в темноте.
float hash1(float n){ return fract(sin(n) * 43758.5453); }

void mainImage(out vec4 fragColor, in vec2 fragCoord){
    vec2 uv = fragCoord / iResolution.xy;
    float ar = iResolution.x / iResolution.y;
    vec3 col = mix(vec3(0.10, 0.045, 0.02), vec3(0.03, 0.022, 0.02), uv.y);
    col += vec3(0.35, 0.12, 0.03) * pow(1.0 - uv.y, 3.0) * 0.35; // жар снизу
    vec2 p = vec2(uv.x * ar, uv.y);
    for (int layer = 0; layer < 3; layer++){
        float fl = float(layer);
        float scale = 9.0 + fl * 7.0;
        float speed = 0.05 + 0.035 * (2.0 - fl);
        vec2 g = p * scale;
        g.y -= iTime * speed * scale;
        g.x += sin(g.y * 0.35 + iTime * 0.4 + fl) * 0.6;
        vec2 id = floor(g), f = fract(g) - 0.5;
        float h = hash1(id.x * 13.7 + id.y * 71.3 + fl * 31.0);
        if (h > 0.82){
            vec2 o = vec2(hash1(h * 91.0) - 0.5, hash1(h * 57.0) - 0.5) * 0.4;
            float d = length(f - o);
            float flick = 0.6 + 0.4 * sin(iTime * (2.0 + h * 5.0) + h * 40.0);
            float size = 0.04 + 0.07 * hash1(h * 13.0);
            float glow = smoothstep(size * 2.4, 0.0, d) * 0.3 + smoothstep(size, 0.0, d);
            float fade = smoothstep(1.0, 0.25, uv.y);
            vec3 c = mix(vec3(1.0, 0.35, 0.08), vec3(1.0, 0.78, 0.45), hash1(h * 7.0));
            col += c * glow * flick * fade * (1.0 - fl * 0.28);
        }
    }
    col *= 1.0 - 0.5 * pow(length(uv - 0.5) * 1.2, 2.5);
    fragColor = vec4(col, 1.0);
}
