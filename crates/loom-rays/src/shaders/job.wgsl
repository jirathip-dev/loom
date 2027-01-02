struct Job {
    place: mat4x4<f32>,
    life: vec4<f32>,
    // Where the work starts in what it reads, how many rows it does, and where it starts in what it writes.
    span: vec4<u32>,
}

@group(0) @binding(0) var<uniform> job: Job;
