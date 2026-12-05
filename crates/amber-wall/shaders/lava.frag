// Лава-лампа — мягкие янтарные капли сливаются и расходятся.
void mainImage(out vec4 fragColor, in vec2 fragCoord){
    vec2 uv = fragCoord / iResolution.xy;
    vec2 p = (fragCoord - 0.5 * iResolution.xy) / iResolution.y;
    float t = iTime * 0.18;
    float field = 0.0;
    for (int i = 0; i < 9; i++){
        float fi = float(i);
        vec2 c = vec2(0.75 * sin(t * (0.6 + fi * 0.07) + fi * 1.9) * (iResolution.x / iResolution.y) * 0.7,
                      0.42 * sin(t * (0.45 + fi * 0.09) + fi * 2.7));
        float r = 0.10 + 0.05 * sin(fi * 3.1);
        field += r * r / dot(p - c, p - c);
    }
    vec3 bg = mix(vec3(0.06, 0.035, 0.03), vec3(0.11, 0.05, 0.03), uv.y);
    float m = smoothstep(0.9, 1.15, field);
    float rim = smoothstep(0.75, 0.95, field) - m;
    vec3 blob = mix(vec3(0.75, 0.32, 0.10), vec3(0.98, 0.68, 0.38), clamp((field - 1.0) * 0.35, 0.0, 1.0));
    vec3 col = mix(bg, blob, m);
    col += vec3(0.96, 0.55, 0.25) * rim * 0.35;
    col += vec3(0.4, 0.15, 0.05) * smoothstep(0.2, 0.9, field) * 0.15; // отсвет
    col *= 1.0 - 0.45 * pow(length(uv - 0.5) * 1.2, 2.4);
    fragColor = vec4(col, 1.0);
}
