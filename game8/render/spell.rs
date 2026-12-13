//! One instanced draw over every sprite; the clear turns red when the cat is
//! out of lives.

use crate::render::*;
use crate::*;

#[used]
#[link_section = "se.wgsl"]
static WGSL: [u8; include_bytes!("spell/shader.wgsl").len()] = *include_bytes!("spell/shader.wgsl");

#[no_mangle]
pub extern "C" fn record() -> u32 {
    unsafe {
        let n = se_pool(arena::POOL_SPRITES).len;
        let run = &*(arena::RUN as *const Run);
        let cmds = arena::COMMANDS as *mut Command;
        let (r, g, b) = if run.alive == 1 { (0.04, 0.02, 0.09) } else { (0.16, 0.02, 0.04) };
        *cmds.add(0) = Command { kind: BEGIN_PASS, clear_r: r, clear_g: g, clear_b: b, ..BLANK };
        *cmds.add(1) = Command {
            kind: DRAW_INSTANCED,
            vertices: 6,
            column: arena::COL_SPRITE,
            count: n,
            uniform_off: arena::VIEW,
            uniform_len: View::SIZE,
            ..BLANK
        };
        *cmds.add(2) = Command { kind: END_PASS, ..BLANK };

        let f = &mut *(arena::FRAME as *mut Frame);
        f.commands = arena::COMMANDS;
        f.count = 3;
        f.present = 0;
        f.epoch = f.epoch.wrapping_add(1);
        3
    }
}
