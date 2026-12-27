#version 100
precision highp float;
varying lowp vec2 uv;
uniform sampler2D screenTexture;
uniform float time;
uniform float power; // %0.03%
uniform float rate; // %0.6%
uniform float speed; // %5.0%
uniform float blockCount; // %30.5%
uniform float colorRate; // %0.01%

float random(float seed) {
    return fract(543.2543 * sin(dot(vec2(seed, seed), vec2(3525.46, -54.3415))));
}

void main() {
    float enableShift = float(random(floor(time * speed)) < rate);
    vec2 sampleUv = uv;
    float block = floor(uv.y * max(blockCount, 1.0)) / max(blockCount, 1.0);
    sampleUv.x += (random(block + time) - 0.5) * power * enableShift;
    vec4 color = texture2D(screenTexture, sampleUv);
    color.r = mix(color.r, texture2D(screenTexture, sampleUv + vec2(colorRate, 0.0)).r, enableShift);
    color.b = mix(color.b, texture2D(screenTexture, sampleUv - vec2(colorRate, 0.0)).b, enableShift);
    gl_FragColor = vec4(color.rgb, 1.0);
}
