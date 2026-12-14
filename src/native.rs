//! Windows integration for the single GPUI window. No global hooks.
use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::Cell;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Input::{Ime::*, KeyboardAndMouse::VK_PROCESSKEY},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

// GPUI 0.2.2's Windows display_handle() is unimplemented. rfd requests
// both handles even though only the HWND is needed by IFileDialog.
pub struct DialogParent<'a>(pub &'a Window);
impl HasWindowHandle for DialogParent<'_> {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        HasWindowHandle::window_handle(self.0)
    }
}
impl raw_window_handle::HasDisplayHandle for DialogParent<'_> {
    fn display_handle(
        &self,
    ) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Ok(raw_window_handle::DisplayHandle::windows())
    }
}
fn hwnd(w: &Window) -> Option<HWND> {
    match HasWindowHandle::window_handle(w).ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get() as HWND),
        _ => None,
    }
}

// The GPUI hit-test callback sees the last mouse-move, which can be stale
// (especially on first contact). Record actual caption rectangles after layout.
type Caption = [Option<(i32, i32, i32, i32)>; 2];
thread_local! {static CAPTION: Cell<Caption> = const {Cell::new([None;2])};}
pub fn caption(slot: usize, enabled: bool) -> impl gpui::IntoElement {
    use gpui::{Styled, canvas};
    canvas(
        |_, _, _| (),
        move |b, _, w, _| {
            let scale = w.scale_factor();
            let to_device = |p: gpui::Pixels| (f32::from(p) * scale).round() as i32;
            let mut regions = CAPTION.get();
            regions[slot] = enabled.then(|| {
                (
                    to_device(b.left()).max(to_device(gpui::px(6.))),
                    to_device(b.top()).max(to_device(gpui::px(6.))),
                    to_device(b.right()),
                    to_device(b.bottom()),
                )
            });
            CAPTION.set(regions);
        },
    )
    .absolute()
    .inset_0()
}
fn on_caption(x: i32, y: i32) -> bool {
    CAPTION
        .get()
        .iter()
        .flatten()
        .any(|&(l, t, r, b)| x >= l && x < r && y >= t && y < b)
}

pub fn toggle_maximize(w: &mut Window) {
    if let Some(h) = hwnd(w) {
        let cmd = if w.is_maximized() {
            SW_RESTORE
        } else {
            SW_MAXIMIZE
        };
        // SAFETY: the live window owns h. Avoid synchronous resize re-entry.
        unsafe {
            ShowWindowAsync(h, cmd);
        }
    }
}

// A nested window message can arrive while GPUI holds the application borrow.
// Invalidate marked text synchronously without borrowing the editor here.
thread_local! { static IME_EPOCH: Cell<u64> = const {Cell::new(0)}; }
pub fn ime_epoch() -> u64 {
    IME_EPOCH.get()
}
fn invalidate() {
    IME_EPOCH.set(ime_epoch().wrapping_add(1))
}

// Modern Microsoft Pinyin can show candidates without WM_IME_STARTCOMPOSITION.
// Expose the current insertion point to Windows, but let GPUI draw the caret.
thread_local! { static CARET: Cell<Option<(i32,i32,i32)>> = const {Cell::new(None)}; }
pub fn caret(w: &Window, position: Option<gpui::Point<gpui::Pixels>>) {
    let Some(h) = hwnd(w) else { return };
    let scale = w.scale_factor();
    let current = position.map(|p| {
        (
            (f32::from(p.x) * scale).round() as i32,
            (f32::from(p.y) * scale).round() as i32,
            (21. * scale).round() as i32,
        )
    });
    // SAFETY: the caret belongs to the focused window on this UI thread.
    unsafe {
        if windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus() != h
            || CARET.get() == current
        {
            return;
        }
        let old = CARET.replace(current);
        if let Some((x, y, height)) = current {
            if old.is_none_or(|p| p.2 != height) {
                CreateCaret(h, std::ptr::null_mut(), 1, height);
            }
            SetCaretPos(x, y);
        } else if old.is_some() {
            DestroyCaret();
        }
    }
}

pub fn install(w: &Window) -> bool {
    // SAFETY: called on the owner thread. No borrowed state is stored by the callback.
    hwnd(w).is_some_and(|h| unsafe { SetWindowSubclass(h, Some(window_message), 1, 0) != 0 })
}

unsafe extern "system" fn window_message(
    h: HWND,
    msg: u32,
    wp: usize,
    mut lp: isize,
    id: usize,
    _: usize,
) -> isize {
    // SAFETY: all arguments come from comctl32 for our own HWND. Balance each
    // successful ImmGetContext with ImmReleaseContext on the same thread.
    unsafe {
        match msg {
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if wp == HTCAPTION as usize => {
                return DefWindowProcW(h, msg, wp, lp);
            }
            WM_NCHITTEST => {
                let mut p = windows_sys::Win32::Foundation::POINT {
                    x: lp as i16 as i32,
                    y: (lp >> 16) as i16 as i32,
                };
                if windows_sys::Win32::Graphics::Gdi::ScreenToClient(h, &mut p) != 0
                    && on_caption(p.x, p.y)
                {
                    return HTCAPTION as isize;
                }
            }
            WM_KEYDOWN if wp == VK_PROCESSKEY as usize => {
                // GPUI 0.2.2 maps VK_PROCESSKEY back to the original key before
                // dispatch. Let the IME consume it before any command shortcut.
                TranslateMessage(&MSG {
                    hwnd: h,
                    message: msg,
                    wParam: wp,
                    lParam: lp,
                    ..Default::default()
                });
                return 0;
            }
            WM_IME_SETCONTEXT => {
                // Inline preedit is painted by PX Shell. Keep native candidates.
                lp &= !(ISC_SHOWUICOMPOSITIONWINDOW as isize);
            }
            WM_IME_ENDCOMPOSITION | WM_INPUTLANGCHANGE => invalidate(),
            WM_IME_NOTIFY if wp == IMN_SETOPENSTATUS as usize => invalidate(),
            WM_KILLFOCUS | WM_LBUTTONDOWN | WM_INPUTLANGCHANGEREQUEST => {
                invalidate();
                if msg == WM_KILLFOCUS && CARET.take().is_some() {
                    DestroyCaret();
                }
                let ctx = ImmGetContext(h);
                if !ctx.is_null() {
                    if ImmGetCompositionStringW(ctx, GCS_COMPSTR, std::ptr::null_mut(), 0) > 0 {
                        ImmNotifyIME(ctx, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
                    }
                    ImmReleaseContext(h, ctx);
                }
            }
            WM_NCDESTROY => {
                RemoveWindowSubclass(h, Some(window_message), id);
            }
            _ => {}
        }
        DefSubclassProc(h, msg, wp, lp)
    }
}

fn desktop_command(host: &crate::Host) -> anyhow::Result<std::process::Command> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf, process::Command};
    host.validate()?;
    anyhow::ensure!(host.protocol == crate::Protocol::Rdp, "需要 RDP 主机");
    let mut buf = [0u16; 512];
    // SAFETY: buf is writable for the number of UTF-16 code units passed here.
    let n = unsafe {
        windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(
            buf.as_mut_ptr(),
            buf.len() as u32,
        )
    } as usize;
    anyhow::ensure!(n > 0 && n < buf.len(), "无法定位 Windows 系统目录");
    let mut cmd = Command::new(PathBuf::from(OsString::from_wide(&buf[..n])).join("mstsc.exe"));
    cmd.arg(format!("/v:{}", host.socket()));
    if host.fullscreen {
        cmd.arg("/f");
    }
    Ok(cmd)
}
pub fn open_desktop(host: &crate::Host) -> anyhow::Result<()> {
    use anyhow::Context;
    desktop_command(host)?
        .spawn()
        .context("请检查是否已安装 Windows 远程桌面连接组件")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn caption_preserves_controls_and_resize_edges() {
        CAPTION.set([Some((6, 6, 226, 48)), Some((375, 6, 1225, 48))]);
        assert!(on_caption(100, 24) && on_caption(700, 24));
        for (x, y) in [(10, 2), (340, 24), (1300, 24), (601, 55)] {
            assert!(!on_caption(x, y));
        }
        CAPTION.set([None; 2]);
        assert!(!on_caption(100, 24));
    }
    #[test]
    fn desktop_has_no_credentials_or_shell() {
        let mut host = crate::Host::parse("rdp://office:3310").unwrap();
        host.fullscreen = true;
        let cmd = desktop_command(&host).unwrap();
        let exe = std::path::Path::new(cmd.get_program());
        assert!(exe.is_absolute() && exe.ends_with("mstsc.exe"));
        assert!(cmd.get_args().eq(["/v:office:3310", "/f"]));
        host.secret = vec![1];
        assert!(desktop_command(&host).is_err());
    }
    #[test]
    fn end_composition_invalidates_marks() {
        let epoch = ime_epoch();
        invalidate();
        assert_ne!(ime_epoch(), epoch);
    }
}
