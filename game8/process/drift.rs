//! Ghosts drift. Parked rows and a finished run stay put.

use crate::*;

#[se::stage]
fn drift(a: &mut Actor, s: &mut Sprite) {
    if a.live != 1 || unsafe { (*(arena::RUN as *const Run)).alive } != 1 {
        return;
    }
    let dt = unsafe { (*(arena::CLOCK as *const Clock)).dt };
    s.pos[0] += a.vel[0] * dt;
    s.pos[1] += a.vel[1] * dt;
}
