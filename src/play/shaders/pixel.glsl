#version 100
precision mediump float;
varying lowp vec2 uv;
uniform vec2 screenSize;
uniform sampler2D screenTexture;
uniform float size; // %10.0%

void main() {
    vec2 factor = max(screenSize / max(size, 1.0), vec2(1.0));
    vec2 snapped = (floor(uv * factor + 0.5)) / factor;
    gl_FragColor = vec4(texture2D(screenTexture, snapped).rgb, 1.0);
}
