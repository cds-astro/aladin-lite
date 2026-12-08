// Texel box of the cubic tile that holds data. A FITS cubic tile can be trimmed:
// its NAXIS1/2/3 data block is stored at the TRIM1/2/3 offset and the rest of the
// texture holds no data.
uniform vec3 data_box_min;
uniform vec3 data_box_size;

float in_data_box(vec3 uv) {
    vec3 size = vec3(textureSize(tex, 0));
    // the texel that the nearest filtering samples
    vec3 texel = clamp(floor(uv * size), vec3(0.0), size - 1.0);
    return float(all(greaterThanEqual(texel, data_box_min)) && all(lessThan(texel, data_box_min + data_box_size)));
}
