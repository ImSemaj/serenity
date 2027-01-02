#version 440
// Fills its place with the picture, rounds the corners, and zooms a little on hover.
layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;
layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float radius;
    float zoom;
    float aim;
    float sharpness;
    vec2 size;
    vec2 picture;
};
layout(binding = 1) uniform sampler2D source;

void main() {
    float scale = max(size.x / picture.x, size.y / picture.y);
    vec2 shown = size / (picture * scale);
    vec2 from = vec2((1.0 - shown.x) * 0.5, (1.0 - shown.y) * aim);
    vec2 at = (qt_TexCoord0 - 0.5) / zoom + 0.5;
    vec4 color = texture(source, from + at * shown);
    vec2 corner = abs(qt_TexCoord0 * size - size * 0.5) - (size * 0.5 - radius);
    float outside = length(max(corner, 0.0)) + min(max(corner.x, corner.y), 0.0) - radius;
    float cover = radius > 0.0 ? clamp(0.5 - outside * sharpness, 0.0, 1.0) : 1.0;
    fragColor = color * cover * qt_Opacity;
}
