#version 100
precision highp float;
varying lowp vec2 uv;
uniform sampler2D screenTexture;
uniform float seed; // %81.0%
uniform float power; // %0.03%

vec2 hash(vec2 p) {
    return fract(sin(vec2(dot(p, vec2(12.9898, 78.233)), dot(p, vec2(-148.998, -65.233)))) * 43758.5453);
}

void main() {
    vec2 jitter = (hash(uv + vec2(seed, 0.0)) - 0.5) * power;
    gl_FragColor = vec4(texture2D(screenTexture, uv + jitter).rgb, 1.0);
}
