//! Ghosts close in on a cat. Each carries a shape; draw it with a finger and
//! every ghost carrying it is gone. A tap starts again.
//!
//! The finger is the whole control: this module reads `input.gesture`, which
//! the engine sets for one tick when a stroke ends.

use crate::*;

const CAT: u32 = 0;
const GHOSTS: u32 = 12;
const G0: u32 = 1;
const HEARTS: u32 = 3;
const H0: u32 = G0 + GHOSTS;
const FLASH: u32 = H0 + HEARTS;
const ROWS: u32 = FLASH + 1;

const SHAPE_CAT: f32 = 0.0;
const SHAPE_GHOST: f32 = 1.0;
const SHAPE_HEART: f32 = 2.0;
const SHAPE_SYMBOL: f32 = 3.0;

/// Symbols: a line across, a line down, `V`, caret, zigzag.
const ACROSS: u32 = 1;
const DOWNWARD: u32 = 2;
const VEE: u32 = 3;
const CARET: u32 = 4;
const BOLT: u32 = 5;

const HALF_W: f32 = 4.0;
const HALF_H: f32 = 2.5;
const CAT_AT: [f32; 2] = [0.0, -1.55];

const KEY_ENTER: u32 = 1 << 27;

/// Which symbol a gesture draws; a line counts whichever way it was drawn.
fn symbol_of(gesture: u32) -> u32 {
    match gesture {
        2 | 3 => ACROSS,
        4 | 5 => DOWNWARD,
        6 => VEE,
        7 => CARET,
        8 => BOLT,
        _ => 0,
    }
}

fn colour(symbol: u32) -> [f32; 4] {
    match symbol {
        ACROSS => [1.0, 0.45, 0.40, 1.0],
        DOWNWARD => [0.45, 0.75, 1.0, 1.0],
        VEE => [1.0, 0.85, 0.30, 1.0],
        CARET => [0.55, 0.95, 0.45, 1.0],
        _ => [0.85, 0.55, 1.0, 1.0],
    }
}

#[no_mangle]
pub extern "C" fn tick(frame: u32) -> u32 {
    unsafe {
        let clock = &*(arena::CLOCK as *const Clock);
        let dt = clock.dt;

        let view = &mut *(arena::VIEW as *mut View);
        view.half_w = HALF_W;
        view.half_h = HALF_H;
        view.cx = 0.0;
        view.cy = 0.0;

        let run = &mut *(arena::RUN as *mut Run);
        let input = &*(arena::INPUT as *const Input);
        (*se_pool_mut(arena::POOL_SPRITES)).len = ROWS;

        let again = run.alive == 0 && (input.gesture == 1 || input.pressed & KEY_ENTER != 0);
        if clock.frame == 0 || again {
            reset(run);
            return 0;
        }

        let cs = se_col(arena::COL_SPRITE);
        let ca = se_col(arena::COL_ACTOR);

        run.flash_t -= dt;
        if run.flash_t <= 0.0 {
            (*se_row::<Sprite>(&cs, FLASH)).size = [0.0, 0.0];
        }
        if run.alive == 0 {
            return 0;
        }

        // Cast: the shape just drawn takes every ghost that bears it.
        let cast = symbol_of(input.gesture);
        if cast != 0 {
            let mut popped = false;
            for i in G0..G0 + GHOSTS {
                let a = &mut *se_row::<Actor>(&ca, i);
                if a.live == 1 && a.symbol == cast {
                    park(&cs, &ca, i);
                    run.score += 1;
                    popped = true;
                }
            }
            if popped {
                let s = &mut *(arena::SOUND as *mut Sound);
                s.id = assets::POP;
                s.gain = 0.6;
                s.seq = s.seq.wrapping_add(1);
            }
            run.flash_t = 0.35;
            *se_row::<Sprite>(&cs, FLASH) = Sprite {
                pos: [0.0, 0.2],
                size: [2.0, 2.0],
                tint: if popped { colour(cast) } else { [0.35, 0.35, 0.40, 1.0] },
                uv: [SHAPE_SYMBOL, cast as f32, 0.0, 0.0],
            };
        }

        // A ghost that reaches the cat costs a life.
        for i in G0..G0 + GHOSTS {
            if (*se_row::<Actor>(&ca, i)).live != 1 {
                continue;
            }
            let p = (*se_row::<Sprite>(&cs, i)).pos;
            let (dx, dy) = (p[0] - CAT_AT[0], p[1] - CAT_AT[1]);
            if dx * dx + dy * dy < 0.45 * 0.45 {
                park(&cs, &ca, i);
                run.lives = run.lives.saturating_sub(1);
                (*se_row::<Sprite>(&cs, H0 + run.lives)).size = [0.0, 0.0];
                if run.lives == 0 {
                    run.alive = 0;
                    (*se_row::<Sprite>(&cs, CAT)).tint = [0.45, 0.45, 0.50, 1.0];
                }
            }
        }

        run.spawn_t -= dt;
        if run.spawn_t <= 0.0 && run.alive == 1 {
            run.spawn_t = (2.0 - run.score as f32 * 0.04).max(0.8);
            spawn(run, &cs, &ca);
        }
        0
    }
}

fn next(rng: &mut u32) -> u32 {
    *rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
    *rng >> 8
}

/// A ghost in a free row, from a side or the top, headed for the cat.
unsafe fn spawn(run: &mut Run, cs: &Column, ca: &Column) {
    for i in G0..G0 + GHOSTS {
        if (*se_row::<Actor>(ca, i)).live == 1 {
            continue;
        }
        // Two lines to begin with, then the bent shapes, then the bolt.
        let kinds = if run.score < 4 { 2 } else if run.score < 12 { 4 } else { 5 };
        let symbol = 1 + next(&mut run.rng) % kinds;
        let along = (next(&mut run.rng) % 1000) as f32 / 1000.0;
        let at = match next(&mut run.rng) % 3 {
            0 => [-HALF_W - 0.4, along * 2.5 - 0.5],
            1 => [HALF_W + 0.4, along * 2.5 - 0.5],
            _ => [along * 6.0 - 3.0, HALF_H + 0.4],
        };
        let (dx, dy) = (CAT_AT[0] - at[0], CAT_AT[1] - at[1]);
        // Every ghost takes about as long to arrive, a little less each time.
        let secs = (8.0 - run.score as f32 * 0.1).max(4.5);
        *se_row::<Actor>(ca, i) = Actor { vel: [dx / secs, dy / secs], symbol, live: 1 };
        *se_row::<Sprite>(cs, i) = Sprite {
            pos: at,
            size: [0.80, 1.20],
            tint: colour(symbol),
            uv: [SHAPE_GHOST, symbol as f32, 0.0, 0.0],
        };
        return;
    }
}

unsafe fn park(cs: &Column, ca: &Column, i: u32) {
    *se_row::<Actor>(ca, i) = Actor::ZERO;
    (*se_row::<Sprite>(cs, i)).size = [0.0, 0.0];
}

unsafe fn reset(run: &mut Run) {
    *run = Run { alive: 1, lives: HEARTS, score: 0, spawn_t: 0.4, flash_t: 0.0, rng: 2024 };
    let cs = se_col(arena::COL_SPRITE);
    let ca = se_col(arena::COL_ACTOR);
    for i in 0..ROWS {
        *se_row::<Actor>(&ca, i) = Actor::ZERO;
        *se_row::<Sprite>(&cs, i) =
            Sprite { pos: [0.0, -9.0], size: [0.0, 0.0], tint: [1.0; 4], uv: [0.0; 4] };
    }
    *se_row::<Sprite>(&cs, CAT) =
        Sprite { pos: CAT_AT, size: [0.90, 0.90], tint: [1.0, 0.65, 0.25, 1.0], uv: [SHAPE_CAT, 0.0, 0.0, 0.0] };
    for k in 0..HEARTS {
        *se_row::<Sprite>(&cs, H0 + k) = Sprite {
            pos: [-HALF_W + 0.35 + k as f32 * 0.45, HALF_H - 0.35],
            size: [0.36, 0.36],
            tint: [1.0, 0.30, 0.40, 1.0],
            uv: [SHAPE_HEART, 0.0, 0.0, 0.0],
        };
    }
}
