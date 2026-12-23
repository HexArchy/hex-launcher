//! What a screen reader finds: the text of the screen and its buttons, by UI Automation.
#![allow(non_upper_case_globals)] // names of UI Automation constants

use crate::show::{Id, Kind, Widget};
use std::sync::{Arc, Mutex};
use windows::core::{implement, ComObject, IUnknown, IUnknownImpl, Interface, Result, BSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// Sent to the window when a screen reader presses a button; `wParam` is its place in the list.
pub const PRESS: u32 = WM_APP + 1;

#[derive(Default)]
pub struct Seen {
    pub text: String,
    pub widgets: Vec<Widget>,
    pub focus: usize,
    /// Units of the scene to pixels of the window: scale and offset.
    pub scale: f32,
    pub origin: (f32, f32),
}

pub type Shared = Arc<Mutex<Seen>>;

const TEXT: usize = usize::MAX;

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot)]
struct Root {
    hwnd: isize,
    seen: Shared,
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IInvokeProvider, IToggleProvider)]
struct Part {
    hwnd: isize,
    seen: Shared,
    /// Index in the list, or `TEXT`.
    n: usize,
}

fn hwnd(h: isize) -> HWND {
    HWND(h as *mut _)
}

fn root(h: isize, seen: &Shared) -> ComObject<Root> {
    ComObject::new(Root { hwnd: h, seen: seen.clone() })
}
fn part(h: isize, seen: &Shared, n: usize) -> ComObject<Part> {
    ComObject::new(Part { hwnd: h, seen: seen.clone(), n })
}
fn fragment(h: isize, seen: &Shared, n: usize) -> Result<IRawElementProviderFragment> {
    Ok(part(h, seen, n).to_interface())
}
fn nothing<T>() -> Result<T> {
    Err(windows::core::Error::empty())
}

/// Answer to WM_GETOBJECT.
pub fn answer(h: HWND, w: WPARAM, l: LPARAM, seen: &Shared) -> LRESULT {
    let p: IRawElementProviderSimple = root(h.0 as isize, seen).to_interface();
    // SAFETY: a live window and provider.
    unsafe { UiaReturnRawElementProvider(h, w, l, &p) }
}

pub fn said(h: HWND, seen: &Shared) {
    raise(h, seen, TEXT, UIA_LiveRegionChangedEventId);
}
pub fn focused(h: HWND, seen: &Shared) {
    let n = seen.lock().unwrap().focus;
    raise(h, seen, n, UIA_AutomationFocusChangedEventId);
}

fn raise(h: HWND, seen: &Shared, n: usize, event: UIA_EVENT_ID) {
    // SAFETY: a live provider.
    unsafe {
        if UiaClientsAreListening().as_bool() {
            let p: IRawElementProviderSimple = part(h.0 as isize, seen, n).to_interface();
            let _ = UiaRaiseAutomationEvent(&p, event);
        }
    }
}

impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        nothing()
    }
    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match id {
            UIA_NamePropertyId => VARIANT::from(BSTR::from("Hex Launcher")),
            UIA_ControlTypePropertyId => VARIANT::from(UIA_PaneControlTypeId.0),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        // SAFETY: the window lives as long as its provider is asked.
        unsafe { UiaHostProviderFromHwnd(hwnd(self.hwnd)) }
    }
}

impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let n = self.seen.lock().unwrap().widgets.len();
        match d {
            NavigateDirection_FirstChild => fragment(self.hwnd, &self.seen, TEXT),
            NavigateDirection_LastChild => fragment(self.hwnd, &self.seen, n.checked_sub(1).unwrap_or(TEXT)),
            _ => nothing(),
        }
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        nothing()
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(UiaRect::default())
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        nothing()
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.to_interface())
    }
}

impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let n = self.seen.lock().unwrap().widgets.len();
        for i in 0..n {
            let r = part(self.hwnd, &self.seen, i).area();
            if x >= r.left && y >= r.top && x < r.left + r.width && y < r.top + r.height {
                return fragment(self.hwnd, &self.seen, i);
            }
        }
        nothing()
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let s = self.seen.lock().unwrap();
        let n = if s.widgets.is_empty() { TEXT } else { s.focus.min(s.widgets.len() - 1) };
        drop(s);
        fragment(self.hwnd, &self.seen, n)
    }
}

impl Part {
    fn widget(&self) -> Option<Widget> {
        self.seen.lock().unwrap().widgets.get(self.n).cloned()
    }

    fn area(&self) -> UiaRect {
        let s = self.seen.lock().unwrap();
        let mut o = POINT::default();
        // SAFETY: `o` is a live local.
        unsafe {
            let _ = ClientToScreen(hwnd(self.hwnd), &mut o);
        }
        let at = if self.n == TEXT {
            crate::scene::Rect::new(104.0, 200.0, 640.0, 160.0)
        } else {
            s.widgets.get(self.n).map_or(crate::scene::Rect::new(0.0, 0.0, 0.0, 0.0), |w| w.at)
        };
        let px = |v: f32| f64::from(v * s.scale);
        UiaRect {
            left: f64::from(o.x) + f64::from(s.origin.0) + px(at.x),
            top: f64::from(o.y) + f64::from(s.origin.1) + px(at.y),
            width: px(at.w),
            height: px(at.h),
        }
    }

    fn press(&self) {
        // SAFETY: only numbers are sent.
        unsafe {
            let _ = PostMessageW(Some(hwnd(self.hwnd)), PRESS, WPARAM(self.n), LPARAM(0));
        }
    }
}

impl IRawElementProviderSimple_Impl for Part_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }
    fn GetPatternProvider(&self, id: UIA_PATTERN_ID) -> Result<IUnknown> {
        let toggle = matches!(self.widget(), Some(w) if matches!(w.kind, Kind::Switch(_)));
        match id {
            UIA_TogglePatternId if toggle => self.to_interface::<IToggleProvider>().cast(),
            UIA_InvokePatternId if !toggle && self.n != TEXT => self.to_interface::<IInvokeProvider>().cast(),
            _ => nothing(),
        }
    }
    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let text = |s: &str| VARIANT::from(BSTR::from(s));
        let Some(w) = self.widget() else {
            return Ok(match id {
                UIA_NamePropertyId if self.n == TEXT => text(&self.seen.lock().unwrap().text),
                UIA_ControlTypePropertyId => VARIANT::from(UIA_TextControlTypeId.0),
                UIA_LiveSettingPropertyId => VARIANT::from(Polite.0),
                _ => VARIANT::default(),
            });
        };
        Ok(match id {
            UIA_NamePropertyId => text(&w.label),
            UIA_HelpTextPropertyId => text(&w.note),
            UIA_ControlTypePropertyId => VARIANT::from(UIA_ButtonControlTypeId.0),
            UIA_AutomationIdPropertyId => text(&format!("{:?}", w.id)),
            UIA_IsKeyboardFocusablePropertyId | UIA_IsEnabledPropertyId => VARIANT::from(true),
            UIA_HasKeyboardFocusPropertyId => VARIANT::from(self.seen.lock().unwrap().focus == self.n),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        nothing()
    }
}

impl IRawElementProviderFragment_Impl for Part_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let len = self.seen.lock().unwrap().widgets.len();
        let to = match (d, self.n) {
            (NavigateDirection_Parent, _) => return Ok(root(self.hwnd, &self.seen).to_interface()),
            (NavigateDirection_NextSibling, TEXT) => 0,
            (NavigateDirection_NextSibling, n) => n + 1,
            (NavigateDirection_PreviousSibling, TEXT) => return nothing(),
            (NavigateDirection_PreviousSibling, 0) => TEXT,
            (NavigateDirection_PreviousSibling, n) => n - 1,
            _ => return nothing(),
        };
        if to != TEXT && to >= len {
            return nothing();
        }
        fragment(self.hwnd, &self.seen, to)
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        // SAFETY: an array of two 32-bit numbers, filled from live locals; UI Automation frees it.
        unsafe {
            let a = SafeArrayCreateVector(VT_I4, 0, 2);
            for (i, v) in [UiaAppendRuntimeId as i32, self.widget().map_or(-1, |w| w.id as i32)].iter().enumerate() {
                SafeArrayPutElement(a, &(i as i32), std::ptr::from_ref(v).cast())?;
            }
            Ok(a)
        }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(self.area())
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        nothing()
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(root(self.hwnd, &self.seen).to_interface())
    }
}

impl IInvokeProvider_Impl for Part_Impl {
    fn Invoke(&self) -> Result<()> {
        self.press();
        Ok(())
    }
}

impl IToggleProvider_Impl for Part_Impl {
    fn Toggle(&self) -> Result<()> {
        self.press();
        Ok(())
    }
    fn ToggleState(&self) -> Result<ToggleState> {
        Ok(match self.widget().map(|w| w.kind) {
            Some(Kind::Switch(true)) => ToggleState_On,
            _ => ToggleState_Off,
        })
    }
}

/// The button a message from a screen reader means.
pub fn pressed(seen: &Shared, n: usize) -> Option<Id> {
    seen.lock().unwrap().widgets.get(n).map(|w| w.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Rect;

    #[test]
    fn a_reader_walks_from_the_text_through_the_buttons() {
        let w = |id, kind, label: &str| Widget { id, kind, at: Rect::new(10.0, 20.0, 30.0, 40.0), label: label.into(), note: String::new() };
        let seen: Shared = Arc::new(Mutex::new(Seen {
            text: "Hello".into(),
            widgets: vec![w(Id::Primary, Kind::Primary, "Go"), w(Id::Desktop, Kind::Switch(true), "Icon")],
            focus: 1,
            scale: 2.0,
            origin: (0.0, 0.0),
        }));
        let r: IRawElementProviderFragment = root(0, &seen).to_interface();
        let name = |f: &IRawElementProviderFragment| {
            // SAFETY: live providers of our own.
            unsafe { f.cast::<IRawElementProviderSimple>().unwrap().GetPropertyValue(UIA_NamePropertyId).unwrap().to_string() }
        };
        // SAFETY: live providers of our own.
        unsafe {
            let a = r.Navigate(NavigateDirection_FirstChild).unwrap();
            let b = a.Navigate(NavigateDirection_NextSibling).unwrap();
            let c = b.Navigate(NavigateDirection_NextSibling).unwrap();
            assert_eq!((name(&a), name(&b), name(&c)), ("Hello".into(), "Go".into(), "Icon".into()));
            assert!(c.Navigate(NavigateDirection_NextSibling).is_err());
            assert_eq!(b.BoundingRectangle().unwrap().width, 60.0);
            let t: IToggleProvider = c.cast::<IRawElementProviderSimple>().unwrap().GetPatternProvider(UIA_TogglePatternId).unwrap().cast().unwrap();
            assert_eq!(t.ToggleState().unwrap(), ToggleState_On);
            assert_eq!(pressed(&seen, 1), Some(Id::Desktop));
        }
    }
}
