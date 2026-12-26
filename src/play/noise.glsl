#version 100
#ifdef GL_ES
precision highp float;
#endif
varying highp vec2 uv;
uniform sampler2D Texture; // Coverage: enabled, warning, disabled.
uniform sampler2D BlockNoise1;
uniform sampler2D PointNoise;
uniform sampler2D TouchNoise;
uniform sampler2D Backdrop; // snapshot of the completed frame under this overlay
uniform vec4 Crop;
uniform float Dim;
uniform vec4 Params; // song time, touch intensity, inverse canvas size

// The source material animates in bottom-up UVs. All PNGs and the mask
// are uploaded top-down, so convert only at the texture boundaries.
vec2 topDown(vec2 p) {
    return vec2(p.x, 1.0 - p.y);
}
vec2 mirrored(vec2 p) {
    return topDown(1.0 - abs(mod(p, 2.0) - 1.0));
}
float block(vec2 p) {
    return texture2D(BlockNoise1, mirrored(p)).r;
}
vec2 snapToGrid(vec2 p) {
    vec2 cell = 6.0 * Params.zw;
    return (floor(p / cell) + 0.5) * cell;
}

// Two scrolling noise fields form a displacement in a diagonal basis.
// The third component is the local brightness shared by fill and sparks.
const vec2 dir = vec2(0.70710678, 0.70710678);
const vec2 across = vec2(-0.70710678, 0.70710678);
vec3 field(float a, float b) {
    return vec3(dir * (a - 0.5) + across * (b - 0.5), 0.5 * (a + b));
}
float sparks(vec2 p, vec3 flow, float scale) {
    vec2 q = p * vec2(3.0, 1.2) + flow.xy * scale;
    return flow.z * texture2D(PointNoise, topDown(fract(q))).r;
}
vec3 backdrop(vec2 p) {
    return Dim * texture2D(Backdrop, Crop.xy + topDown(clamp(p, 0.0, 1.0)) * Crop.zw).rgb;
}

// Shift the sampled illustration in HSV before overlaying the spark map.
vec3 tintSpark(vec3 c, vec3 spark) {
    if (spark.r == 0.0) return max(2.0 * c - 1.0, 0.0);
    float value = max(max(c.r, c.g), c.b);
    float range = value - min(min(c.r, c.g), c.b);
    float hue = 0.0;
    if (range > 0.00001) {
        if (c.r == value) hue = (c.g - c.b) / range;
        else if (c.g == value) hue = 2.0 + (c.b - c.r) / range;
        else hue = 4.0 + (c.r - c.g) / range;
    }
    hue = hue / 6.0 + 0.2 * spark.r;
    float sat = range / max(value, 0.00001) + 0.2 * spark.g;
    vec3 wheel = abs(fract(hue + vec3(0.0, 0.666667, 0.333333)) * 6.0 - 3.0);
    c = (value + 0.2 * spark.b) * mix(vec3(1.0), clamp(wheel - 1.0, 0.0, 1.0), sat);
    return clamp(mix(2.0 * c * spark, 1.0 - 2.0 * (1.0 - c) * (1.0 - spark),
                     step(vec3(0.5), c)), 0.0, 1.0);
}

vec3 enabledColor(vec2 p, float t) {
    vec2 q = p * vec2(0.8, 0.3);
    vec3 flow = field(block(snapToGrid(q + dir * (1.5 * t))),
                      block(snapToGrid(q + across * (1.5 * t))));
    vec3 color = backdrop(snapToGrid(p) + 0.15 * flow.xy);
    vec3 spark = vec3(1.0, 0.2849, 0.2849) * 5.69 * sparks(p, flow, 2.39);
    vec3 fill = vec3(0.7132, 0.2355, 0.2355) - 0.411 * flow.z;
    return mix(fill, tintSpark(color, spark), 0.667);
}
vec3 disabledColor(vec2 p, float t) {
    vec2 q = p * vec2(0.5, 0.2);
    vec3 flow = field(block(q + dir * (0.3 * t)), block(q + across * (0.3 * t)));
    return vec3(0.497, 0.1377, 0.1377) * 0.4
         + vec3(0.3113, 0.0778, 0.0778) * 3.5 * sparks(p, flow, 2.29);
}

vec2 maskUV(vec2 p, float t) {
    vec2 q = p * vec2(2.13, 1.02);
    vec3 flow = field(block(q + dir * (2.59 * t)), block(q + across * (2.59 * 0.83 * t)));
    return topDown(p + 0.1 * flow.xy);
}
float rim(vec2 q, float center) {
    if (center >= 1.0) return 0.0;
    vec2 d = 3.0 * Params.zw;
    float outer = max(texture2D(Texture, q + vec2(d.x, 0.0)).r,
                      texture2D(Texture, q - vec2(d.x, 0.0)).r);
    outer = max(outer, max(texture2D(Texture, q + vec2(0.0, d.y)).r,
                           texture2D(Texture, q - vec2(0.0, d.y)).r));
    outer = max(outer, max(texture2D(Texture, q + d).r, texture2D(Texture, q - d).r));
    d.y = -d.y;
    outer = max(outer, max(texture2D(Texture, q + d).r, texture2D(Texture, q - d).r));
    return max(outer - center, 0.0);
}

void main() {
    vec2 p = topDown(uv);
    float t = Params.x * 0.05;
    vec2 q = maskUV(p, t);
    vec3 masks = texture2D(Texture, q).rgb;
    float edge = 0.8 * rim(q, masks.r);
    float off = max(masks.g, masks.b);
    if (edge + masks.r + off < 0.0001) discard;

    vec3 light = vec3(1.0, 0.3302, 0.3302) * edge;
    if (masks.r > 0.0) light += masks.r * enabledColor(p, t);
    if (Params.y > 0.0) {
        vec2 offset = vec2(cos(60.0 * Params.x), sin(60.0 * Params.x));
        vec2 samplePos = p * vec2(1.5, 1.46) + 0.03 * Params.x * offset;
        float grain = texture2D(TouchNoise, mirrored(samplePos)).r;
        light *= 1.0 + Params.y * (0.65 + grain + 0.35 * sin(43.0 * Params.x));
    }

    // The source uses additive disabled/ready layers underneath a
    // premultiplied active layer. Emit straight alpha for Macroquad.
    float alpha = 0.667 * masks.r + edge;
    if (off > 0.0) {
        float shine = 0.12 * (1.0 + 0.5 * sin(37.9 * Params.x));
        light += (1.0 - alpha) * (off * (backdrop(p) + disabledColor(p, t))
                                  + masks.g * shine);
        alpha += (1.0 - alpha) * off;
    }
    gl_FragColor = vec4(clamp(light / max(alpha, 0.0001), 0.0, 1.0), alpha);
}
