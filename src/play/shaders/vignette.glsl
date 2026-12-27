#version 100
precision mediump float;
varying lowp vec2 uv;
uniform vec2 screenSize;
uniform sampler2D screenTexture;
uniform vec4 color; // %0.0, 0.0, 0.0, 1.0%
uniform float extend; // %0.25%
uniform float radius; // %15.0%

void main() {
    vec2 product = uv * (1.0 - uv.yx);
    float vignette = product.x * product.y * radius;
    vignette = pow(max(vignette, 0.0), max(extend, 0.0001));
    gl_FragColor = vec4(mix(color.rgb, texture2D(screenTexture, uv).rgb, vignette), 1.0);
}
