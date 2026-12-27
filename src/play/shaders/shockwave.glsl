#version 100
precision mediump float;
varying lowp vec2 uv;
uniform vec2 screenSize;
uniform sampler2D screenTexture;
uniform float progress; // %0.2%
uniform float centerX; // %0.5%
uniform float centerY; // %0.5%
uniform float width; // %0.1%
uniform float distortion; // %0.8%
uniform float expand; // %10.0%

void main() {
    float aspect = max(screenSize.y, 1.0) / max(screenSize.x, 1.0);
    vec2 center = vec2(centerX, (centerY - 0.5) * aspect + 0.5);
    vec2 p = vec2(uv.x, (uv.y - 0.5) * aspect + 0.5);
    float dist = distance(p, center);
    vec2 sampleUv = uv;
    vec4 color;
    if (progress > 0.0001 && dist > 0.0001 && progress - width <= dist && dist <= progress + width) {
        float diff = dist - progress;
        float scaleDiff = 1.0 - pow(abs(diff * expand), max(distortion, 0.0001));
        vec2 direction = (p - center) / dist;
        vec2 warped = p + direction * (diff * scaleDiff) / (progress * dist * 40.0);
        sampleUv = vec2(warped.x, (warped.y - 0.5) / aspect + 0.5);
        color = texture2D(screenTexture, sampleUv);
        color += color * scaleDiff / (progress * dist * 40.0);
    } else {
        color = texture2D(screenTexture, sampleUv);
    }
    gl_FragColor = vec4(color.rgb, 1.0);
}
