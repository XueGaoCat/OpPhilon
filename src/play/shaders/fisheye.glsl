#version 100
precision mediump float;
varying lowp vec2 uv;
uniform vec2 screenSize;
uniform sampler2D screenTexture;
uniform float power; // %-0.1%

void main() {
    float aspect = max(screenSize.x, 1.0) / max(screenSize.y, 1.0);
    vec2 halfSize = vec2(0.5, 0.5 / aspect);
    vec2 p = vec2(uv.x, uv.y / aspect);
    vec2 d = p - halfSize;
    float r = length(d);
    float k = (2.0 * 3.14159265 / (2.0 * length(halfSize))) * power;
    float bind = k > 0.0 ? length(halfSize) : (aspect < 1.0 ? halfSize.x : halfSize.y);
    vec2 samplePoint;
    if (k > 0.0) {
        float tangent = tan(r * k);
        samplePoint = halfSize + (r > 0.00001 ? d / r : vec2(0.0)) * tangent * bind / tan(bind * k);
    } else if (abs(k) > 0.00001) {
        samplePoint = halfSize + (r > 0.00001 ? d / r : vec2(0.0))
            * atan(r * -k * 10.0) * bind / atan(-k * bind * 10.0);
    } else {
        samplePoint = p;
    }
    gl_FragColor = vec4(texture2D(screenTexture, vec2(samplePoint.x, samplePoint.y * aspect)).rgb, 1.0);
}
