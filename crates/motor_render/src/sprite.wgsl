// Shader de sprites de Motor.
//
// No hay búfer de vértices: cada sprite es una *instancia* y las 4 esquinas del
// cuadrilátero se generan a partir de `vertex_index` (0..4, en tira de triángulos).

struct Globals {
    view_proj: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var samp: sampler;

struct Instance {
    @location(0) position: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) anchor: vec2<f32>,
    @location(3) rotation: f32,
    @location(4) uv: vec4<f32>,     // (u0, v0, u1, v1); v0 = fila superior de la textura
    @location(5) color: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vertex: u32, inst: Instance) -> VertexOut {
    // Esquinas: (0,0) (1,0) (0,1) (1,1)
    let corner = vec2<f32>(f32(vertex & 1u), f32((vertex >> 1u) & 1u));

    // Esquina relativa al anclaje, escalada y girada.
    let local = (corner - inst.anchor) * inst.size;
    let c = cos(inst.rotation);
    let s = sin(inst.rotation);
    let rotated = vec2<f32>(local.x * c - local.y * s, local.x * s + local.y * c);

    var out: VertexOut;
    out.clip = globals.view_proj * vec4<f32>(inst.position + rotated, 0.0, 1.0);
    // corner.y = 0 usa v1 y corner.y = 1 usa v0. En el mundo (Y hacia arriba) eso
    // pone la fila superior de la textura arriba; en pantalla la CPU intercambia
    // v0 y v1 para conseguir lo mismo con Y hacia abajo.
    out.uv = vec2<f32>(
        mix(inst.uv.x, inst.uv.z, corner.x),
        mix(inst.uv.w, inst.uv.y, corner.y),
    );
    out.color = inst.color;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    return textureSample(tex, samp, in.uv) * in.color;
}
