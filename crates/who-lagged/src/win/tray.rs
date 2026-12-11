//! Notification-area icon: grey idle, green recording, amber paused. Icons are drawn in code.
use super::wide;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, DestroyIcon, HICON, ICONINFO};

pub const WM_TRAY: u32 = 0x8000 + 1; // WM_APP + 1

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IconColor {
    Idle,
    Recording,
    Paused,
}

fn rgb(c: IconColor) -> (u8, u8, u8) {
    match c {
        IconColor::Idle => (0x8A, 0x8F, 0x98),
        IconColor::Recording => (0x2E, 0xB8, 0x72),
        IconColor::Paused => (0xF2, 0xB3, 0x3D),
    }
}

/// A 16×16 anti-aliased filled circle with alpha.
fn make_icon(c: IconColor) -> HICON {
    const N: usize = 16;
    let (r, g, b) = rgb(c);
    let mut px = vec![0u8; N * N * 4];
    for y in 0..N {
        for x in 0..N {
            let (dx, dy) = (x as f32 + 0.5 - 8.0, y as f32 + 0.5 - 8.0);
            let a = (7.0 - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            let i = (y * N + x) * 4;
            let a8 = (a * 255.0) as u8;
            // premultiplied BGRA
            px[i] = (b as f32 * a) as u8;
            px[i + 1] = (g as f32 * a) as u8;
            px[i + 2] = (r as f32 * a) as u8;
            px[i + 3] = a8;
        }
    }
    let mask = [0u8; N * N / 8];
    unsafe {
        let color = CreateBitmap(N as i32, N as i32, 1, 32, px.as_ptr().cast());
        let mask = CreateBitmap(N as i32, N as i32, 1, 1, mask.as_ptr().cast());
        let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&info);
        DeleteObject(color);
        DeleteObject(mask);
        icon
    }
}

pub struct Tray {
    hwnd: HWND,
    icons: [HICON; 3],
    color: IconColor,
    tip: String,
    /// Whether Explorer has the icon. At logon the notification area may not exist yet.
    added: bool,
}

impl Tray {
    pub fn new(hwnd: HWND) -> Tray {
        let icons = [make_icon(IconColor::Idle), make_icon(IconColor::Recording), make_icon(IconColor::Paused)];
        let mut t = Tray { hwnd, icons, color: IconColor::Idle, tip: "Who Lagged?".into(), added: false };
        t.added = t.notify(NIM_ADD);
        t
    }

    fn data(&self) -> NOTIFYICONDATAW {
        let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = self.hwnd;
        d.uID = 1;
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        d.uCallbackMessage = WM_TRAY;
        d.hIcon = self.icons[self.color as usize];
        let tip = wide(&self.tip);
        let n = tip.len().min(d.szTip.len() - 1);
        d.szTip[..n].copy_from_slice(&tip[..n]);
        d
    }

    fn notify(&self, msg: u32) -> bool {
        let d = self.data();
        unsafe { Shell_NotifyIconW(msg, &d) != 0 }
    }

    /// Re-adds the icon after Explorer restarts.
    pub fn readd(&mut self) {
        self.added = self.notify(NIM_ADD);
    }

    /// Updates the icon; also adds it if Explorer didn't have it yet (called every tick).
    pub fn set(&mut self, color: IconColor, tip: &str) {
        let changed = self.color != color || self.tip != tip;
        self.color = color;
        self.tip = tip.to_string();
        let modified = self.added && (!changed || self.notify(NIM_MODIFY));
        if !modified {
            self.added = self.notify(NIM_ADD);
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.notify(NIM_DELETE);
        for i in self.icons {
            unsafe { DestroyIcon(i) };
        }
    }
}
