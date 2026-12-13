# The browser player

`host/lib.rs` runs a game in a browser on the engine's own Rust: `se-vm` loads
the modules on the browser's `WebAssembly`, and `se-gpu` replays the recorded
frame on wgpu's WebGPU backend. There is no WebGL fallback. What input means
(fixed steps, touch strokes, gamepad layout, sound, which game is next) is the
engine's `se-play`, as in the terminal; `index.html` and `player.js` only fetch
files, pass raw input through, play the sounds and drive the frame loop.

A row of key buttons sits under the game; the rest of the page takes strokes.

**Status:** all eight example games run, with wgpu reporting `BrowserWebGpu`
and no GPU errors, on:

- an ASUS Zenfone 9 (Android 13, Adreno 730, Chrome 156) at 60 fps, with **no
  Chrome flags**, matching native `shot` output to within 2 levels per channel;
- an Android 16 x86_64 emulator on SwiftShader (Chromium 161), with the flags
  below.

The same emulator with its GPU passed through to an NVIDIA card finds an
adapter but shows even a plain WebGPU canvas black (`AHardwareBuffer
allocation size (0)`). That is the emulator, not the engine.

A browser holds a shader to the WGSL specification more strictly than native
does: derivatives such as `fwidth` must be taken in uniform control flow.

## Build and serve

```bash
web/site.sh                          # with ../shinra-engine, into _site/
./build.sh                           # with the latest released engine
python3 -m http.server -d _site 8765
```

Open `http://localhost:8765/?game=game1`. `&render=ghost` picks a render
module; `&frames=30` runs that many frames and stops, as `shinra shot` does.
A `v*` tag runs `build.sh` and deploys to
https://shinra-engine.github.io/shinra-examples/.

## Android

```bash
adb reverse tcp:8765 tcp:8765        # device localhost -> this machine
```

`localhost` counts as a secure context, which WebGPU requires.

An emulator whose GPU is SwiftShader reports no WebGPU adapter by default. On a
`userdebug` image, Chromium takes flags from a file:

```bash
adb shell am set-debug-app --persistent org.chromium.chrome
echo "chrome --disable-fre --no-first-run --enable-unsafe-webgpu --ignore-gpu-blocklist --enable-features=Vulkan" \
    | adb shell 'cat > /data/local/tmp/chrome-command-line'
adb shell am force-stop org.chromium.chrome
```

`--enable-unsafe-webgpu` turns off safety checks: use it on a test device only.

## Differences from native

- No fuel budget: a runaway stage hangs the tab.
- No hot reload.
- `Vm::bytes()` copies the whole 20 MiB memory once per frame.
