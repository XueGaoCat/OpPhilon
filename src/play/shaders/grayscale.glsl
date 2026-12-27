#version 100
precision mediump float;
varying lowp vec2 uv;
uniform sampler2D screenTexture;
uniform float factor; // %1.0%

void main() {
    vec3 color = texture2D(screenTexture, uv).rgb;
    float gray = dot(color, vec3(0.299, 0.587, 0.114));
    gl_FragColor = vec4(mix(color, vec3(gray), clamp(factor, 0.0, 1.0)), 1.0);
}
