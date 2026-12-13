//! The engine in a browser.
//!
//! The same three modules `shinra run` loads, on the browser's own
//! `WebAssembly` (through `se-vm`), replayed by the same `se-gpu` on wgpu's
//! WebGPU backend, played with the same `se-play` as the terminal: its fixed
//! steps, touch strokes, gamepad mapping, sound and deck. The page only
//! fetches files, passes raw input through and makes the noise.
//!
//! Differences from native: no fuel budget (the Web API has none, so a runaway
//! stage hangs the tab) and no hot reload.

#![cfg(target_arch = "wasm32")]

use se_gpu::present::Presenter;
use se_gpu::{command, Gpu};
use se_play::deck::Deck;
use se_play::sound::{self, AudioSink};
use se_play::step::Stepper;
use se_play::touch::Finger;
use se_vm::input::{Keys, Pad};
use se_vm::memory::Slot;
use se_vm::Vm;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use wasm_bindgen::prelude::*;

/// Rows per pool, as `se-cli` places them.
const ROWS: u32 = 1024;
/// A surface format every WebGPU canvas accepts.
const SURFACE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// The canvas is 8:5; a finger's positions are kept in units of its height.
const WIDE: f32 = 1.6;

fn js(e: impl std::fmt::Display) -> JsError {
    JsError::new(&format!("{e:#}"))
}

struct Screen {
    gpu: Gpu,
    surface: wgpu::Surface<'static>,
    presenter: Presenter,
}

/// Sounds the game asked for, waiting for the page to play them.
#[derive(Default)]
struct PageSink(Vec<(Vec<u8>, f32)>);

impl AudioSink for PageSink {
    fn play(&mut self, bytes: &[u8], gain: f32) {
        self.0.push((bytes.to_vec(), gain));
    }
}

/// Which of `count` games is `delta` swipes from `current`.
#[wasm_bindgen]
pub fn step_deck(count: u32, current: u32, delta: i32) -> u32 {
    let mut deck = Deck::new(vec![(); count as usize]);
    deck.current = current as usize;
    deck.step(delta);
    deck.current as u32
}

#[wasm_bindgen]
pub struct Player {
    vm: Vm,
    screen: Option<Screen>,
    /// Simulation frames run so far.
    index: u32,
    stepper: Stepper,
    finger: Finger,
    /// Keys and pad buttons held at the last draw, for the edges.
    was: u32,
    pad_was: u32,
    sounds: PageSink,
    /// Validation and other errors the device reported on its own.
    gpu_errors: Arc<AtomicU32>,
}

#[wasm_bindgen]
impl Player {
    #[wasm_bindgen(constructor)]
    pub fn new(contract_wasm: &[u8]) -> Result<Player, JsError> {
        std::panic::set_hook(Box::new(|p| web_sys::console::error_1(&p.to_string().into())));
        Ok(Player {
            vm: Vm::new(contract_wasm, ROWS).map_err(js)?,
            screen: None,
            index: 0,
            stepper: Stepper::default(),
            finger: Finger::default(),
            was: 0,
            pad_was: 0,
            sounds: PageSink::default(),
            gpu_errors: Arc::default(),
        })
    }

    /// Put a module in the `game`, `process` or `render` slot.
    pub fn load(&mut self, slot: &str, name: &str, bytes: Vec<u8>) -> Result<(), JsError> {
        let slot = Slot::ALL
            .into_iter()
            .find(|s| s.name() == slot)
            .ok_or_else(|| JsError::new(&format!("no slot `{slot}`")))?;
        self.vm.load(slot, name, bytes).map_err(js)
    }

    /// Run frame 0 and build the pipeline for what the render module draws,
    /// onto `canvas`, at the canvas's own size.
    pub async fn start(
        &mut self,
        canvas: web_sys::HtmlCanvasElement,
        contract_wgsl: String,
    ) -> Result<(), JsError> {
        self.vm.frame(0).map_err(js)?;
        let render = self.vm.module(Slot::Render).ok_or_else(|| JsError::new("no render module"))?;
        let wgsl = se_contract::wasm::section(&render.bytes, "se.wgsl").map_err(js)?;
        let wgsl = std::str::from_utf8(wgsl).map_err(js)?;
        let shader = format!("{contract_wgsl}\n{wgsl}");

        // WebGPU only: there is no WebGL fallback to slide into unnoticed.
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU,
            ..Default::default()
        });
        let (width, height) = (canvas.width(), canvas.height());
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(js)?;
        let gpu =
            Gpu::from_instance(&instance, Some(&surface), &self.vm.meta, &shader, width, height)
                .await
                .map_err(js)?;
        let errors = self.gpu_errors.clone();
        gpu.device.on_uncaptured_error(Arc::new(move |e| {
            errors.fetch_add(1, Ordering::Relaxed);
            web_sys::console::error_1(&format!("wgpu: {e}").into());
        }));
        surface.configure(
            &gpu.device,
            &wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format: SURFACE,
                width,
                height,
                present_mode: wgpu::PresentMode::Fifo,
                desired_maximum_frame_latency: 2,
                alpha_mode: wgpu::CompositeAlphaMode::Opaque,
                view_formats: vec![],
            },
        );
        let presenter = Presenter::new(&gpu, SURFACE);
        self.screen = Some(Screen { gpu, surface, presenter });
        Ok(())
    }

    /// One asset, by id: meshes and images go to the GPU, anything else into
    /// the arena as a blob. Call after `start`.
    pub fn asset(&mut self, id: u32, name: &str, bytes: &[u8]) -> Result<(), JsError> {
        self.vm.check_contract(name, bytes).map_err(js)?;
        let payload = se_contract::wasm::section(bytes, "se.asset").map_err(js)?;
        let kind = se_contract::wasm::section(bytes, "se.asset.kind")
            .ok()
            .and_then(|k| std::str::from_utf8(k).ok())
            .unwrap_or("");
        match se_gpu::resources::decode(kind, payload).map_err(js)? {
            Some(r) => self.screen.as_mut().ok_or_else(not_started)?.gpu.set_resource(id, r),
            None => {
                self.vm.put_blob(id, payload).map_err(js)?;
            }
        }
        Ok(())
    }

    /// The finger is down at `x`,`y`, as fractions of the canvas (it may be
    /// outside it: the whole page takes strokes). Every position, in order,
    /// before the `frame` that follows. Not from an event handler: the player
    /// is borrowed while `done` is awaited, and a call then throws.
    pub fn touch(&mut self, x: f32, y: f32) {
        self.finger.point([x * WIDE, y]);
    }

    /// One displayed frame: advance by whole fixed steps for `dt` seconds of
    /// real time, then draw. `held` is the keys down now (with any pressed
    /// and let go since the last frame); `x`,`y`,`down` the finger;
    /// `buttons`/`axes` a standard gamepad's, or zero and empty.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        dt: f32,
        held: u32,
        x: f32,
        y: f32,
        down: bool,
        buttons: u32,
        axes: &[f32],
    ) -> Result<(), JsError> {
        let mouse = [x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)];
        let mut keys = Keys::from_held(held, self.was, mouse, down);
        self.was = held;
        self.finger.update(down, |p| [(p[0] / WIDE).clamp(0.0, 1.0), p[1].clamp(0.0, 1.0)], &mut keys);
        let mut sticks = [0.0; 4];
        for (s, a) in sticks.iter_mut().zip(axes) {
            *s = *a;
        }
        let pad: Pad = se_play::pad::standard(buttons, sticks, self.pad_was);
        self.pad_was = pad.down;

        let draw = self.stepper.draw(dt, keys, pad);
        if draw.steps == 0 {
            self.vm.set_input(draw.keys(0)).map_err(js)?;
            self.vm.record_only().map_err(js)?;
        }
        for i in 0..draw.steps {
            self.vm.set_input(draw.keys(i)).map_err(js)?;
            self.vm.set_pad(draw.pad(i)).map_err(js)?;
            self.vm.frame(self.index).map_err(js)?;
            self.index += 1;
            if let Some(event) = self.vm.take_sound().map_err(js)? {
                if let Err(w) = sound::dispatch(&self.vm, event, &mut self.sounds) {
                    web_sys::console::warn_1(&w.into());
                }
            }
        }
        for o in self.vm.take_overruns() {
            web_sys::console::warn_1(&o.into());
        }
        self.draw()
    }

    /// Sounds asked for since the last call, as `[bytes, gain]` pairs.
    pub fn take_sounds(&mut self) -> js_sys::Array {
        std::mem::take(&mut self.sounds.0)
            .into_iter()
            .map(|(bytes, gain)| {
                js_sys::Array::of2(&js_sys::Uint8Array::from(bytes.as_slice()), &JsValue::from_f64(gain as f64))
            })
            .collect()
    }

    /// Exactly what `shinra shot -n frames` does after `start`, so the two
    /// pictures can be compared pixel for pixel.
    pub fn run_frames(&mut self, frames: u32) -> Result<(), JsError> {
        for f in 0..frames.max(1) {
            self.vm.frame(f).map_err(js)?;
            self.draw()?;
        }
        self.index = frames.max(1);
        Ok(())
    }

    /// The last frame drawn, RGBA8, read back from the GPU.
    pub async fn pixels(&self) -> Result<Vec<u8>, JsError> {
        let screen = self.screen.as_ref().ok_or_else(not_started)?;
        screen.gpu.pixels_async().await.map_err(js)
    }

    /// Resolves when the GPU has finished the work submitted so far.
    pub async fn done(&self) {
        if let Some(s) = &self.screen {
            s.gpu.work_done().await;
        }
    }

    /// What wgpu says it is running on.
    pub fn backend(&self) -> String {
        match &self.screen {
            Some(s) => format!("{:?} {}", s.gpu.backend, s.gpu.adapter()),
            None => "not started".to_string(),
        }
    }

    pub fn gpu_errors(&self) -> u32 {
        self.gpu_errors.load(Ordering::Relaxed)
    }

    pub fn frames(&self) -> u32 {
        self.index
    }
}

impl Player {
    fn draw(&mut self) -> Result<(), JsError> {
        // `bytes()` copies the whole memory on the web, so take it once.
        let mem = self.vm.bytes();
        let (cmds, _) = command::read(&self.vm.meta, mem).map_err(js)?;
        let s = self.screen.as_mut().ok_or_else(not_started)?;
        s.gpu.replay(&self.vm.meta, &self.vm.world, mem, &cmds).map_err(js)?;
        let frame = s.surface.get_current_texture().map_err(js)?;
        let view = frame.texture.create_view(&Default::default());
        s.presenter.present(&s.gpu, &view);
        frame.present();
        Ok(())
    }
}

fn not_started() -> JsError {
    JsError::new("call start() first")
}
