//! Click-through full-screen PC control overlay (blue glowing edge border,
//! "Zeto is controlling your PC" banner, smooth blue arrow cursor, and short
//! thinking/action caption pill directly beneath the arrow).

use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug, Default)]
struct OverlayState {
    active: bool,
    hidden_for_capture: bool,
    target_x: f64,
    target_y: f64,
    cur_x: f64,
    cur_y: f64,
    label: String,
    thought: String,
    clicking: bool,
    click_pulse: f32,
    last_activity_ms: u64,
    dirty_hud: bool,
    dirty_border: bool,
}

static OVERLAY_STATE: OnceLock<Mutex<OverlayState>> = OnceLock::new();

fn state() -> &'static Mutex<OverlayState> {
    OVERLAY_STATE.get_or_init(|| Mutex::new(OverlayState::default()))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn shorten_caption(raw: &str, max_chars: usize) -> String {
    let single: String = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = single.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let head: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{}…", head.trim_end())
}

pub fn show_pc_control(x: Option<i32>, y: Option<i32>, action_label: &str, clicking: bool) {
    {
        let mut s = state().lock().unwrap_or_else(|e| e.into_inner());
        let was_active = s.active;
        s.active = true;
        s.hidden_for_capture = false;
        s.last_activity_ms = now_ms();
        if let (Some(px), Some(py)) = (x, y) {
            s.target_x = px as f64;
            s.target_y = py as f64;
            if !was_active {
                s.cur_x = px as f64;
                s.cur_y = py as f64;
            }
        } else if !was_active {
            let (dx, dy) = default_cursor_pos();
            s.target_x = dx;
            s.target_y = dy;
            s.cur_x = dx;
            s.cur_y = dy;
        }
        let clean = shorten_caption(action_label, 42);
        if !clean.is_empty() {
            s.label = clean;
        }
        if clicking {
            s.clicking = true;
            s.click_pulse = 1.0;
        }
        s.dirty_hud = true;
        if !was_active {
            s.dirty_border = true;
        }
    }
    #[cfg(windows)]
    win_impl::ensure_thread();
}

pub fn update_thought(raw_thought: &str) {
    let single: String = raw_thought.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = single.trim();
    if trimmed.is_empty() {
        return;
    }
    let chars: Vec<char> = trimmed.chars().collect();
    let snippet = if chars.len() <= 38 {
        trimmed.to_string()
    } else {
        let tail: String = chars[chars.len() - 37..].iter().collect();
        format!("…{}", tail.trim_start())
    };
    let mut s = state().lock().unwrap_or_else(|e| e.into_inner());
    s.thought = snippet;
    if s.active {
        s.dirty_hud = true;
        s.last_activity_ms = now_ms();
    }
}

pub fn current_thought() -> String {
    state()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .thought
        .clone()
}

pub fn set_hidden_for_capture(hidden: bool) {
    let mut s = state().lock().unwrap_or_else(|e| e.into_inner());
    if !s.active {
        return;
    }
    s.hidden_for_capture = hidden;
    s.dirty_border = true;
    s.dirty_hud = true;
}

pub fn hide() {
    let mut s = state().lock().unwrap_or_else(|e| e.into_inner());
    if !s.active && s.thought.is_empty() {
        return;
    }
    s.active = false;
    s.hidden_for_capture = false;
    s.clicking = false;
    s.click_pulse = 0.0;
    s.label.clear();
    s.thought.clear();
    s.dirty_border = true;
    s.dirty_hud = true;
}

#[cfg(windows)]
fn default_cursor_pos() -> (f64, f64) {
    let (vx, vy, vw, vh) = win_impl::virtual_screen_rect();
    (vx as f64 + vw as f64 * 0.5, vy as f64 + vh as f64 * 0.42)
}

#[cfg(not(windows))]
fn default_cursor_pos() -> (f64, f64) {
    (640.0, 360.0)
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, Ordering};

    type Hwnd = *mut c_void;
    type Hdc = *mut c_void;
    type Hbitmap = *mut c_void;
    type Hgdiobj = *mut c_void;
    type Hfont = *mut c_void;
    type Hinstance = *mut c_void;

    const WS_POPUP: u32 = 0x8000_0000;
    const WS_EX_LAYERED: u32 = 0x0008_0000;
    const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
    const SW_HIDE: i32 = 0;
    const SW_SHOWNOACTIVATE: i32 = 4;
    const HWND_TOPMOST: Hwnd = -1isize as Hwnd;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    const SM_XVIRTUALSCREEN: i32 = 76;
    const SM_YVIRTUALSCREEN: i32 = 77;
    const SM_CXVIRTUALSCREEN: i32 = 78;
    const SM_CYVIRTUALSCREEN: i32 = 79;
    const ULW_ALPHA: u32 = 0x02;
    const AC_SRC_OVER: u8 = 0;
    const AC_SRC_ALPHA: u8 = 1;
    const BI_RGB: u32 = 0;
    const DIB_RGB_COLORS: u32 = 0;
    const TRANSPARENT_BK: i32 = 1;
    const DT_CENTER: u32 = 0x01;
    const DT_VCENTER: u32 = 0x04;
    const DT_SINGLELINE: u32 = 0x20;
    const DT_END_ELLIPSIS: u32 = 0x8000;
    const ANTIALIASED_QUALITY: u32 = 4;
    const FW_SEMIBOLD: i32 = 600;
    const FW_MEDIUM: i32 = 500;
    const PM_REMOVE: u32 = 1;
    const WM_DESTROY: u32 = 0x0002;
    const EDGE_THICK: i32 = 18;
    const BANNER_W: i32 = 286;
    const BANNER_H: i32 = 38;
    const CURSOR_W: i32 = 310;
    const CURSOR_H: i32 = 78;
    const HOTSPOT_X: i32 = 18;
    const HOTSPOT_Y: i32 = 16;
    const IDLE_AUTO_HIDE_MS: u64 = 16_000;

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }
    #[repr(C)]
    struct Size {
        cx: i32,
        cy: i32,
    }
    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    struct BlendFunction {
        blend_op: u8,
        blend_flags: u8,
        source_constant_alpha: u8,
        alpha_format: u8,
    }
    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }
    #[repr(C)]
    struct BitmapInfo {
        bmi_header: BitmapInfoHeader,
        bmi_colors: [u32; 1],
    }
    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: Point,
    }
    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        lpfn_wnd_proc: extern "system" fn(Hwnd, u32, usize, isize) -> isize,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: Hinstance,
        h_icon: *mut c_void,
        h_cursor: *mut c_void,
        hbr_background: *mut c_void,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: *mut c_void,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassExW(lpwcx: *const WndClassExW) -> u16;
        fn CreateWindowExW(
            dw_ex_style: u32,
            lp_class_name: *const u16,
            lp_window_name: *const u16,
            dw_style: u32,
            x: i32,
            y: i32,
            n_width: i32,
            n_height: i32,
            hwnd_parent: Hwnd,
            h_menu: *mut c_void,
            h_instance: Hinstance,
            lp_param: *mut c_void,
        ) -> Hwnd;
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize;
        fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
        fn SetWindowPos(hwnd: Hwnd, after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        fn UpdateLayeredWindow(
            hwnd: Hwnd,
            hdc_dst: Hdc,
            ppt_dst: *const Point,
            psize: *const Size,
            hdc_src: Hdc,
            ppt_src: *const Point,
            cr_key: u32,
            pblend: *const BlendFunction,
            dw_flags: u32,
        ) -> i32;
        fn GetDC(hwnd: Hwnd) -> Hdc;
        fn ReleaseDC(hwnd: Hwnd, hdc: Hdc) -> i32;
        fn GetSystemMetrics(index: i32) -> i32;
        fn PeekMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32, remove: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn DrawTextW(hdc: Hdc, text: *const u16, count: i32, rect: *mut Rect, format: u32) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
        fn DeleteDC(hdc: Hdc) -> i32;
        fn CreateDIBSection(
            hdc: Hdc,
            pbmi: *const BitmapInfo,
            usage: u32,
            ppv_bits: *mut *mut c_void,
            h_section: *mut c_void,
            offset: u32,
        ) -> Hbitmap;
        fn SelectObject(hdc: Hdc, obj: Hgdiobj) -> Hgdiobj;
        fn DeleteObject(obj: Hgdiobj) -> i32;
        fn CreateFontW(
            c_height: i32,
            c_width: i32,
            c_escapement: i32,
            c_orientation: i32,
            c_weight: i32,
            b_italic: u32,
            b_underline: u32,
            b_strike_out: u32,
            i_char_set: u32,
            i_out_precision: u32,
            i_clip_precision: u32,
            i_quality: u32,
            i_pitch_and_family: u32,
            psz_face_name: *const u16,
        ) -> Hfont;
        fn SetBkMode(hdc: Hdc, mode: i32) -> i32;
        fn SetTextColor(hdc: Hdc, color: u32) -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> Hinstance;
    }

    extern "system" fn wnd_proc(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize {
        if msg == WM_DESTROY {
            return 0;
        }
        unsafe { DefWindowProcW(hwnd, msg, w, l) }
    }

    pub fn virtual_screen_rect() -> (i32, i32, i32, i32) {
        unsafe {
            let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let w = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(800);
            let h = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(600);
            (x, y, w, h)
        }
    }

    fn utf16_z(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn premul(r: u8, g: u8, b: u8, a: u8) -> u32 {
        let af = a as u32;
        let pr = (r as u32 * af + 127) / 255;
        let pg = (g as u32 * af + 127) / 255;
        let pb = (b as u32 * af + 127) / 255;
        (af << 24) | (pr << 16) | (pg << 8) | pb
    }

    fn blend_over(dst: &mut u32, r: u8, g: u8, b: u8, a: f32) {
        let sa = a.clamp(0.0, 1.0);
        if sa <= 0.001 {
            return;
        }
        let da = ((*dst >> 24) & 0xff) as f32 / 255.0;
        let dr = ((*dst >> 16) & 0xff) as f32;
        let dg = ((*dst >> 8) & 0xff) as f32;
        let db = (*dst & 0xff) as f32;
        let oa = sa + da * (1.0 - sa);
        let pr = (r as f32 * sa) + dr * (1.0 - sa);
        let pg = (g as f32 * sa) + dg * (1.0 - sa);
        let pb = (b as f32 * sa) + db * (1.0 - sa);
        *dst = ((oa.clamp(0.0, 1.0) * 255.0).round() as u32) << 24
            | (pr.clamp(0.0, 255.0).round() as u32) << 16
            | (pg.clamp(0.0, 255.0).round() as u32) << 8
            | (pb.clamp(0.0, 255.0).round() as u32);
    }

    fn sdf_round_rect(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
        let dx = (px - cx).abs() - hw + r;
        let dy = (py - cy).abs() - hh + r;
        let ox = dx.max(0.0);
        let oy = dy.max(0.0);
        (ox * ox + oy * oy).sqrt() + dx.max(dy).min(0.0) - r
    }

    fn draw_pill(buf: &mut [u32], bw: i32, bh: i32, x0: f32, y0: f32, w: f32, h: f32, r: f32) {
        let cx = x0 + w * 0.5;
        let cy = y0 + h * 0.5;
        let hw = w * 0.5;
        let hh = h * 0.5;
        let min_x = (x0 - 2.0).max(0.0) as i32;
        let max_x = (x0 + w + 2.0).min(bw as f32 - 1.0) as i32;
        let min_y = (y0 - 2.0).max(0.0) as i32;
        let max_y = (y0 + h + 2.0).min(bh as f32 - 1.0) as i32;
        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let d = sdf_round_rect(px as f32 + 0.5, py as f32 + 0.5, cx, cy, hw, hh, r);
                let idx = (py * bw + px) as usize;
                if d < 0.7 {
                    let fill_a = (0.7 - d).clamp(0.0, 1.0) * 0.92;
                    blend_over(&mut buf[idx], 11, 18, 32, fill_a);
                }
                if d.abs() < 1.6 {
                    let edge_a = (1.6 - d.abs()).clamp(0.0, 1.0) * 0.85;
                    blend_over(&mut buf[idx], 59, 130, 246, edge_a);
                }
            }
        }
    }

    fn draw_dot(buf: &mut [u32], bw: i32, bh: i32, cx: f32, cy: f32, r: f32, rgb: (u8, u8, u8)) {
        let min_x = (cx - r - 4.0).max(0.0) as i32;
        let max_x = (cx + r + 4.0).min(bw as f32 - 1.0) as i32;
        let min_y = (cy - r - 4.0).max(0.0) as i32;
        let max_y = (cy + r + 4.0).min(bh as f32 - 1.0) as i32;
        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let dist = ((px as f32 + 0.5 - cx).powi(2) + (py as f32 + 0.5 - cy).powi(2)).sqrt();
                let idx = (py * bw + px) as usize;
                if dist < r + 3.5 {
                    let glow = ((r + 3.5 - dist) / 3.5).clamp(0.0, 1.0).powi(2) * 0.45;
                    blend_over(&mut buf[idx], rgb.0, rgb.1, rgb.2, glow);
                }
                if dist < r + 0.7 {
                    let a = (r + 0.7 - dist).clamp(0.0, 1.0);
                    blend_over(&mut buf[idx], rgb.0, rgb.1, rgb.2, a);
                }
            }
        }
    }

    fn point_in_poly(px: f32, py: f32, poly: &[(f32, f32)]) -> bool {
        let mut inside = false;
        let mut j = poly.len() - 1;
        for i in 0..poly.len() {
            let (xi, yi) = poly[i];
            let (xj, yj) = poly[j];
            if ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / (yj - yi) + xi) {
                inside = !inside;
            }
            j = i;
        }
        inside
    }

    fn dist_to_seg(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
        let dx = bx - ax;
        let dy = by - ay;
        let len2 = dx * dx + dy * dy;
        if len2 <= 1e-6 {
            return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
        }
        let t = (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0);
        let qx = ax + t * dx;
        let qy = ay + t * dy;
        ((px - qx).powi(2) + (py - qy).powi(2)).sqrt()
    }

    fn draw_arrow_cursor(buf: &mut [u32], bw: i32, bh: i32, ox: f32, oy: f32, pulse: f32) {
        if pulse > 0.02 {
            let rad = 5.0 + (1.0 - pulse) * 16.0;
            let ring_a = pulse * 0.85;
            let min_x = (ox - rad - 3.0).max(0.0) as i32;
            let max_x = (ox + rad + 3.0).min(bw as f32 - 1.0) as i32;
            let min_y = (oy - rad - 3.0).max(0.0) as i32;
            let max_y = (oy + rad + 3.0).min(bh as f32 - 1.0) as i32;
            for py in min_y..=max_y {
                for px in min_x..=max_x {
                    let dist = ((px as f32 + 0.5 - ox).powi(2) + (py as f32 + 0.5 - oy).powi(2)).sqrt();
                    let d = (dist - rad).abs();
                    if d < 1.8 {
                        blend_over(&mut buf[(py * bw + px) as usize], 59, 130, 246, (1.8 - d) / 1.8 * ring_a);
                    }
                }
            }
        }
        let poly = [
            (ox, oy),
            (ox + 16.0, oy + 9.0),
            (ox + 9.0, oy + 11.0),
            (ox + 6.0, oy + 18.0),
        ];
        let min_x = (ox - 3.0).max(0.0) as i32;
        let max_x = (ox + 20.0).min(bw as f32 - 1.0) as i32;
        let min_y = (oy - 3.0).max(0.0) as i32;
        let max_y = (oy + 22.0).min(bh as f32 - 1.0) as i32;
        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let fx = px as f32 + 0.5;
                let fy = py as f32 + 0.5;
                let inside = point_in_poly(fx, fy, &poly);
                let mut edge_d = f32::MAX;
                for i in 0..poly.len() {
                    let (ax, ay) = poly[i];
                    let (bx, by) = poly[(i + 1) % poly.len()];
                    edge_d = edge_d.min(dist_to_seg(fx, fy, ax, ay, bx, by));
                }
                let idx = (py * bw + px) as usize;
                if inside {
                    blend_over(&mut buf[idx], 59, 130, 246, 1.0);
                }
                if edge_d < 1.4 {
                    blend_over(&mut buf[idx], 255, 255, 255, ((1.4 - edge_d) / 1.4).clamp(0.0, 1.0));
                }
            }
        }
    }

    /// Renders white text onto a zeroed mask DIB via GDI and alpha-blends glyphs over `dst_buf`.
    unsafe fn stamp_text(
        hdc_ref: Hdc,
        dst_buf: &mut [u32],
        bw: i32,
        bh: i32,
        text: &str,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        font_px: i32,
        weight: i32,
        rgb: (u8, u8, u8),
    ) {
        if text.is_empty() {
            return;
        }
        let bmi = BitmapInfo {
            bmi_header: BitmapInfoHeader {
                bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                bi_width: bw,
                bi_height: -bh,
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0],
        };
        let mem = CreateCompatibleDC(hdc_ref);
        let mut bits: *mut c_void = null_mut();
        let bmp = CreateDIBSection(mem, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bmp.is_null() || bits.is_null() {
            DeleteDC(mem);
            return;
        }
        let old_bmp = SelectObject(mem, bmp);
        let face = utf16_z("Segoe UI");
        let font = CreateFontW(
            -font_px,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            0,
            0,
            0,
            ANTIALIASED_QUALITY,
            0,
            face.as_ptr(),
        );
        let old_font = SelectObject(mem, font);
        SetBkMode(mem, TRANSPARENT_BK);
        SetTextColor(mem, 0x00FF_FFFF);
        let mut rc = Rect { left, top, right, bottom };
        let wtext: Vec<u16> = text.encode_utf16().collect();
        DrawTextW(mem, wtext.as_ptr(), wtext.len() as i32, &mut rc, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);

        let src = std::slice::from_raw_parts(bits as *const u32, (bw * bh) as usize);
        for i in 0..src.len() {
            let lum = (src[i] & 0xff) as f32 / 255.0;
            if lum > 0.02 {
                blend_over(&mut dst_buf[i], rgb.0, rgb.1, rgb.2, lum);
            }
        }

        SelectObject(mem, old_font);
        DeleteObject(font);
        SelectObject(mem, old_bmp);
        DeleteObject(bmp);
        DeleteDC(mem);
    }

    unsafe fn push_argb_window(hwnd: Hwnd, x: i32, y: i32, w: i32, h: i32, pixels: &[u32]) {
        let screen_dc = GetDC(null_mut());
        let mem = CreateCompatibleDC(screen_dc);
        let bmi = BitmapInfo {
            bmi_header: BitmapInfoHeader {
                bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                bi_width: w,
                bi_height: -h,
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0],
        };
        let mut bits: *mut c_void = null_mut();
        let bmp = CreateDIBSection(mem, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bmp.is_null() && !bits.is_null() {
            let dst = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
            dst.copy_from_slice(pixels);
            let old = SelectObject(mem, bmp);
            let pt_dst = Point { x, y };
            let size = Size { cx: w, cy: h };
            let pt_src = Point { x: 0, y: 0 };
            let blend = BlendFunction {
                blend_op: AC_SRC_OVER,
                blend_flags: 0,
                source_constant_alpha: 255,
                alpha_format: AC_SRC_ALPHA,
            };
            UpdateLayeredWindow(hwnd, screen_dc, &pt_dst, &size, mem, &pt_src, 0, &blend, ULW_ALPHA);
            SelectObject(mem, old);
            DeleteObject(bmp);
        }
        DeleteDC(mem);
        ReleaseDC(null_mut(), screen_dc);
    }

    unsafe fn paint_edge(hwnd: Hwnd, x: i32, y: i32, w: i32, h: i32, side: u8) {
        let mut buf = vec![0u32; (w * h) as usize];
        for py in 0..h {
            for px in 0..w {
                let d = match side {
                    0 => py,         // top
                    1 => h - 1 - py, // bottom
                    2 => px,         // left
                    _ => w - 1 - px, // right
                };
                let a = if d < 3 {
                    235u8
                } else {
                    let t = 1.0 - (d - 3) as f32 / (EDGE_THICK - 3).max(1) as f32;
                    (t.clamp(0.0, 1.0).powi(2) * 145.0).round() as u8
                };
                buf[(py * w + px) as usize] = premul(59, 130, 246, a);
            }
        }
        push_argb_window(hwnd, x, y, w, h, &buf);
    }

    unsafe fn paint_banner(hwnd: Hwnd, x: i32, y: i32) {
        let mut buf = vec![0u32; (BANNER_W * BANNER_H) as usize];
        draw_pill(&mut buf, BANNER_W, BANNER_H, 2.0, 2.0, (BANNER_W - 4) as f32, (BANNER_H - 4) as f32, 17.0);
        draw_dot(&mut buf, BANNER_W, BANNER_H, 22.0, BANNER_H as f32 * 0.5, 4.5, (59, 130, 246));
        let dc = GetDC(null_mut());
        stamp_text(
            dc,
            &mut buf,
            BANNER_W,
            BANNER_H,
            "Zeto is controlling your PC",
            32,
            2,
            BANNER_W - 12,
            BANNER_H - 2,
            13,
            FW_SEMIBOLD,
            (241, 245, 249),
        );
        ReleaseDC(null_mut(), dc);
        push_argb_window(hwnd, x, y, BANNER_W, BANNER_H, &buf);
    }

    unsafe fn paint_cursor(hwnd: Hwnd, cur_x: i32, cur_y: i32, caption: &str, pulse: f32) {
        let mut buf = vec![0u32; (CURSOR_W * CURSOR_H) as usize];
        draw_arrow_cursor(&mut buf, CURSOR_W, CURSOR_H, HOTSPOT_X as f32, HOTSPOT_Y as f32, pulse);
        if !caption.is_empty() {
            let pill_w = (caption.chars().count() as f32 * 6.8 + 26.0).clamp(96.0, (CURSOR_W - 8) as f32);
            let pill_x = 4.0;
            let pill_y = 40.0;
            let pill_h = 28.0;
            draw_pill(&mut buf, CURSOR_W, CURSOR_H, pill_x, pill_y, pill_w, pill_h, 12.0);
            let dc = GetDC(null_mut());
            stamp_text(
                dc,
                &mut buf,
                CURSOR_W,
                CURSOR_H,
                caption,
                (pill_x + 8.0) as i32,
                pill_y as i32,
                (pill_x + pill_w - 8.0) as i32,
                (pill_y + pill_h) as i32,
                12,
                FW_MEDIUM,
                (226, 232, 240),
            );
            ReleaseDC(null_mut(), dc);
        }
        push_argb_window(hwnd, cur_x - HOTSPOT_X, cur_y - HOTSPOT_Y, CURSOR_W, CURSOR_H, &buf);
    }

    static STARTED: AtomicBool = AtomicBool::new(false);

    pub fn ensure_thread() {
        if STARTED
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        std::thread::spawn(|| unsafe {
            let cls_name = utf16_z("ZetoPcOverlayWnd");
            let hinst = GetModuleHandleW(null());
            let wc = WndClassExW {
                cb_size: std::mem::size_of::<WndClassExW>() as u32,
                style: 0,
                lpfn_wnd_proc: wnd_proc,
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: hinst,
                h_icon: null_mut(),
                h_cursor: null_mut(),
                hbr_background: null_mut(),
                lpsz_menu_name: null(),
                lpsz_class_name: cls_name.as_ptr(),
                h_icon_sm: null_mut(),
            };
            RegisterClassExW(&wc);
            let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let make = || {
                CreateWindowExW(
                    ex,
                    cls_name.as_ptr(),
                    cls_name.as_ptr(),
                    WS_POPUP,
                    0,
                    0,
                    1,
                    1,
                    null_mut(),
                    null_mut(),
                    hinst,
                    null_mut(),
                )
            };
            let w_top = make();
            let w_bot = make();
            let w_left = make();
            let w_right = make();
            let w_banner = make();
            let w_cursor = make();
            let all = [w_top, w_bot, w_left, w_right, w_banner, w_cursor];
            let mut showing = false;
            let mut last_rect = (0, 0, 0, 0);
            let mut msg = std::mem::zeroed::<Msg>();

            loop {
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                let snap = {
                    let mut s = state().lock().unwrap_or_else(|e| e.into_inner());
                    if s.active && now_ms().saturating_sub(s.last_activity_ms) > IDLE_AUTO_HIDE_MS {
                        s.active = false;
                        s.dirty_border = true;
                        s.dirty_hud = true;
                    }
                    let moving = (s.target_x - s.cur_x).abs() > 0.6 || (s.target_y - s.cur_y).abs() > 0.6;
                    if moving {
                        s.cur_x += (s.target_x - s.cur_x) * 0.32;
                        s.cur_y += (s.target_y - s.cur_y) * 0.32;
                    } else {
                        s.cur_x = s.target_x;
                        s.cur_y = s.target_y;
                    }
                    let pulsing = s.click_pulse > 0.02;
                    if pulsing {
                        s.click_pulse = (s.click_pulse - 0.08).max(0.0);
                    }
                    let out = (
                        s.active && !s.hidden_for_capture,
                        s.cur_x.round() as i32,
                        s.cur_y.round() as i32,
                        if !s.thought.is_empty() && !s.label.is_empty() {
                            format!("{} · {}", s.label, s.thought)
                        } else if !s.label.is_empty() {
                            s.label.clone()
                        } else {
                            s.thought.clone()
                        },
                        s.click_pulse,
                        s.dirty_border,
                        s.dirty_hud || pulsing,
                        moving,
                    );
                    s.dirty_border = false;
                    s.dirty_hud = false;
                    out
                };

                let (visible, cx, cy, caption, pulse, dirty_border, dirty_hud, moving) = snap;
                if visible {
                    let rect = virtual_screen_rect();
                    if !showing || dirty_border || rect != last_rect {
                        let (vx, vy, vw, vh) = rect;
                        paint_edge(w_top, vx, vy, vw, EDGE_THICK, 0);
                        paint_edge(w_bot, vx, vy + vh - EDGE_THICK, vw, EDGE_THICK, 1);
                        paint_edge(w_left, vx, vy, EDGE_THICK, vh, 2);
                        paint_edge(w_right, vx + vw - EDGE_THICK, vy, EDGE_THICK, vh, 3);
                        paint_banner(w_banner, vx + (vw - BANNER_W) / 2, vy + 14);
                        for h in [w_top, w_bot, w_left, w_right, w_banner] {
                            ShowWindow(h as isize, SW_SHOWNOACTIVATE);
                            SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, 0x0001 | 0x0002 | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                        }
                        last_rect = rect;
                    }
                    if !showing || dirty_hud {
                        let cap_short = shorten_caption(&caption, 42);
                        paint_cursor(w_cursor, cx, cy, &cap_short, pulse);
                        ShowWindow(w_cursor as isize, SW_SHOWNOACTIVATE);
                    } else if moving {
                        SetWindowPos(
                            w_cursor,
                            HWND_TOPMOST,
                            cx - HOTSPOT_X,
                            cy - HOTSPOT_Y,
                            0,
                            0,
                            0x0001 | SWP_NOACTIVATE,
                        );
                    }
                    showing = true;
                    std::thread::sleep(std::time::Duration::from_millis(16));
                } else {
                    if showing {
                        for h in all {
                            ShowWindow(h as isize, SW_HIDE);
                        }
                        showing = false;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(80));
                }
            }
        });
    }
}
