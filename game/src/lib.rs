//! Galatea — simulation core.
//!
//! The crate compiles to a dependency-free `wasm32-unknown-unknown` module. The host (a thin
//! WebGPU layer) writes inputs into linear memory, calls `frame`, then uploads the uniform,
//! instance and terrain buffers this module produced. All pointers are valid until the next
//! call into the module; the host must re-read them (memory may grow) every frame.
pub mod chunk;
pub mod game;
pub mod math;
pub mod mesh;
pub mod noise;
pub mod physics;
pub mod save;
pub mod sites;
pub mod world;

use game::*;

pub const DEFAULT_SEED: u32 = 0x6A1A_7EA6;

static mut GAME: Option<Box<Game>> = None;

fn g() -> &'static mut Game {
    // SAFETY: wasm32-unknown-unknown is single-threaded and the exports are never re-entered,
    // so at most one reference to GAME is live at a time.
    unsafe { (*(&raw mut GAME)).get_or_insert_with(|| Box::new(Game::new(DEFAULT_SEED))) }
}

/// (Re)start the world with a seed. Discards all progress.
#[no_mangle]
pub extern "C" fn init(seed: u32) {
    unsafe {
        *(&raw mut GAME) = Some(Box::new(Game::new(seed)));
    }
}

#[no_mangle]
pub extern "C" fn frame(dt: f32) {
    g().frame(dt);
}

#[no_mangle]
pub extern "C" fn input_ptr() -> *mut f32 {
    g().input.as_mut_ptr()
}
#[no_mangle]
pub extern "C" fn input_len() -> u32 {
    IN_LEN as u32
}
#[no_mangle]
pub extern "C" fn uniforms_ptr() -> *const f32 {
    g().uniforms.as_ptr()
}
#[no_mangle]
pub extern "C" fn uniforms_len() -> u32 {
    UNI_LEN as u32
}
#[no_mangle]
pub extern "C" fn hud_ptr() -> *const f32 {
    g().hud.as_ptr()
}
#[no_mangle]
pub extern "C" fn hud_len() -> u32 {
    HUD_LEN as u32
}

// ---- static meshes
#[no_mangle]
pub extern "C" fn mesh_vertex_ptr() -> *const f32 {
    g().meshes.verts.as_ptr()
}
#[no_mangle]
pub extern "C" fn mesh_vertex_len() -> u32 {
    g().meshes.verts.len() as u32
}
#[no_mangle]
pub extern "C" fn mesh_index_ptr() -> *const u32 {
    g().meshes.indices.as_ptr()
}
#[no_mangle]
pub extern "C" fn mesh_index_len() -> u32 {
    g().meshes.indices.len() as u32
}
#[no_mangle]
pub extern "C" fn mesh_ranges_ptr() -> *const u32 {
    g().meshes.ranges.as_ptr()
}
#[no_mangle]
pub extern "C" fn mesh_count() -> u32 {
    mesh::MESH_COUNT as u32
}

// ---- instances (valid after `frame`)
#[no_mangle]
pub extern "C" fn inst_ptr() -> *const f32 {
    g().inst_out.as_ptr()
}
#[no_mangle]
pub extern "C" fn inst_count() -> u32 {
    (g().inst_out.len() / sites::INST_F32) as u32
}
#[no_mangle]
pub extern "C" fn inst_ranges_ptr() -> *const u32 {
    g().inst_ranges.as_ptr()
}

// ---- terrain
#[no_mangle]
pub extern "C" fn chunk_slots() -> u32 {
    chunk::SLOTS as u32
}
#[no_mangle]
pub extern "C" fn chunk_vertex_count() -> u32 {
    chunk::VERTS as u32
}
#[no_mangle]
pub extern "C" fn chunk_vertex_bytes() -> u32 {
    (chunk::VWORDS * 4) as u32
}
#[no_mangle]
pub extern "C" fn grid_index_ptr() -> *const u32 {
    g().chunks.grid_indices.as_ptr()
}
#[no_mangle]
pub extern "C" fn grid_index_len() -> u32 {
    g().chunks.grid_indices.len() as u32
}
/// Generates one pending chunk into the scratch buffer. Returns its slot, or -1 if none.
#[no_mangle]
pub extern "C" fn chunk_gen_next() -> i32 {
    let game = g();
    game.chunks.gen_next(&game.world)
}
#[no_mangle]
pub extern "C" fn chunk_scratch_ptr() -> *const u32 {
    g().chunks.scratch.as_ptr()
}
#[no_mangle]
pub extern "C" fn draw_list_ptr() -> *const u32 {
    g().draw_list.as_ptr()
}
#[no_mangle]
pub extern "C" fn draw_list_len() -> u32 {
    g().draw_list.len() as u32
}

/// Terrain height query (minimap).
#[no_mangle]
pub extern "C" fn height_at(x: f32, z: f32) -> f32 {
    if !(x.is_finite() && z.is_finite()) {
        return 0.0;
    }
    g().world.height(x, z)
}

// ---- persistence
/// Serialises progress; returns the length in u32 words (data at `save_ptr`).
#[no_mangle]
pub extern "C" fn save_write() -> u32 {
    g().save() as u32
}
#[no_mangle]
pub extern "C" fn save_ptr() -> *const u32 {
    g().save_buf.as_ptr()
}
/// Reserves room for `words` u32s of save data; returns null if the size is not acceptable.
#[no_mangle]
pub extern "C" fn save_alloc(words: u32) -> *mut u32 {
    let n = words as usize;
    if n < save::HEADER || n > save::MAX_WORDS {
        return core::ptr::null_mut();
    }
    let game = g();
    game.save_buf.clear();
    game.save_buf.resize(n, 0);
    game.save_buf.as_mut_ptr()
}
/// Applies save data previously written at `save_alloc`'s pointer. Returns 1 on success.
#[no_mangle]
pub extern "C" fn save_load(words: u32) -> u32 {
    g().load(words as usize) as u32
}
