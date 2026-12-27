#version 100
precision mediump float;
varying lowp vec2 uv;
uniform sampler2D screenTexture;
uniform float sampleCount; // %3%
uniform float power; // %0.01%

void main() {
    vec2 dir = uv - vec2(0.5);
    int count = int(clamp(sampleCount, 1.0, 64.0));
    if (count < 2) {
        gl_FragColor = vec4(texture2D(screenTexture, uv).rgb, 1.0);
        return;
    }
    vec3 total = vec3(0.0);
    vec3 sum = vec3(0.0);
    for (int i = 0; i < 64; ++i) {
        if (i >= count) break;
        float t = 2.0 * float(i) / float(count - 1);
        vec3 weight = max(vec3(1.0 - t, 1.0 - abs(t - 1.0), t - 1.0), 0.0);
        sum += weight;
        total += weight * texture2D(screenTexture, uv + dir * power * (t - 1.0)).rgb;
    }
    gl_FragColor = vec4(total / max(sum, vec3(0.0001)), 1.0);
}
