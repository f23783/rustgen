// EnvironmentNode and PMREMNode, three.js r188 (three-LICENSE).
struct Environment {
    rotation: mat4x4f,
    intensity: f32,
}
@group(0) @binding(11) var<uniform> environment: Environment;
@group(0) @binding(12) var pmrem: texture_cube<f32>;
@group(0) @binding(13) var pmrem_s: sampler;

fn environment_light(direction: vec3f, rough: f32) -> vec3f {
    let world = normalize((transpose(frame.view) * vec4f(direction,0)).xyz);
    let d = (environment.rotation * vec4f(world,0)).xyz;
    let lod = f32(textureNumLevels(pmrem)-1u)*rough*(2.0-rough);
    return textureSampleLevel(pmrem,pmrem_s,vec3f(-d.x,d.yz),lod).rgb;
}
