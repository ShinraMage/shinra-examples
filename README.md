# shinra-examples

Games for the [Shinra Engine](../shinra-engine).

**All game logic lives here.** Every rule, every behaviour and every number
that belongs to a game is a file in this repository. The engine holds none of
it: it provides general essential tools — layouts, stages, a render graph,
slots, input, a clock — and knows nothing about orbits, jumps or dialogue.

`shinra-engine/` is a separate git repository. It is read-only from here. If a
game cannot be expressed with the engine surface as it stands, that is a
missing primitive and a planning decision — not something to fix by teaching
the engine about your game.

## In a browser

The browser player is this repository's ([`web/`](web/README.md)): the page
and the Rust behind it. The engine supplies the replaceable core it is built
on.

```sh
./build.sh                             # with the latest released engine, into _site/
web/site.sh                            # with ../shinra-engine as it is now
python3 -m http.server -d _site 8765
```

`?game=game3` picks a game. On Android, `adb reverse tcp:8765 tcp:8765`, then
open `http://localhost:8765/`.

## The layout rule

> **A `.rs` at depth 1 is a module. Anything deeper is a source file inside
> one.**

There is no `Cargo.toml`, no manifest and no registration table. The tree *is*
the configuration: the CLI walks it, and each depth-1 `.rs` becomes one
`.wasm` module.

Read [`game1/`](game1) before writing anything — it is the worked reference.

```
game1/
├── contract.wit                                   the spec — required
├── asset/   bunny.rs  quad.rs  teapot.rs  bunny/model.obj           M
├── game/    game1.rs                                                 C
├── process/ orbit.rs  spin.rs  breathe.rs  model.rs  math/mod.rs     D
└── render/  solid.rs  ghost.rs  solid/shader.wgsl  ghost/shader.wgsl V
```

One entry point per category:

| file | entry point | what it declares |
|---|---|---|
| `contract.wit` | the WIT package | components, pools and control vars — the whole contract |
| `asset/*.rs` | `se::asset!("path")` | name → bytes, nothing else |
| `game/*.rs` | `extern "C" fn tick(frame) -> u32` | reads input/clock, writes control vars |
| `process/*.rs` | `#[se::stage]` / `#[se::pair]` | a stage; the parameter list *is* the query |
| `render/*.rs` | `extern "C" fn record() -> u32` | a fixed-size command list, plus a linked `.wgsl` |

`asset/`, `game/` and `render/` are **choices**: one module per file, one
loaded at a time, and the CLI/IDE picks which. `process/` is **additive**:
every stage in it builds into one data module, and stages run in file/name
order — a pipeline that needs one stage before another names it so.

A folder named after a sibling `.rs` is **private** to it:
[`render/solid/`](game1/render/solid) belongs to
[`render/solid.rs`](game1/render/solid.rs) alone, reached as `mod shader;`
or an `include_bytes!` of a path inside it. A folder with no matching sibling
is **shared** across the category: [`process/math/`](game1/process/math) is
reachable from any `process/*.rs` as `crate::process::math`.

There is no `bundle/` layer and no `se::layouts!`/`se::buffers!`/`se::graph!`/
`se::control!` macros — an earlier generation of this engine worked that way,
but the contract moved into `contract.wit` and those macros were removed from
`se`. The only entry points a module compiles against today are
`#[se::stage]`, `#[se::pair]` and `se::asset!`; everything else (`tick`,
`record`) is a plain `extern "C" fn` at a fixed name, checked by the host
against the contract.

## Shaders are `.wgsl` files, never strings in `.rs`

WGSL lives in its own file, inside the render module's private folder, and
rides into the module as bytes — not as a Rust string literal:

```rust
// render/solid.rs — V: record commands; the host replays them
#[used]
#[link_section = "se.wgsl"]
static WGSL: [u8; include_bytes!("solid/shader.wgsl").len()] =
    *include_bytes!("solid/shader.wgsl");

#[no_mangle]
pub extern "C" fn record() -> u32 {
    unsafe {
        let cmds = arena::COMMANDS as *mut Command;
        *cmds.add(0) = Command { kind: BEGIN_PASS, ..BLANK };
        *cmds.add(1) = Command {
            kind: DRAW_INSTANCED,
            mesh: match (*(arena::LOOK as *const Look)).asset {
                0 => assets::BUNNY, 1 => assets::QUAD, _ => assets::TEAPOT,
            },
            column: arena::COL_TRANSFORM,
            count: se_pool(arena::POOL_BODIES).len,
            uniform_off: arena::CAMERA, uniform_len: Camera::SIZE, ..BLANK
        };
        *cmds.add(2) = Command { kind: END_PASS, ..BLANK };
        let f = &mut *(arena::FRAME as *mut Frame);
        f.commands = arena::COMMANDS; f.count = 3; f.epoch = f.epoch.wrapping_add(1);
        3
    }
}
```

The host reads the shader out of the `se.wgsl` custom section without
instantiating anything, exactly as it reads an asset. One file per render
module is the current convention — `shader.wgsl` — not a `vs.wgsl`/`fs.wgsl`
split; a module with more than one pass would prefix accordingly, but no game
here needs that yet.

## Build and run

The CLI resolves the engine from `$SHINRA_ENGINE`, falling back to the
workspace the `shinra` binary was built from. Set it so a build never depends
on where the binary came from:

```bash
export SHINRA_ENGINE=/abs/path/to/shinra-engine     # set in the hive .env
```

Then, from this directory:

```bash
# compile every module of the game to .wasm
"$SHINRA_ENGINE/target/debug/shinra" build game1

# build, then run it with the TUI IDE (needs a real terminal)
"$SHINRA_ENGINE/target/debug/shinra" run game1

# render headless and write a PPM to stdout
"$SHINRA_ENGINE/target/debug/shinra" shot game1 -n 3 --size 100x56 > /tmp/game1.ppm
```

`build` writes to `target/shinra/<game>`. Useful options: `-o <dir>` moves the
output, `--release` optimises, `--no-watch` stops `run` rebuilding on change,
`-n <N>` limits frames, `--size <WxH>` sets the headless framebuffer.

`shot` is the check that works anywhere, including CI. `run` drives an
interactive TUI and will fail without a terminal.

### What counts as passing

Exit 0 and **zero** `Validation Error` lines on stderr. A frame that is one
flat colour means nothing drew — that is a failure even at exit 0. When a pass
misbehaves, `SE_DUMP_WGSL=/tmp/wgsl` writes each pass's generated shader.

Do not run `cargo` in the engine repository. The `shinra` binary is prebuilt
and builds `se` itself when it needs to.

## The games

### game1 — orbit

Bodies going round the middle, and the demonstration that swapping one module
changes exactly one thing.

- **The asset slot changes the model.** `bunny`, `quad` and `teapot` all
  publish the same name, `model.obj`. `game/game1.rs` cycles `look.asset` on
  **M**; every render module switches on that field to pick the mesh id for
  its draw. Nothing in `process/` learns it happened, and no orbit phase is
  lost.
- **The render slot changes the look.** `solid` and `render/ghost.rs` both
  record the same three commands (begin pass, one instanced draw, end pass)
  over the same column — they differ only in clear colour and in which
  `shader.wgsl` they link. Which one is active is a build/host choice (the
  IDE's project tree, or which `.wasm` is loaded), not something either module
  reads for itself. `look.graph` exists in `contract.wit` as a place for a
  future in-game look switch, but no render module reads it yet — that wiring
  is not done.
- **Control owns the roster.** `game1.rs` asks for three bodies, then four
  once a second has passed (`look.bodies = if clock.t > 1.0 { 4 } else { 3 }`)
  — a roster change with no spawn call anywhere. `process/orbit.rs` seeds a
  new row's `Orbit`/`Spin`/`Breathe` the first time it sees `radius == 0.0`,
  idempotently, since `start` does not exist as a separate entry point —
  reconciliation happens inline in `tick` at `clock.frame == 0` or on demand.

Also in it: `orbit`, `spin` and `breathe` as three separate stages, so a body
can have one without the others; a `Camera` control var read as a pass
uniform, which is how a camera reaches a shader without the render side being
handed the world; and `Look`, because a module loses its `static`s when it is
hot-swapped, so state that must survive — which model, which roster size — is
a control var, not a variable inside `game1.rs`.

### game2 — runner

A 2D platformer in the shape of Chrome's no-network dinosaur: one runner, a
fixed roster of six cacti, and the ground, all one pool of sprites.

- `process/gravity.rs` is the only stage that falls: `Body.on_ground == 2`
  marks scenery (the ground itself, and parked cacti), which is how a pool
  says "this column does not apply to me" without a second pool or a branch
  in the host.
- `process/scroll.rs` moves a live cactus left and parks it (`live = 0`) once
  it is off the left edge — nothing is ever despawned, so a fixed roster
  behaves like an endless one.
- `process/hit.rs` is a `#[se::pair]` stage: it marks a cactus `live = 2` on
  overlap rather than deciding the run is over itself. `game/game2.rs` reads
  that mark on the next tick and is the only module allowed to end the run,
  since ending the run is a control var write.
- Space, `↑` or `w` jumps; **Enter** restarts after a loss.

### game4 — 小蜜蜂

A small Galaga-style shooter, flat and 2D. The ship fires on its own, like a
雷電 — **←**/**→** (or **A**/**D**) steer and nothing else is needed. A swarm of
thirty-two bees sweeps sideways, drops a step at each wall and speeds up as it
thins; bees drop bombs. Shoot them all to win; get bombed or let the swarm reach
your row and it is over. **Enter** starts again.

One pool holds the ship, bullets, bombs, bees, stars and a progress bar at
fixed row ranges — nothing spawns or despawns, only "parks" (`live = 0`) and
"launches" into a free slot — all drawn by a single instanced call;
`actor.kind` says what a row is and the shader's shape id. `process/fly.rs`
moves everything with a velocity (the ship is steered directly in
`game/game4.rs`, since it has none); `process/hit.rs` is a `#[se::pair]` stage
that runs after `fly` (alphabetical order), testing every pair once and
parking whichever row lost. The rules — firing, the swarm's heading, scoring,
win and loss — live in `game/game4.rs`, the only module allowed to write
`run`.

```
target/debug/shinra run game4
```

### game8 — 畫符

Designed for one finger first. Ghosts close in on a cat, each carrying a shape
(`—`, `|`, `V`, `Λ`, zigzag); draw it anywhere and every ghost bearing it is
gone. Three lives; a tap starts again. `game/game8.rs` reads `input.gesture`
and nothing else of the finger.

## Playing by touch

The engine reports strokes, and also reads a tap as space and enter and a swipe
as that arrow, which is all game2 and game3 need. In game5 a swipe pushes a
tile the way the finger went. game1 takes a swipe
for the next model and a tap for the next look; in game4 the ship follows the
finger; in game6 a tap draws and a swipe up or right places the card.

## Things that will bite you

- A module loses its `static`s when it is hot-swapped. State that must survive
  is a **component or control var**.
- There is no separate `start` entry point. Reconciliation — compare what
  should exist against what does, idempotently — happens inline in `tick`,
  usually gated on `clock.frame == 0`, because `tick` runs again after every
  reload exactly as it does on a normal frame.
- A stage cannot spawn, cannot read assets, and cannot reach a row outside its
  signature. That is deliberate.
- Only control writes input-derived state and the roster length. A process
  stage never invents a new live row; it only marks or parks one control
  already placed.
- Shader-visible fields must be `f32`/`i32`/`u32` and must not be WGSL
  reserved words (`target`, `filter`, `sampler`, …). The engine names the
  offender.
- Modules share nothing across categories, not even constants — a kind id
  used by both `game/game4.rs` and `process/hit.rs` is defined twice, once in
  each file, on purpose.
- The engine's render replay is single-pass today: there is no sampled
  previous-frame buffer to read from yet, so a feedback-style effect (trails,
  ping-pong buffers) is not something a render module can do here.
