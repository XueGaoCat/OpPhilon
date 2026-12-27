#version 100
precision mediump float;
varying lowp vec2 uv;
uniform sampler2D screenTexture;
uniform float centerX; // %0.5%
uniform float centerY; // %0.5%
uniform float power; // %0.01%
uniform float sampleCount; // %6%

void main() {
    vec2 direction = uv - vec2(centerX, centerY);
    int count = int(clamp(sampleCount, 1.0, 64.0));
    vec3 color = vec3(0.0);
    float weight = 1.0 / float(count);
    for (int i = 0; i < 64; ++i) {
        if (i >= count) break;
        color += texture2D(screenTexture, uv - power * direction * float(i)).rgb * weight;
    }
    gl_FragColor = vec4(color, 1.0);
}
