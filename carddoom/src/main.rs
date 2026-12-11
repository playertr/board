//! carddoom: Doom (doomgeneric engine) on a PROXmobil3, controlled by how long a card is held
//! on the NFC reader. While a card is held, a wheel of actions cycles along the bottom of the
//! screen; lifting the card performs the highlighted action. A quick tap fires.
//!
//! Env: CARDDOOM_STEP_MS (wheel step, default 700), CARDDOOM_LIFT_LAG_MS (reader removal latency
//! to compensate for, default 0), CARDDOOM_IDLE_S (quit after this long without a card, default 180).
//! `carddoom --probe` prints timestamped reader events instead of running the game.

use std::collections::VecDeque;
use std::ffi::{c_char, c_int, CString};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const SCREEN_W: usize = 800;
const SCREEN_H: usize = 480;
const DOOM_W: usize = 640;
const DOOM_H: usize = 400;
const DOOM_X: usize = (SCREEN_W - DOOM_W) / 2;
const DOOM_Y: usize = (SCREEN_H - DOOM_H) / 2;

// doomkeys.h
const KEY_RIGHTARROW: u8 = 0xae;
const KEY_LEFTARROW: u8 = 0xac;
const KEY_UPARROW: u8 = 0xad;
const KEY_DOWNARROW: u8 = 0xaf;
const KEY_USE: u8 = 0xa2;
const KEY_FIRE: u8 = 0xa3;
const KEY_ESCAPE: u8 = 27;
const KEY_ENTER: u8 = 13;

#[derive(Clone, Copy, PartialEq)]
enum Action { Fire, Forward, Left, Right, Use, Back, Menu }

const WHEEL: [(Action, &str); 7] = [
    (Action::Fire, "FIRE"),
    (Action::Forward, "FWD"),
    (Action::Left, "LEFT"),
    (Action::Right, "RIGHT"),
    (Action::Use, "OPEN"),
    (Action::Back, "BACK"),
    (Action::Menu, "MENU"),
];

struct Input {
    held_since: Option<Instant>,
    queue: VecDeque<(bool, u8)>,
    releases: Vec<(Instant, u8)>,
    last_card: Instant,
    last_action: Option<(usize, Instant)>,
}

struct Fb {
    ptr: *mut u32,
    stride_px: usize,
    yoff: usize,
}
unsafe impl Send for Fb {}
unsafe impl Sync for Fb {}

static START: OnceLock<Instant> = OnceLock::new();
static INPUT: OnceLock<Mutex<Input>> = OnceLock::new();
static FB: OnceLock<Fb> = OnceLock::new();

fn env_ms(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}
fn step() -> Duration { Duration::from_millis(env_ms("CARDDOOM_STEP_MS", 700)) }
fn lift_lag() -> Duration { Duration::from_millis(env_ms("CARDDOOM_LIFT_LAG_MS", 0)) }
fn input() -> std::sync::MutexGuard<'static, Input> { INPUT.get().unwrap().lock().unwrap() }

fn wheel_index(held: Duration) -> usize {
    (held.as_millis() / step().as_millis().max(1)) as usize % WHEEL.len()
}

fn card_on() {
    let mut i = input();
    let now = Instant::now();
    i.last_card = now;
    if i.held_since.is_none() {
        i.held_since = Some(now);
    }
}

fn card_off() {
    let mut i = input();
    let now = Instant::now();
    i.last_card = now;
    let Some(since) = i.held_since.take() else { return };
    let held = now.saturating_duration_since(since).saturating_sub(lift_lag());
    // A card left on the reader for several laps of the wheel is ignored.
    if held > step() * (WHEEL.len() as u32) * 3 {
        return;
    }
    let idx = wheel_index(held);
    i.last_action = Some((idx, now));
    let mut tap = |keys: &[u8], ms: u64| {
        for &k in keys {
            i.queue.push_back((true, k));
            i.releases.push((now + Duration::from_millis(ms), k));
        }
    };
    match WHEEL[idx].0 {
        // Fire also confirms menus ("Enter") and "Are you sure? (y/n)" prompts.
        Action::Fire => tap(&[KEY_FIRE, KEY_ENTER, b'y'], 200),
        Action::Forward => tap(&[KEY_UPARROW], 650),
        Action::Back => tap(&[KEY_DOWNARROW], 450),
        Action::Left => tap(&[KEY_LEFTARROW], 300),
        Action::Right => tap(&[KEY_RIGHTARROW], 300),
        Action::Use => tap(&[KEY_USE], 200),
        Action::Menu => tap(&[KEY_ESCAPE], 120),
    }
}

fn nfc_thread(probe: bool) {
    use feigctrl::ULSubcommand::Read;
    use feigctrl::ULSubcommandReply::{CardEnteredField, CardLeftField};
    use feigctrl::{Feig, Message, MessageReply};
    let t0 = Instant::now();
    loop {
        let Ok(mut nfc) = Feig::new() else {
            std::thread::sleep(Duration::from_secs(1));
            continue;
        };
        let _ = nfc.send(Message::ProxCardFunction(10, 1)); // enable NTAG/Ultralight
        let mut errors = 0;
        loop {
            // Occasional unparseable frames are skipped; only re-open the port if they persist.
            let Ok(msg) = nfc.receive() else {
                errors += 1;
                if errors > 5 { break }
                continue;
            };
            errors = 0;
            if probe && !matches!(msg, MessageReply::Heartbeat(_) | MessageReply::StatusReply(_)) {
                let s = format!("{msg:?}");
                println!("{:>8} ms  {}", t0.elapsed().as_millis(), &s[..s.len().min(110)]);
            }
            match msg {
                MessageReply::Heartbeat(_) => {
                    let _ = nfc.send(Message::Status);
                }
                MessageReply::UnhandledCard(..) | MessageReply::DESFireRead(_) => card_on(),
                MessageReply::DESFireCardRemoved() => card_off(),
                // ORCA (DESFire) removal shows up as an EMV status update with 0x15 at byte 11.
                MessageReply::EMVStatus(ref d) if d.get(11) == Some(&0x15) => card_off(),
                MessageReply::UltralightReply(CardEnteredField(_)) => {
                    card_on();
                    // Same follow-up read the departure board does; the reader then reports removal.
                    let _ = nfc.send(Message::UltralightCommand(Read { start_page: 0, num_pages: 4 }));
                }
                MessageReply::UltralightReply(CardLeftField) => card_off(),
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

// ---- drawing helpers (XRGB8888, matches the PM3 framebuffer) ----

fn fill(fb: &Fb, x: usize, y: usize, w: usize, h: usize, c: u32) {
    for row in y..(y + h).min(SCREEN_H) {
        let base = (fb.yoff + row) * fb.stride_px;
        for col in x..(x + w).min(SCREEN_W) {
            unsafe { *fb.ptr.add(base + col) = c };
        }
    }
}

fn text(fb: &Fb, x: usize, y: usize, s: &str, scale: usize, c: u32) {
    use font8x8::legacy::BASIC_LEGACY;
    for (n, ch) in s.chars().enumerate() {
        let glyph = BASIC_LEGACY.get(ch as usize).copied().unwrap_or([0; 8]);
        for (gy, bits) in glyph.iter().enumerate() {
            for gx in 0..8 {
                if bits >> gx & 1 == 1 {
                    fill(fb, x + (n * 8 + gx) * scale, y + gy * scale, scale, scale, c);
                }
            }
        }
    }
}

fn text_w(s: &str, scale: usize) -> usize { s.len() * 8 * scale }

fn draw_overlay(fb: &Fb) {
    let (held, last) = {
        let i = input();
        (i.held_since.map(|t| t.elapsed()), i.last_action)
    };
    // Top band: instructions.
    fill(fb, 0, 0, SCREEN_W, DOOM_Y, 0);
    let hint = match held {
        Some(_) => "LIFT CARD TO DO THE YELLOW ONE",
        None => "TAP CARD = FIRE    HOLD = PICK A MOVE",
    };
    text(fb, (SCREEN_W - text_w(hint, 2)) / 2, 12, hint, 2, 0xC0C0C0);

    // Bottom band: the action wheel.
    let y0 = DOOM_Y + DOOM_H;
    fill(fb, 0, y0, SCREEN_W, SCREEN_H - y0, 0);
    let sel = held.map(wheel_index);
    let flash = last.filter(|(_, t)| t.elapsed() < Duration::from_millis(500)).map(|(i, _)| i);
    let gap = 16;
    let total: usize = WHEEL.iter().map(|(_, l)| text_w(l, 2) + 12).sum::<usize>() + gap * (WHEEL.len() - 1);
    let mut x = (SCREEN_W - total) / 2;
    for (n, (_, label)) in WHEEL.iter().enumerate() {
        let w = text_w(label, 2) + 12;
        let (bg, fg) = if sel == Some(n) {
            (0xFFD000, 0x000000)
        } else if sel.is_none() && flash == Some(n) {
            (0x30C030, 0x000000)
        } else {
            (0x202020, 0x909090)
        };
        fill(fb, x, y0 + 8, w, 26, bg);
        text(fb, x + 6, y0 + 13, label, 2, fg);
        if sel == Some(n) {
            // progress toward the next item
            let frac = (held.unwrap().as_millis() % step().as_millis().max(1)) as f32 / step().as_millis().max(1) as f32;
            fill(fb, x, y0 + 35, (w as f32 * frac) as usize, 3, 0xFFD000);
        }
        x += w + gap;
    }
}

// ---- doomgeneric platform layer ----

extern "C" {
    static DG_ScreenBuffer: *mut u32;
    fn doomgeneric_Create(argc: c_int, argv: *mut *mut c_char);
    fn doomgeneric_Tick();
}

#[no_mangle]
pub extern "C" fn DG_Init() {
    unsafe {
        let fd = libc::open(c"/dev/fb0".as_ptr(), libc::O_RDWR);
        assert!(fd >= 0, "open /dev/fb0");
        let mut var: [u32; 40] = [0; 40]; // struct fb_var_screeninfo (160 bytes)
        libc::ioctl(fd, 0x4600 /* FBIOGET_VSCREENINFO */, var.as_mut_ptr());
        let (xres_virtual, yres_virtual, yoffset, bpp) = (var[2], var[3], var[5], var[6]);
        assert_eq!(bpp, 32, "expected a 32bpp framebuffer");
        let len = (xres_virtual * yres_virtual * 4) as usize;
        let ptr = libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, fd, 0);
        assert!(ptr != libc::MAP_FAILED, "mmap fb");
        let fb = Fb { ptr: ptr as *mut u32, stride_px: xres_virtual as usize, yoff: yoffset as usize };
        fill(&fb, 0, 0, SCREEN_W, SCREEN_H, 0);
        let _ = FB.set(fb);
    }
}

#[no_mangle]
pub extern "C" fn DG_DrawFrame() {
    let fb = FB.get().unwrap();
    unsafe {
        let src = DG_ScreenBuffer;
        for y in 0..DOOM_H {
            std::ptr::copy_nonoverlapping(
                src.add(y * DOOM_W),
                fb.ptr.add((fb.yoff + DOOM_Y + y) * fb.stride_px + DOOM_X),
                DOOM_W,
            );
        }
    }
    draw_overlay(fb);
}

#[no_mangle]
pub extern "C" fn DG_SleepMs(ms: u32) {
    std::thread::sleep(Duration::from_millis(ms as u64));
}

#[no_mangle]
pub extern "C" fn DG_GetTicksMs() -> u32 {
    START.get().unwrap().elapsed().as_millis() as u32
}

#[no_mangle]
pub extern "C" fn DG_GetKey(pressed: *mut c_int, key: *mut u8) -> c_int {
    let mut i = input();
    let now = Instant::now();
    let mut due = Vec::new();
    i.releases.retain(|&(t, k)| if t <= now { due.push(k); false } else { true });
    for k in due {
        i.queue.push_back((false, k));
    }
    match i.queue.pop_front() {
        Some((p, k)) => unsafe {
            *pressed = p as c_int;
            *key = k;
            1
        },
        None => 0,
    }
}

#[no_mangle]
pub extern "C" fn DG_SetWindowTitle(_title: *const c_char) {}

fn main() {
    START.set(Instant::now()).unwrap();
    INPUT
        .set(Mutex::new(Input {
            held_since: None,
            queue: VecDeque::new(),
            releases: Vec::new(),
            last_card: Instant::now(),
            last_action: None,
        }))
        .ok();

    if std::env::args().any(|a| a == "--probe") {
        nfc_thread(true);
        return;
    }
    std::thread::spawn(|| nfc_thread(false));

    let idle = Duration::from_secs(env_ms("CARDDOOM_IDLE_S", 180));
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(5));
        let i = input();
        if i.held_since.is_none() && i.last_card.elapsed() > idle {
            std::process::exit(0);
        }
    });

    let args: Vec<*mut c_char> = std::env::args()
        .map(|a| CString::new(a).unwrap().into_raw())
        .chain(std::iter::once(std::ptr::null_mut()))
        .collect();
    let args = Box::leak(args.into_boxed_slice());
    unsafe {
        doomgeneric_Create((args.len() - 1) as c_int, args.as_mut_ptr());
        loop {
            doomgeneric_Tick();
        }
    }
}
