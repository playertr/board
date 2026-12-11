use board::{Arrival, fetch_with_retry, format_time, recalculate_and_filter};
use slint::{Model, VecModel};
use slint::Image;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::rc::Rc;
use std::time::{Duration, Instant};
use include_assets::{NamedArchive, include_dir};
#[cfg(feature = "proxmobil3")]
use {
    slint_backend_linuxfb::LinuxFbPlatformBuilder,
};
#[cfg(feature = "desktop")]
use std::io;
use {
    std::io::{BufReader, BufRead},
    std::thread,
    tokio::sync::mpsc,
};

static ARCHIVE: std::sync::LazyLock<NamedArchive> = std::sync::LazyLock::new(|| {
    return NamedArchive::load(include_dir!("assets"));
});

slint::slint! {
import {LineEdit, TextEdit, StandardButton, HorizontalBox} from "std-widgets.slint";
export struct ArrivalData {
    destination: string,
    time: string,
    route_color: color,
    route_label: string,
    real_time: bool,
    rail: bool,
    linebullet_text_color: color,
    has_linebullet_img: bool,
    linebullet_img: image,
}

export struct ArcSeg { img: image, x: length, y: length, on: bool }

export component MainUI inherits Window {
    title: "Departures Board";
    default-font-family: "Berthold Akzidenz Grotesk";
    in-out property <[ArrivalData]> arrivals;
    in-out property <string> current_time;
    in-out property <string> stop_name;
    in-out property <bool> show_loading_screen;
    in-out property <bool> show_logo;
    in-out property <[ArcSeg]> doom_segs;

    background: black;
    width: 800px;
    height: 480px;

    Rectangle {
        width: 800px;
        height: 480px;
        background: black;
        visible: show_loading_screen;

        VerticalLayout {
            alignment: center;
            spacing: 36px;
            HorizontalLayout {
                alignment: center;
                visible: show_logo;
                height: show_logo ? 264px : 0px;
                Image {
                    source: @image-url("orca.svg");
                    width: 440px;
                    height: 264px;
                    image-fit: contain;
                }
            }
            Text {
                text: stop_name;
                horizontal-alignment: center;
                vertical-alignment: center;
                color: white;
                font-size: 40px;
            }
        }
    }

    VerticalLayout {
        alignment: start;
        padding-left: 30px;
        padding-right: 30px;
        padding-top: 10px;
        padding-bottom: 30px;
        spacing: 10px;
        visible: !show_loading_screen;

        // Header: time left-aligned, stop name centered
        Rectangle {
            height: 40px;

            // Time on the left
            Text {
                x: 0;
                text: current_time;
                font-size: 24pt;
                font-weight: 800;
                color: white;
                vertical-alignment: center;
            }

            // Stop name centered
            Text {
                text: stop_name;
                font-size: 24pt;
                font-weight: 800;
                color: white;
                horizontal-alignment: center;
                vertical-alignment: center;
                width: 100%;
            }
        }

        for arrival in arrivals: HorizontalLayout {
            spacing: 15px;
            height: 60px;

            // Linebullet
            HorizontalLayout{
                width: 75px;
                Rectangle {} // Center image
                Image {
                    visible: arrival.has_linebullet_img;
                    source: arrival.linebullet_img;
                    height: 50px;
                    width: arrival.has_linebullet_img ? 75px : 0px;
                    horizontal-alignment: center;
                    vertical-alignment: center;
                    image-fit: contain;
                } 

                Rectangle {
                    visible: !arrival.has_linebullet_img;
                    width: arrival.has_linebullet_img ? 0px : 75px;
                    height: 50px;
                    background: arrival.route_color;
                    border-radius: arrival.rail ? 25px : 0px;
                    VerticalLayout {
                        Rectangle {} // Make it look centered
                        Text {
                            text: arrival.route_label;
                            font-size: 28pt;
                            font-weight: 800;
                            color: arrival.linebullet-text-color;
                            horizontal-alignment: center;
                            vertical-alignment: center;
                        }
                    }
                }
                Rectangle {} // Center image
            }

            // Destination
            Text {
                text: arrival.destination;
                font-size: 30pt;
                font-weight: 800;
                color: white;
                vertical-alignment: center;
                horizontal-alignment: left;
                horizontal-stretch: 1;
                overflow: elide;
            }

            HorizontalLayout {
                padding-bottom: 8px;
                spacing: 7px;
                alignment: end;
                // cross-axis-alignment: end; // 1.18.1 only

                // Not-Realtime Indicator
                VerticalLayout {
                    visible: !arrival.real_time;
                    alignment: end;
                    padding-bottom: 10px;
                    max-width: 25px;
                    Image {
                        source: @image-url("scheduled.svg");
                        // height: 20px;
                        // horizontal-alignment: right;
                        // vertical-alignment: center;
                        colorize: arrival.time=="Now" ? orange : white;
                    }
                }

                // Time
                Text {
                    text: arrival.time;
                    font-size: 25pt;
                    font-weight: 800;
                    color: arrival.time=="Now" ? orange : white;
                    vertical-alignment: bottom;
                    horizontal-alignment: right;
                }
            }
        }
    }

    // Doom easter egg: an arc fills over the current screen while a card is held. It is made of
    // small pre-rendered segments, each with its own on flag, so a step repaints only the one
    // segment that changed (a shared counter would dirty, and redraw, the whole ring every step).
    for seg in doom_segs: Image {
        x: seg.x;
        y: seg.y;
        source: seg.img;
        visible: seg.on;
    }
}
}

struct State {
    main_ui: MainUI,
    stop_ids: RefCell<Vec<String>>,
    cache: RefCell<HashMap<String, Vec<Arrival>>>,
    raw_arrivals: RefCell<Vec<Arrival>>,
    clock_offset_ms: Cell<i64>,
    arrivals_model: Rc<VecModel<ArrivalData>>,
    // Show departures (and poll the API) only until this instant after a tap.
    active_until: Cell<Option<Instant>>,
}

const IDLE_TEXT: &str = "Tap your ORCA card";

fn active_duration() -> Duration {
    let min = std::env::var("BOARD_ACTIVE_MIN").ok().and_then(|s| s.parse::<u64>().ok()).unwrap_or(10);
    Duration::from_secs(min * 60)
}

async fn fetch_arrivals(state: &State) {
    let mut all_arrivals: Vec<Arrival> = Vec::new();

    let stop_ids = state.stop_ids.borrow().clone();
    for stop_id in stop_ids.iter() {
        match fetch_with_retry(stop_id).await {
            Ok((arrivals, clock_offset)) => {
                state.clock_offset_ms.set(clock_offset);
                state.cache.borrow_mut().insert(stop_id.to_owned(), arrivals.clone());
                all_arrivals.extend(arrivals);
            }
            Err(_) => {
                let cached = state.cache.borrow().get(stop_id).cloned();
                if let Some(cached) = cached {
                    all_arrivals.extend(cached.clone());
                }
            }
        }
    }

    *state.raw_arrivals.borrow_mut() = all_arrivals;
    refresh_display(state);
}

fn refresh_display(state: &State) {
    let mut arrivals = state.raw_arrivals.borrow().clone();
    recalculate_and_filter(&mut arrivals, state.clock_offset_ms.get());

    let model = &state.arrivals_model.clone();
    for (i, a) in arrivals.iter().enumerate() {
        let [r, g, b] = a.route_color;
        let text_color = get_readable_text_color(r, g, b);
        let (has_linebullet_img, linebullet_img_src) = get_linebullet_src(a.route_id.clone());
        let data = ArrivalData {
            destination: a.destination.clone().into(),
            time: format_time(a.minutes).replace("m", " min").into(),
            route_color: slint::Color::from_rgb_u8(r, g, b),
            route_label: a.route_label.clone().into(),
            real_time: a.real_time.clone(),
            rail: a.trip_id.clone().contains("Rail") || a.route_label.clone().contains("Streetcar"),
            linebullet_text_color: slint::Color::from_rgb_u8(text_color.0, text_color.1, text_color.2),
            has_linebullet_img: has_linebullet_img.clone(),
            linebullet_img: Image::load_from_svg_data(
                ARCHIVE.get(&linebullet_img_src.as_str()).unwrap()
            ).expect("Invalid linebullet image path"),
        };
        if i < model.row_count() {
            model.set_row_data(i, data);
        } else {
            model.push(data);
        }
    }
    while model.row_count() > arrivals.len() {
        model.remove(model.row_count() - 1);
    }
}

fn log(file: &mut File, startup_time: Instant, message: String) {
    file.write(&format!("{} {}\n", startup_time.elapsed().as_secs(), message).into_bytes()).unwrap();
}

fn main() {
    let mut log_file = File::create("log_board.txt").unwrap();
    let startup_time = Instant::now();
    log(&mut log_file, startup_time, "Startup".to_string());

    let stop_ids: Vec<String> = Vec::new();

    let rt = tokio::runtime::Runtime::new().unwrap();
    let _tokio = rt.enter();

    #[cfg(feature = "proxmobil3")]
    {
        let platform = LinuxFbPlatformBuilder::new()
            .with_framebuffer("/dev/fb0")
            .with_input_autodiscovery(true)
            .build()
            .unwrap();
        slint::platform::set_platform(Box::new(platform)).unwrap();
    }

    let arrivals_model = Rc::new(VecModel::<ArrivalData>::default());
    let main_ui = MainUI::new().unwrap();
    if std::env::var("BOARD_DOOM_AFTER_S").is_ok() {
        // Ring of 400 px centred on the 800x480 screen.
        let segs: Vec<ArcSeg> = DoomRing::new(400)
            .segments(DOOM_SEGS)
            .into_iter()
            .map(|(buf, x, y)| ArcSeg { img: slint::Image::from_rgba8(buf), x: (200 + x) as f32, y: (40 + y) as f32, on: false })
            .collect();
        main_ui.set_doom_segs(Rc::new(VecModel::from(segs)).into());
    }
    main_ui.set_arrivals(arrivals_model.clone().into());

    let state = Rc::new(State {
        main_ui,
        stop_ids: RefCell::new(stop_ids),
        cache: RefCell::new(HashMap::new()),
        raw_arrivals: RefCell::new(Vec::new()),
        clock_offset_ms: Cell::new(0),
        arrivals_model,
        active_until: Cell::new(None),
    });

    state.main_ui.set_show_loading_screen(true);
    state.main_ui.set_show_logo(true);

    #[cfg(feature = "proxmobil3")]
    state.main_ui.set_stop_name(IDLE_TEXT.into());

    #[cfg(feature = "desktop")]
    state.main_ui.set_stop_name("Set stop from command line".into());

    // Update clock + refresh display every 10s
    {
        let state = state.clone();
        slint::spawn_local(async move {
            let mut tick = 0u32;
            loop {
                let now = chrono::Local::now();
                state.main_ui.set_current_time(now.format("%H:%M:%S").to_string().into());
                if tick % 10 == 0 {
                    refresh_display(&state);
                }
                // Idle timeout: go back to the tap prompt and stop polling the API.
                if let Some(until) = state.active_until.get() {
                    if Instant::now() > until {
                        state.active_until.set(None);
                        state.stop_ids.borrow_mut().clear();
                        state.main_ui.set_stop_name(IDLE_TEXT.into());
                        state.main_ui.set_show_logo(true);
                        state.main_ui.set_show_loading_screen(true);
                    }
                }
                tick = tick.wrapping_add(1);
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        })
        .unwrap();
    }

    // Sync system clock from HTTP every 5 minutes
    slint::spawn_local(board::clock::run_clock_sync()).unwrap();

    // Fetch from API every 60s
    {
        let state = state.clone();
        slint::spawn_local(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                if state.active_until.get().is_some() {
                    fetch_arrivals(&state).await;
                }
            }
        })
        .unwrap();
    }

    // Fetch stop information from QR reader or command line
    let (tx, mut rx) = mpsc::unbounded_channel();
    let tx3 = tx.clone();
    // BOARD_QR=0 disables the QR/barcode scanner (and doesn't open its serial port).
    let qr_enabled = std::env::var("BOARD_QR").map(|v| v != "0").unwrap_or(true);
    if qr_enabled { thread::spawn(move || {
        #[cfg(feature = "proxmobil3")]
        let scanner = File::open("/dev/ttyUSB0").expect("Couldn't open file");

        #[cfg(feature = "desktop")]
        let scanner = io::stdin();
        let mut reader = BufReader::new(scanner);

        loop {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break, // EOF or read error
                Ok(_) => {}
            }
            let line = line
                .trim_start_matches(['\r', '\n'])
                .trim_end_matches(['\r', '\n'])
                .to_owned();
            let info = line.split_once(':');
            if info == None {continue;}
            let info_u = info.unwrap();

            let stop_ids: Vec<String> = info_u.1.split_whitespace().map(str::to_owned).collect();

            if tx3.send((info_u.0.to_string(), stop_ids.clone())).is_err() {
                break; // async task has ended
            }
        }
    }); }

    // NFC reader - only on pm3
    #[cfg(feature = "proxmobil3")]
    let ui_weak = state.main_ui.as_weak();
    #[cfg(feature = "proxmobil3")]
    thread::spawn(move || {
        use feigctrl::Feig;
        use feigctrl::{Message::{UltralightCommand, ProxCardFunction, Status}, MessageReply::{UltralightReply, Heartbeat, UnhandledCard, DESFireRead, DESFireCardRemoved, EMVStatus}};
        use feigctrl::ULSubcommand::{Read};
        use feigctrl::ULSubcommandReply::{CardEnteredField, CardLeftField, ReadReply, OperationError};
        use feigctrl::{NTAG, NTAGPayload};
        log(&mut log_file, startup_time, "Begin NFC thread".to_string());

        // Optional easter egg: hold a card for BOARD_DOOM_AFTER_S seconds and an arc starts filling
        // over the screen; once it is a full circle (BOARD_DOOM_FILL_S more seconds) orca-doom.service
        // (card-controlled Doom) starts, which stops this app until Doom exits. Lifting cancels.
        use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
        static HELD_SINCE_MS: AtomicU64 = AtomicU64::new(0);
        let now_ms = move || startup_time.elapsed().as_millis() as u64 + 1;
        let secs = |k: &str| std::env::var(k).ok().and_then(|s| s.parse::<f64>().ok()).map(|s| (s * 1000.0) as u64);
        if let Some(after_ms) = secs("BOARD_DOOM_AFTER_S") {
            let fill_ms = secs("BOARD_DOOM_FILL_S").unwrap_or(5000).max(1);
            let ui = ui_weak.clone();
            thread::spawn(move || {
                let mut shown: Option<u32> = None; // segments currently filled
                loop {
                    thread::sleep(Duration::from_millis(40));
                    let since = HELD_SINCE_MS.load(Relaxed);
                    let held = if since == 0 { 0 } else { now_ms().saturating_sub(since) };
                    if since == 0 || held < after_ms {
                        if shown.take().is_some() {
                            let _ = ui.upgrade_in_event_loop(|ui| set_arc(&ui, 0));
                        }
                        continue;
                    }
                    let p = (((held - after_ms) * DOOM_SEGS as u64) / fill_ms).min(DOOM_SEGS as u64) as u32;
                    if shown != Some(p) {
                        let _ = ui.upgrade_in_event_loop(move |ui| set_arc(&ui, p as usize));
                        shown = Some(p);
                    }
                    if p >= DOOM_SEGS as u32 {
                        HELD_SINCE_MS.store(0, Relaxed);
                        let _ = std::process::Command::new("systemctl")
                            .args(["--no-block", "start", "orca-doom.service"])
                            .status();
                        thread::sleep(Duration::from_secs(3));
                        // Normally this app has been stopped by now; if not, clear the overlay.
                        shown = None;
                        let _ = ui.upgrade_in_event_loop(|ui| set_arc(&ui, 0));
                    }
                }
            });
        }
        let card_on = move || { let _ = HELD_SINCE_MS.compare_exchange(0, now_ms(), Relaxed, Relaxed); };
        let card_off = || HELD_SINCE_MS.store(0, Relaxed);

        loop {
            let mut nfc = Feig::new().expect("Couldn't set up NFC reader");

            // Enable NTAG cards
            nfc.send(ProxCardFunction(10, 1)).unwrap();

            let tx2 = tx.clone();
            loop {
                // Is there a way to do this without so many nested match statements?
                // On err, restart nfc interface
                let Ok(res) = nfc.receive() else {
                    log(&mut log_file, startup_time, "nfc.receive() failed".to_string());
                    break;
                };
                if !matches!(res, Heartbeat(_)) {
                    log(&mut log_file, startup_time, format!("nfc msg: {res:?}"));
                }
                match res {
                    UnhandledCard(_, ref data) | DESFireRead(ref data) => {
                        card_on();
                        // ORCA (DESFire) cards land here. Match configured UIDs anywhere in the payload.
                        let h = hex(data);
                        log(&mut log_file, startup_time, format!("card payload hex {h}"));
                        if let Some(info) = lookup_card(&h, true) {
                            log(&mut log_file, startup_time, format!("card matched -> {}", info.0));
                            let _ = tx2.send(info);
                        }
                    }
                    DESFireCardRemoved() => card_off(),
                    // ORCA (DESFire) removal shows up as an EMV status update with 0x15 at byte 11.
                    EMVStatus(ref d) if d.get(11) == Some(&0x15) => card_off(),
                    UltralightReply(CardLeftField) => card_off(),
                    Heartbeat(_) => {
                        // Keeps reader alive
                        nfc.send(Status).ok().unwrap();
                    }
                    UltralightReply(reply) => {
                        match reply {
                            CardEnteredField(ref uid) => {
                                card_on();
                                let h = hex(uid);
                                log(&mut log_file, startup_time, format!("card uid {h}"));
                                if let Some(info) = lookup_card(&h, false) {
                                    log(&mut log_file, startup_time, format!("card matched -> {}", info.0));
                                    let _ = tx2.send(info);
                                    continue;
                                }
                                // Ask for card data
                                nfc.send(UltralightCommand(Read{start_page: 0, num_pages: 135})).unwrap();
                                log(&mut log_file, startup_time, "Asking for card data".to_string());
                            }
                            ReadReply(payload) => {
                                let Ok(ntag) = NTAG::from(payload) else {
                                    log(&mut log_file, startup_time, "Couldn't convert payload to NTAG".to_string());
                                    if let Some(info) = lookup_card("", true) { let _ = tx2.send(info); }
                                    continue;
                                };
                                log(&mut log_file, startup_time, "Got NTAG".to_string());
                                match ntag.records.first() {
                                    Some(NTAGPayload::Text {lang: _, txt}) => {
                                        log(&mut log_file, startup_time, format!("got txt {txt}"));
                                        let info = txt.split_once(':');
                                        if info == None {
                                            log(&mut log_file, startup_time, "stop info is None".to_string());
                                            continue;
                                        }
                                        let info_u = info.unwrap();

                                        let stop_ids: Vec<String> = info_u.1.split_whitespace().map(str::to_owned).collect();

                                        if tx2.send((info_u.0.to_string(), stop_ids.clone())).is_err() {
                                            log(&mut log_file, startup_time, "Couldn't send data over tx2".to_string());
                                            break; // async task has ended
                                        }
                                    }
                                    _ => {
                                        if let Some(info) = lookup_card("", true) { let _ = tx2.send(info); }
                                    }
                                }
                            }
                            OperationError { .. } => {
                                // Not a readable NTAG (e.g. an ORCA/DESFire card): use the default entry.
                                if let Some(info) = lookup_card("", true) { let _ = tx2.send(info); }
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
        }
    });

    let task_state = state.clone();
    slint::spawn_local(async move {
        while let Some((stop_name, stop_ids)) = rx.recv().await {
            task_state.main_ui.set_show_loading_screen(true);
            task_state.main_ui.set_show_logo(false);
            task_state.main_ui.set_stop_name(
                format!("Loading {stop_name}...").into()
            );
            *task_state.stop_ids.borrow_mut() = stop_ids;
            task_state.active_until.set(Some(Instant::now() + active_duration()));

            fetch_arrivals(&task_state).await;
            task_state.main_ui.set_stop_name(stop_name.into());
            task_state.main_ui.set_show_loading_screen(false);
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    })
    .unwrap();

    state.main_ui.run().unwrap();
}

#[allow(dead_code)]
/// Progress arc for the Doom easter egg: per-pixel angle/coverage precomputed once, so each
/// frame is just a colour pick.
const DOOM_SEGS: usize = 120;

/// Show the first `filled` arc segments, touching only rows whose state changes.
fn set_arc(ui: &MainUI, filled: usize) {
    let m = ui.get_doom_segs();
    for i in 0..m.row_count() {
        if let Some(mut r) = m.row_data(i) {
            if r.on != (i < filled) {
                r.on = i < filled;
                m.set_row_data(i, r);
            }
        }
    }
}

struct DoomRing { size: u32, px: Vec<(f32, f32)> }

impl DoomRing {
    fn new(size: u32) -> Self {
        let (c, r, half) = (size as f32 / 2.0, size as f32 / 2.0 - 12.0, 9.0);
        let mut px = Vec::with_capacity((size * size) as usize);
        for y in 0..size {
            for x in 0..size {
                let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
                let d = (dx * dx + dy * dy).sqrt();
                let cover = (half + 0.5 - (d - r).abs()).clamp(0.0, 1.0);
                // 0 at 12 o'clock, increasing clockwise, in [0, 1)
                let a = (dx.atan2(-dy) / std::f32::consts::TAU).rem_euclid(1.0);
                px.push((a, cover));
            }
        }
        DoomRing { size, px }
    }

    /// Split the ring into `n` equal arc pieces, each cropped to its bounding box.
    /// Returns (pixels, x, y) relative to the ring's top-left corner.
    fn segments(&self, n: usize) -> Vec<(slint::SharedPixelBuffer<slint::Rgba8Pixel>, u32, u32)> {
        let sz = self.size as usize;
        (0..n)
            .map(|k| {
                let inside = |i: usize| {
                    let (a, cover) = self.px[i];
                    cover > 0.0 && ((a * n as f32) as usize).min(n - 1) == k
                };
                let (mut x0, mut y0, mut x1, mut y1) = (sz, sz, 0, 0);
                for i in (0..sz * sz).filter(|&i| inside(i)) {
                    let (x, y) = (i % sz, i / sz);
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
                }
                let (w, h) = (x1.saturating_sub(x0).max(1), y1.saturating_sub(y0).max(1));
                let mut buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(w as u32, h as u32);
                for (j, o) in buf.make_mut_slice().iter_mut().enumerate() {
                    let i = (y0 + j / w) * sz + x0 + j % w;
                    let al = if inside(i) { (self.px[i].1 * 255.0) as u8 } else { 0 };
                    *o = slint::Rgba8Pixel { r: 0xE8, g: 0x6A, b: 0x10, a: al };
                }
                (buf, x0 as u32, y0 as u32)
            })
            .collect()
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02X}")).collect()
}

/// cards.txt lines: `<UID hex or *>=Display Name:stop_id stop_id ...`, `#` comments.
/// Re-read on every tap so it can be edited live. `*` matches any card that is
/// not a configured NTAG text sticker. With `substring`, a UID may appear anywhere in `key`.
#[allow(dead_code)]
fn lookup_card(key: &str, substring: bool) -> Option<(String, Vec<String>)> {
    let path = std::env::var("BOARD_CARDS").unwrap_or("/init/efad/mp_sd/cards.txt".into());
    let text = std::fs::read_to_string(path).ok()?;
    let mut wildcard = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let Some((k, v)) = line.split_once('=') else { continue };
        let Some((name, stops)) = v.split_once(':') else { continue };
        let k = k.trim().to_uppercase().replace([' ', ':'], "");
        let info = (name.trim().to_string(), stops.split_whitespace().map(str::to_owned).collect());
        if k == "*" { wildcard = Some(info); continue; }
        if k == key || (substring && key.contains(&k)) { return Some(info); }
    }
    if substring { wildcard } else { None }
}

fn get_readable_text_color(r: u8, g: u8, b: u8) -> (u8, u8, u8) {
    if (r < 127) as u8 + (g < 127) as u8 + (b < 127) as u8 > 2 {
        return (255, 255, 255);
    } else {
        return (0,0,0);
    }
}

fn get_linebullet_src(route_id:String) -> (bool, String) {
    // Use WSDOT logo for all ferries
    if route_id.starts_with("95_") {return (true, "wsdot.svg".to_string());}

    // See if any svg matches the route id
    let svg_path = format!("linebullet/{route_id}.svg");
    let result = ARCHIVE.contains(svg_path.as_str());
    if result {
        return (true, svg_path.to_string());
    } else {
        return (false, "invalid.svg".to_string().to_string());
    }
}