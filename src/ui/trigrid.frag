#version 100
#ifdef GL_ES
precision highp float;
#endif
// OpPhilon. Channel convention and travelling light inspired by the phispler
// TriGrid preview (qaq_fei, MIT). See references/trigrid/LICENSE.
varying highp vec2 tex;
uniform sampler2D Texture;
uniform vec4 GridParams; // phase, layer opacity, dark bias, red gain
uniform vec4 Light;      // face, bloom, lower bound, sweep strength
uniform vec3 FaceColor;
uniform vec3 GlowColor;

void main() {
    // Projection fitted to the 16:9 menu. Symmetric in both axes, including
    // the verticals on the edge of the view. Never displace the UI geometry.
    vec2 p = tex - 0.5;
    vec2 r = p * p;
    float frequency = 4.9575 + dot(r, vec2(-3.134, -2.7955)
        + r * vec2(2.134, 2.043)) + 3.5865 * r.x * r.y;
    vec2 tile = fract(p * frequency * vec2(1.0, 0.9226));
    vec4 mask = texture2D(Texture, tile);
    float wave = clamp(5.0 * sin(GridParams.x + tex.y * 1.6) - 4.0, 0.0, 1.0);
    float line = mask.r * GridParams.w;
    vec3 energy = FaceColor * (mask.b * Light.x) + GlowColor * (mask.g * Light.y);
    vec3 rgb = vec3(GridParams.z + line) + energy * (wave * Light.w);
    // The line stays visible between pulses. Don't darken the entire cover
    // or the cards when the background is at rest.
    float alpha = (mask.r * Light.z + wave * (0.06 + 0.12 * mask.g) * Light.w);
    gl_FragColor = vec4(rgb, mask.a * GridParams.y * alpha);
}
