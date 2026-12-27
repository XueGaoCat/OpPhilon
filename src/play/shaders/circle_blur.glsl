#version 100
precision highp float;
varying lowp vec2 uv;
uniform vec2 screenSize;
uniform sampler2D screenTexture;
uniform float size; // %10.0%

void main() {
    vec4 best = texture2D(screenTexture, uv);
    float bestLength = dot(best, best);
    vec2 pixel = 1.0 / max(screenSize, vec2(1.0));
    float radius = clamp(size, 0.0, 12.0);
    for (float x = -12.0; x <= 12.0; x += 1.0) {
        if (abs(x) > radius) continue;
        for (float y = -12.0; y <= 12.0; y += 1.0) {
            if (abs(y) > radius || x * x + y * y > radius * radius) continue;
            vec4 c = texture2D(screenTexture, uv + pixel * vec2(x, y));
            float length = dot(c, c);
            if (length > bestLength) {
                bestLength = length;
                best = c;
            }
        }
    }
    gl_FragColor = best;
}
