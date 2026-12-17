use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{
    DefSubclassProc, ITaskbarList3, RemoveWindowSubclass, SetWindowSubclass, TaskbarList,
    THBF_DISABLED, THBF_ENABLED, THB_FLAGS, THB_ICON, THB_TOOLTIP, THBN_CLICKED, THUMBBUTTON,
    THUMBBUTTONFLAGS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIcon, DestroyIcon, RegisterWindowMessageW, HICON, WM_COMMAND, WM_NCDESTROY,
};

pub const BTN_PREV: u32 = 1001;
pub const BTN_PLAY_PAUSE: u32 = 1002;
pub const BTN_NEXT: u32 = 1003;

const SUBCLASS_ID: usize = 1;

#[derive(Clone, Copy, PartialEq, Eq)]
struct ButtonState {
    on_video: bool,
    paused: bool,
}

struct SharedState {
    taskbar: Option<ITaskbarList3>,
    btn_state: ButtonState,
    icon_prev: HICON,
    icon_play: HICON,
    icon_pause: HICON,
    icon_next: HICON,
}

impl Drop for SharedState {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyIcon(self.icon_prev);
            let _ = DestroyIcon(self.icon_play);
            let _ = DestroyIcon(self.icon_pause);
            let _ = DestroyIcon(self.icon_next);
        }
    }
}

struct SubclassData {
    msg_taskbar_created: u32,
    shared: Rc<RefCell<SharedState>>,
    on_click: Box<dyn Fn(u32)>,
}

pub struct TaskbarControls {
    hwnd: HWND,
    shared: Rc<RefCell<SharedState>>,
}

impl TaskbarControls {
    pub fn new(hwnd_raw: isize, on_click: impl Fn(u32) + 'static) -> Self {
        let hwnd = HWND(hwnd_raw as *mut c_void);
        let msg_taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) };

        let shared = Rc::new(RefCell::new(SharedState {
            taskbar: None,
            btn_state: ButtonState {
                on_video: false,
                paused: true,
            },
            icon_prev: create_glyph_icon(Glyph::Prev),
            icon_play: create_glyph_icon(Glyph::Play),
            icon_pause: create_glyph_icon(Glyph::Pause),
            icon_next: create_glyph_icon(Glyph::Next),
        }));

        let data = Box::new(SubclassData {
            msg_taskbar_created,
            shared: Rc::clone(&shared),
            on_click: Box::new(on_click),
        });

        unsafe {
            let _ = SetWindowSubclass(
                hwnd,
                Some(subclass_proc),
                SUBCLASS_ID,
                Box::into_raw(data) as usize,
            );
        }

        Self { hwnd, shared }
    }

    pub fn update(&self, on_video: bool, paused: bool) {
        let mut st = self.shared.borrow_mut();
        let next = ButtonState { on_video, paused };
        if st.btn_state == next {
            return;
        }
        st.btn_state = next;

        if let Some(ref tb) = st.taskbar {
            let buttons = build_buttons(&st);
            unsafe {
                let _ = tb.ThumbBarUpdateButtons(self.hwnd, &buttons);
            }
        }
    }
}

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    umsg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uidsubclass: usize,
    dwrefdata: usize,
) -> LRESULT {
    let data = unsafe { &*(dwrefdata as *const SubclassData) };

    if data.msg_taskbar_created != 0 && umsg == data.msg_taskbar_created {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            if let Ok(tb) =
                CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
            {
                if tb.HrInit().is_ok() {
                    let mut st = data.shared.borrow_mut();
                    let buttons = build_buttons(&st);
                    if tb.ThumbBarAddButtons(hwnd, &buttons).is_ok() {
                        st.taskbar = Some(tb);
                    }
                }
            }
        }
        return LRESULT(0);
    }

    if umsg == WM_COMMAND {
        let hi = ((wparam.0 >> 16) & 0xFFFF) as u32;
        let lo = (wparam.0 & 0xFFFF) as u32;
        if hi == THBN_CLICKED && (lo == BTN_PREV || lo == BTN_PLAY_PAUSE || lo == BTN_NEXT) {
            (data.on_click)(lo);
            return LRESULT(0);
        }
    }

    if umsg == WM_NCDESTROY {
        unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID);
            drop(Box::from_raw(dwrefdata as *mut SubclassData));
        }
    }

    unsafe { DefSubclassProc(hwnd, umsg, wparam, lparam) }
}

fn build_buttons(st: &SharedState) -> [THUMBBUTTON; 3] {
    let flags: THUMBBUTTONFLAGS = if st.btn_state.on_video {
        THBF_ENABLED
    } else {
        THBF_DISABLED
    };
    let mask = THB_ICON | THB_TOOLTIP | THB_FLAGS;

    let (pp_icon, pp_tip) = if st.btn_state.paused {
        (st.icon_play, "Play")
    } else {
        (st.icon_pause, "Pause")
    };

    [
        THUMBBUTTON {
            dwMask: mask,
            iId: BTN_PREV,
            iBitmap: 0,
            hIcon: st.icon_prev,
            szTip: encode_tip("Previous"),
            dwFlags: flags,
        },
        THUMBBUTTON {
            dwMask: mask,
            iId: BTN_PLAY_PAUSE,
            iBitmap: 0,
            hIcon: pp_icon,
            szTip: encode_tip(pp_tip),
            dwFlags: flags,
        },
        THUMBBUTTON {
            dwMask: mask,
            iId: BTN_NEXT,
            iBitmap: 0,
            hIcon: st.icon_next,
            szTip: encode_tip("Next"),
            dwFlags: flags,
        },
    ]
}

fn encode_tip(text: &str) -> [u16; 260] {
    let mut buf = [0u16; 260];
    for (i, unit) in text.encode_utf16().take(259).enumerate() {
        buf[i] = unit;
    }
    buf
}

#[derive(Clone, Copy)]
enum Glyph {
    Prev,
    Play,
    Pause,
    Next,
}

fn create_glyph_icon(glyph: Glyph) -> HICON {
    const SIZE: usize = 24;
    let mut bgra = vec![0u8; SIZE * SIZE * 4];
    let and_mask = vec![0u8; (SIZE * SIZE) / 8];

    for y in 0..SIZE {
        for x in 0..SIZE {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let hit = match glyph {
                Glyph::Play => {
                    fx >= 7.0
                        && fx <= 19.0
                        && {
                            let t = (fx - 7.0) / 12.0;
                            (fy - 12.0).abs() <= 6.5 * (1.0 - t)
                        }
                }
                Glyph::Pause => {
                    fy >= 6.0 && fy <= 18.0 && ((fx >= 6.5 && fx <= 10.0) || (fx >= 14.0 && fx <= 17.5))
                }
                Glyph::Prev => {
                    let bar = fy >= 6.0 && fy <= 18.0 && fx >= 5.5 && fx <= 8.0;
                    let tri = fx >= 9.0
                        && fx <= 18.5
                        && {
                            let t = (18.5 - fx) / 9.5;
                            (fy - 12.0).abs() <= 6.0 * (1.0 - t)
                        };
                    bar || tri
                }
                Glyph::Next => {
                    let bar = fy >= 6.0 && fy <= 18.0 && fx >= 16.0 && fx <= 18.5;
                    let tri = fx >= 5.5
                        && fx <= 15.0
                        && {
                            let t = (fx - 5.5) / 9.5;
                            (fy - 12.0).abs() <= 6.0 * (1.0 - t)
                        };
                    bar || tri
                }
            };

            if hit {
                let idx = (y * SIZE + x) * 4;
                bgra[idx] = 245;
                bgra[idx + 1] = 245;
                bgra[idx + 2] = 245;
                bgra[idx + 3] = 255;
            }
        }
    }

    unsafe { CreateIcon(None, SIZE as i32, SIZE as i32, 1, 32, and_mask.as_ptr(), bgra.as_ptr()) }
        .unwrap_or_default()
}
