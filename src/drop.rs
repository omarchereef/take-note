//! Files dragged over the window from other programs, and the frame that shows they can be dropped.
use crate::ui::with;
use windows::{
    core::{implement, Ref, Result},
    Win32::{
        Foundation::*,
        Graphics::Gdi::ScreenToClient,
        System::{Com::*, Ole::*, SystemServices::MODIFIERKEYS_FLAGS},
        UI::{HiDpi::GetDpiForWindow, Shell::{DragQueryFileW, HDROP}, WindowsAndMessaging::SetForegroundWindow},
    },
};

#[implement(IDropTarget)]
struct Target(HWND, std::cell::Cell<bool>);

fn files(d: &Ref<IDataObject>) -> Vec<String> {
    let what = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    unsafe {
        let Some(mut m) = d.as_ref().and_then(|d| d.GetData(&what).ok()) else { return vec![] };
        let k = HDROP(m.u.hGlobal.0 as _);
        let all = (0..DragQueryFileW(k, u32::MAX, None)).map(|i| { let mut b = vec![0u16; DragQueryFileW(k, i, None) as usize + 1]; DragQueryFileW(k, i, Some(&mut b)); b.pop(); String::from_utf16_lossy(&b) }).collect();
        ReleaseStgMedium(&mut m);
        all
    }
}
impl Target_Impl {
    fn hint(&self, on: bool) { with(|a| { let on = on && !a.board.is_some() && !(a.active.is_some() && !a.is_file()); if a.drop_hint != on { a.drop_hint = on; a.redraw(); } }); }
}
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, how: *mut DROPEFFECT) -> Result<()> {
        self.1.set(!files(&d).is_empty());
        self.hint(self.1.get());
        self.DragOver(MODIFIERKEYS_FLAGS(0), &POINTL::default(), how)
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, how: *mut DROPEFFECT) -> Result<()> { unsafe { *how = if self.1.get() { DROPEFFECT_COPY } else { DROPEFFECT_NONE } }; Ok(()) }
    fn DragLeave(&self) -> Result<()> { self.hint(false); Ok(()) }
    fn Drop(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, at: &POINTL, how: *mut DROPEFFECT) -> Result<()> {
        self.hint(false);
        let all = files(&d);
        unsafe {
            *how = if all.is_empty() { DROPEFFECT_NONE } else { DROPEFFECT_COPY };
            if !all.is_empty() {
                let (mut p, k) = (POINT { x: at.x, y: at.y }, GetDpiForWindow(self.0) as f32 / 96.);
                let _ = ScreenToClient(self.0, &mut p);
                let _ = SetForegroundWindow(self.0);
                with(|a| a.dropped(all, (p.x as f32 / k, p.y as f32 / k)));
            }
        }
        Ok(())
    }
}
pub fn take_files(window: HWND) { unsafe { let t: IDropTarget = Target(window, Default::default()).into(); let _ = RegisterDragDrop(window, &t); } }
