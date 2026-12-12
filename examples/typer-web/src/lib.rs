// The page's side of Glyphfall. The game is Caudle (examples/typer.cdl); this
// holds the game between frames, hands it the keys, and paints the shapes it
// answers with into pixels for a canvas.
#[allow(dead_code)]
mod caudle_app {
    include!(concat!(env!("CAUDLE_APP_DIR"), "/caudle_app.rs"));
}

const W: usize = 480;
const H: usize = 300;

// The game, as Caudle made it: held here between frames.
static mut GAME: Option<caudle_app::caudle_host::Kept> = None;
static mut KEYS: [u8; 64] = [0; 64];
static mut FRAME: [u32; W * H] = [0; W * H];
// What the canvas takes: red, green, blue, opacity for each pixel.
static mut RGBA: [u8; W * H * 4] = [0; W * H * 4];

// What a fault said, for the page to show: a fault in the game is a bug.
static mut SAID: String = String::new();

fn said(line: &str) {
    unsafe { (&mut *(&raw mut SAID)).push_str(line) }
}

#[no_mangle]
pub extern "C" fn said_ptr() -> *const u8 {
    unsafe { (&*(&raw const SAID)).as_ptr() }
}

#[no_mangle]
pub extern "C" fn said_len() -> usize {
    unsafe { (&*(&raw const SAID)).len() }
}

/// Where the page writes the keys typed since the last frame.
#[no_mangle]
pub extern "C" fn keys() -> *mut u8 {
    &raw mut KEYS as *mut u8
}

#[no_mangle]
pub extern "C" fn pixels() -> *const u8 {
    &raw const RGBA as *const u8
}

/// Seven numbers to a shape: see `rect` in the game.
fn paint(frame: &mut [u32; W * H], shapes: &[i64]) {
    let (sw, sh) = (W as i64, H as i64);
    for c in shapes.chunks_exact(7) {
        let (kind, x, y, w, h, color, a) = (c[0], c[1], c[2], c[3], c[4], c[5], c[6].clamp(0, 255));
        if kind == 0 {
            let (top, bottom) = (c[5], c[6]);
            for yy in 0..sh {
                let t = yy * 256 / sh;
                let mix = |s: i64| (((top >> s) & 255) * (256 - t) + ((bottom >> s) & 255) * t) >> 8;
                let c = (mix(16) << 16 | mix(8) << 8 | mix(0)) as u32;
                frame[(yy * sw) as usize..((yy + 1) * sw) as usize].fill(c);
            }
            continue;
        }
        for yy in y.max(0)..(y + h).min(sh) {
            for xx in x.max(0)..(x + w).min(sw) {
                let p = &mut frame[(yy * sw + xx) as usize];
                let old = *p as i64;
                let part = |s: i64| {
                    let (was, new) = ((old >> s) & 255, (color >> s) & 255);
                    if kind == 1 { (was * (255 - a) + new * a) / 255 } else { (was + new * a / 255).min(255) }
                };
                *p = (part(16) << 16 | part(8) << 8 | part(0)) as u32;
            }
        }
    }
}

/// One frame: `typed` bytes of keys are waiting, and `seed` starts the first.
#[no_mangle]
pub extern "C" fn frame(typed: usize, seed: f64) {
    static HOOK: std::sync::Once = std::sync::Once::new();
    HOOK.call_once(|| caudle_app::caudle_host::set_fault(said));
    unsafe {
        let waiting: &[u8; 64] = &*(&raw const KEYS);
        let keys = std::str::from_utf8(&waiting[..typed.min(64)]).unwrap_or("");
        let held = &mut *(&raw mut GAME);
        let game = held.take().unwrap_or_else(|| caudle_app::web_new(seed as i64));
        let (next, shapes) = caudle_app::web_frame(&game, keys);
        *held = Some(next);
        let frame = &mut *(&raw mut FRAME);
        paint(frame, &shapes);
        let out = &mut *(&raw mut RGBA);
        for (i, p) in frame.iter().enumerate() {
            out[i * 4] = (p >> 16) as u8;
            out[i * 4 + 1] = (p >> 8) as u8;
            out[i * 4 + 2] = *p as u8;
            out[i * 4 + 3] = 255;
        }
    }
}
