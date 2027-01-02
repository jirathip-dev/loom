@group(0) @binding(0) var<storage, read_write> held: array<atomic<u32>>;

// Changes no bit, and is still a write that the GPU has to put after all that reads or writes `held`.
@compute @workgroup_size(1)
fn cs_main() {
    atomicOr(&held[arrayLength(&held) - 1u], 0u);
}
