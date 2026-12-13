//! The control layer: an 8-puzzle. Eight numbered tiles sit on a 3x3 grid
//! around one empty cell; an arrow key slides whichever tile sits on that
//! side of the blank into it.
//!
//! Unlike game1/game4's continuous motion, this module does nothing on
//! almost every frame — it only acts on a fresh arrow-key edge, so a key
//! held down slides exactly one tile, not one per frame.

use crate::*;

const TILES: u32 = 8;
const GRID: u32 = 3;
const CELL: f32 = 1.0;
const TILE_SIZE: f32 = 0.88;
/// Enough random legal slides that the result never reads as "barely
/// shuffled", while every intermediate state — and so the final one — stays
/// reachable from solved, since a slide is the only move ever applied.
const SCRAMBLE_STEPS: u32 = 120;

const KEY_ENTER: u32 = 1 << 27;
const KEY_LEFT: u32 = 1 << 28;
const KEY_RIGHT: u32 = 1 << 29;
const KEY_UP: u32 = 1 << 30;
const KEY_DOWN: u32 = 1 << 31;

#[no_mangle]
pub extern "C" fn tick(frame: u32) -> u32 {
    unsafe {
        let clock = &*(arena::CLOCK as *const Clock);
        let input = &*(arena::INPUT as *const Input);
        let run = &mut *(arena::RUN as *mut Run);
        let view = &mut *(arena::VIEW as *mut View);

        view.half_w = 1.8;
        view.half_h = 1.8;
        view.cx = 0.0;
        view.cy = 0.0;

        (*se_pool_mut(arena::POOL_TILES)).len = TILES;
        let cs = se_col(arena::COL_SPRITE);

        if clock.frame == 0 || (run.solved == 1 && input.pressed & KEY_ENTER != 0) {
            reset(run, &cs);
            return 0;
        }
        if run.solved == 1 {
            return 0;
        }

        // Exactly one arrow key, on its fresh edge: `pressed`, not `down`, so
        // a held key moves one tile rather than one per frame.
        // A finger pushes the tile: swiping left brings in the tile on the
        // blank's right, the opposite of what the arrow key names.
        let (up, down, left, right) = match input.gesture {
            0 => (
                input.pressed & KEY_UP != 0,
                input.pressed & KEY_DOWN != 0,
                input.pressed & KEY_LEFT != 0,
                input.pressed & KEY_RIGHT != 0,
            ),
            g => (g == 5, g == 4, g == 3, g == 2),
        };
        if up as u32 + down as u32 + left as u32 + right as u32 != 1 {
            return 0;
        }
        // The side of the blank the key names: the tile there slides in.
        let (dr, dc): (i32, i32) = if up {
            (-1, 0)
        } else if down {
            (1, 0)
        } else if left {
            (0, -1)
        } else {
            (0, 1)
        };
        let nr = run.empty_row as i32 + dr;
        let nc = run.empty_col as i32 + dc;
        if nr < 0 || nr >= GRID as i32 || nc < 0 || nc >= GRID as i32 {
            // The edge of the board in that direction: no tile to slide.
            return 0;
        }
        slide_cell(&cs, run, nr as u32, nc as u32);
        run.moves += 1;
        run.solved = if is_solved(&cs, run) { 1 } else { 0 };
        0
    }
}

/// `(row, col)` the position belongs to, by inverting `cell_pos`. Both
/// components land in `0.0..=2.0` before rounding, which is exactly the
/// non-negative range the no-`std` `roundf` below is valid for.
unsafe fn cell_of(pos: [f32; 2]) -> (u32, u32) {
    let col_f = pos[0] / CELL + 1.0;
    let row_f = 1.0 - pos[1] / CELL;
    (roundf(row_f) as u32, roundf(col_f) as u32)
}

/// The centre of `(row, col)`, in the same units `cell_of` inverts.
fn cell_pos(row: u32, col: u32) -> [f32; 2] {
    [(col as f32 - 1.0) * CELL, (1.0 - row as f32) * CELL]
}

/// Tile value `v`'s (1-indexed) home cell, row-major: `v - 1` is the index,
/// so the blank's home — index 8 — is never assigned to a tile, leaving it
/// at row 2, col 2.
fn home_of(v: u32) -> (u32, u32) {
    let idx = v - 1;
    (idx / GRID, idx % GRID)
}

/// Move whatever tile currently sits at `(row, col)` into the blank, and the
/// blank to `(row, col)`. The caller guarantees `(row, col)` is a neighbour
/// of the blank — a non-neighbour would silently teleport a tile across the
/// board, so this is never exposed outside this module.
unsafe fn slide_cell(cs: &Column, run: &mut Run, row: u32, col: u32) {
    let empty_pos = cell_pos(run.empty_row, run.empty_col);
    for i in 0..TILES {
        let s = &mut *se_row::<Sprite>(cs, i);
        if cell_of(s.pos) == (row, col) {
            s.pos = empty_pos;
            break;
        }
    }
    run.empty_row = row;
    run.empty_col = col;
}

unsafe fn is_solved(cs: &Column, run: &Run) -> bool {
    if run.empty_row != GRID - 1 || run.empty_col != GRID - 1 {
        return false;
    }
    for v in 1..=TILES {
        let s = &*se_row::<Sprite>(cs, v - 1);
        if cell_of(s.pos) != home_of(v) {
            return false;
        }
    }
    true
}

/// Every tile on its home cell, then scrambled by `SCRAMBLE_STEPS` random
/// *legal* slides from a seeded RNG — the same LCG game4's `run.rng` already
/// uses — so the scrambled board is always solvable. Idempotent: calling it
/// again (frame 0 on reload, or Enter after a win) is a fresh, valid deal,
/// never a blind spawn.
unsafe fn reset(run: &mut Run, cs: &Column) {
    for v in 1..=TILES {
        let (row, col) = home_of(v);
        *se_row::<Sprite>(cs, v - 1) = Sprite {
            pos: cell_pos(row, col),
            size: [TILE_SIZE, TILE_SIZE],
            tint: tile_tint(v),
            uv: [v as f32, 0.0, 0.0, 0.0],
        };
    }
    *run = Run { empty_row: GRID - 1, empty_col: GRID - 1, moves: 0, solved: 0, rng: 12345 };

    for _ in 0..SCRAMBLE_STEPS {
        scramble_step(cs, run);
    }
}

/// One random legal slide: a neighbour of the current blank, chosen by the
/// seeded LCG among whichever of up/down/left/right stay on the board.
unsafe fn scramble_step(cs: &Column, run: &mut Run) {
    const DELTAS: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
    let mut options = [(0u32, 0u32); 4];
    let mut n = 0u32;
    for (dr, dc) in DELTAS {
        let nr = run.empty_row as i32 + dr;
        let nc = run.empty_col as i32 + dc;
        if nr >= 0 && nr < GRID as i32 && nc >= 0 && nc < GRID as i32 {
            options[n as usize] = (nr as u32, nc as u32);
            n += 1;
        }
    }
    run.rng = run.rng.wrapping_mul(1664525).wrapping_add(1013904223);
    let (row, col) = options[((run.rng >> 8) % n) as usize];
    slide_cell(cs, run, row, col);
}

fn tile_tint(v: u32) -> [f32; 4] {
    let t = v as f32 / TILES as f32;
    [0.25 + 0.65 * t, 0.85 - 0.5 * t, 0.95 - 0.3 * t, 1.0]
}

/// No `std`, so no `f32::round()`. Valid only for the non-negative range this
/// game actually feeds it — `cell_of`'s `row_f`/`col_f` land in `0.0..=2.0`.
fn roundf(x: f32) -> f32 {
    (x + 0.5) as u32 as f32
}
