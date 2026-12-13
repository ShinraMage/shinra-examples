//! The control layer: a minimal solitaire. Three suits of three ranks deal
//! face-down into the stock; one key draws the top stock card into the
//! waste, another attempts to place the waste card on its suit's
//! foundation.
//!
//! Unlike every prior game here, a card's identity (`suit`, `rank`) is
//! fixed for its row but its *zone* — stock, waste, or foundation — moves
//! under player action. No stage reads or writes zone/position; control
//! writes pool rows directly from `tick`, the same convention
//! game1/game4/game5 already use.
//!
//! Key choice: Space (bit 26, same as game2's jump) draws; Enter (bit 27,
//! same as every other game's restart bit) attempts the foundation move.
//! Both are plain `pressed`-edge checks, so a held key acts once.

use crate::*;

const SUITS: u32 = 3;
const RANKS: u32 = 3;
const CARDS: u32 = SUITS * RANKS;

const ZONE_STOCK: u32 = 0;
const ZONE_WASTE: u32 = 1;
const ZONE_FOUNDATION: u32 = 2;

const KEY_SPACE: u32 = 1 << 26;
const KEY_ENTER: u32 = 1 << 27;

const GESTURE_TAP: u32 = 1;
const GESTURE_RIGHT: u32 = 3;
const GESTURE_UP: u32 = 4;

const HALF_W: f32 = 2.4;
const HALF_H: f32 = 1.6;

const CARD_SIZE: [f32; 2] = [0.5, 0.7];
const STOCK_POS: [f32; 2] = [-1.6, 0.6];
const WASTE_POS: [f32; 2] = [-0.7, 0.6];
const FOUNDATION_X: [f32; 3] = [0.5, 1.3, 2.1];
const FOUNDATION_BASE_Y: f32 = 0.6;
const FOUNDATION_STEP: f32 = 0.10;

#[no_mangle]
pub extern "C" fn tick(frame: u32) -> u32 {
    unsafe {
        let clock = &*(arena::CLOCK as *const Clock);
        let input = &*(arena::INPUT as *const Input);
        let run = &mut *(arena::RUN as *mut Run);
        let view = &mut *(arena::VIEW as *mut View);

        view.half_w = HALF_W;
        view.half_h = HALF_H;
        view.cx = 0.0;
        view.cy = 0.0;

        (*se_pool_mut(arena::POOL_CARDS)).len = CARDS;
        let cc = se_col(arena::COL_CARD);
        let cs = se_col(arena::COL_SPRITE);

        if clock.frame == 0 {
            reset(run, &cc, &cs);
            return 0;
        }
        if run.solved == 1 {
            return 0;
        }

        // A tap is also space and enter, which here are two different moves, so
        // a finger is read as itself: tap to draw, swipe up or right to place.
        let (draw, place) = match input.gesture {
            0 => (input.pressed & KEY_SPACE != 0, input.pressed & KEY_ENTER != 0),
            g => (g == GESTURE_TAP, g == GESTURE_RIGHT || g == GESTURE_UP),
        };

        if draw && waste_card(&cc).is_none() {
            if let Some(i) = next_stock(&cc) {
                (*se_row::<Card>(&cc, i)).zone = ZONE_WASTE;
                (*se_row::<Sprite>(&cs, i)).pos = WASTE_POS;
                (*se_row::<Sprite>(&cs, i)).uv[2] = ZONE_WASTE as f32;
                run.moves += 1;
            }
        }

        if place {
            if let Some(i) = waste_card(&cc) {
                let suit = (*se_row::<Card>(&cc, i)).suit;
                let rank = (*se_row::<Card>(&cc, i)).rank;
                let count = foundation_count(run, suit);
                if rank == count + 1 {
                    (*se_row::<Card>(&cc, i)).zone = ZONE_FOUNDATION;
                    (*se_row::<Sprite>(&cs, i)).pos = foundation_pos(suit, count);
                    (*se_row::<Sprite>(&cs, i)).uv[2] = ZONE_FOUNDATION as f32;
                    set_foundation_count(run, suit, count + 1);
                    run.moves += 1;
                }
            }
        }

        run.stock_count = count_zone(&cc, ZONE_STOCK);
        run.solved = if run.foundation0 == RANKS && run.foundation1 == RANKS && run.foundation2 == RANKS {
            1
        } else {
            0
        };
        0
    }
}

/// The lowest row still in the stock: deal order is row order, so this is
/// always the top of the deck.
unsafe fn next_stock(cc: &Column) -> Option<u32> {
    for i in 0..CARDS {
        if (*se_row::<Card>(cc, i)).zone == ZONE_STOCK {
            return Some(i);
        }
    }
    None
}

/// The one card in the waste, if any — there is never more than one.
unsafe fn waste_card(cc: &Column) -> Option<u32> {
    for i in 0..CARDS {
        if (*se_row::<Card>(cc, i)).zone == ZONE_WASTE {
            return Some(i);
        }
    }
    None
}

unsafe fn count_zone(cc: &Column, zone: u32) -> u32 {
    let mut n = 0;
    for i in 0..CARDS {
        if (*se_row::<Card>(cc, i)).zone == zone {
            n += 1;
        }
    }
    n
}

fn foundation_count(run: &Run, suit: u32) -> u32 {
    match suit {
        0 => run.foundation0,
        1 => run.foundation1,
        _ => run.foundation2,
    }
}

fn set_foundation_count(run: &mut Run, suit: u32, count: u32) {
    match suit {
        0 => run.foundation0 = count,
        1 => run.foundation1 = count,
        _ => run.foundation2 = count,
    }
}

fn foundation_pos(suit: u32, count: u32) -> [f32; 2] {
    [FOUNDATION_X[suit as usize], FOUNDATION_BASE_Y + count as f32 * FOUNDATION_STEP]
}

fn suit_tint(suit: u32) -> [f32; 4] {
    match suit {
        0 => [0.90, 0.25, 0.25, 1.0],
        1 => [0.25, 0.55, 0.90, 1.0],
        _ => [0.30, 0.80, 0.35, 1.0],
    }
}

/// Deal every card face-down into the stock, in an order shuffled by the
/// same seeded LCG every other game here uses, so the deal is reproducible
/// from `run.rng` alone. Idempotent: this only runs at `clock.frame == 0`,
/// since pool rows — unlike this module's own `static`s — already survive a
/// hot reload.
unsafe fn reset(run: &mut Run, cc: &Column, cs: &Column) {
    *run = Run {
        stock_count: CARDS,
        foundation0: 0,
        foundation1: 0,
        foundation2: 0,
        moves: 0,
        solved: 0,
        rng: 12345,
    };

    let mut deck: [(u32, u32); CARDS as usize] = [(0, 0); CARDS as usize];
    let mut k = 0usize;
    for s in 0..SUITS {
        for r in 1..=RANKS {
            deck[k] = (s, r);
            k += 1;
        }
    }
    // Fisher-Yates, driven by `run.rng`.
    for i in (1..CARDS as usize).rev() {
        run.rng = run.rng.wrapping_mul(1664525).wrapping_add(1013904223);
        let j = (run.rng >> 8) as usize % (i + 1);
        deck.swap(i, j);
    }

    for i in 0..CARDS {
        let (suit, rank) = deck[i as usize];
        *se_row::<Card>(cc, i) = Card { suit, rank, zone: ZONE_STOCK };
        *se_row::<Sprite>(cs, i) = Sprite {
            pos: STOCK_POS,
            size: CARD_SIZE,
            tint: suit_tint(suit),
            // `.z` carries zone: `DRAW_INSTANCED` binds one column
            // (COL_SPRITE), and the render module needs face-down/face-up
            // state that otherwise lives only in the `card` component's
            // `zone` field — see render/table.rs.
            uv: [suit as f32, rank as f32, ZONE_STOCK as f32, 0.0],
        };
    }
}
