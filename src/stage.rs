use crate::StageEvent;
use eframe::egui::{ColorImage, Context, TextureId, ViewportId};
use std::{
    cell::{Cell, RefCell},
    io,
    mem::size_of,
    ptr::{null, null_mut},
    sync::{mpsc, OnceLock},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

const CLASS: &[u16] = &[
    83, 80, 77, 97, 115, 99, 111, 116, 76, 97, 121, 101, 114, 101, 100, 0,
];

pub(crate) struct Stage {
    hwnd: HWND,
    state: Box<State>,
    drawn: Option<(TextureId, [u32; 2])>,
    topmost: Option<bool>,
}

struct State {
    ctx: Context,
    main_window: HWND,
    events: RefCell<Vec<StageEvent>>,
    menus: RefCell<Menus>,
    popup_open: Cell<bool>,
    popup_send: mpsc::Sender<Option<StageEvent>>,
    popup_result: mpsc::Receiver<Option<StageEvent>>,
    drag: Cell<Option<Drag>>,
    size: Cell<[u32; 2]>,
}

struct Popup {
    handle: HMENU,
    actions: Vec<StageEvent>,
}

impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            DestroyMenu(self.handle);
        }
    }
}

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Menus {
    pub outfits: Vec<String>,
    pub voices: Vec<(String, String)>,
}

#[derive(Clone, Copy)]
struct Drag {
    cursor: POINT,
    origin: POINT,
    moved: bool,
}

impl Stage {
    pub fn new(ctx: &Context, main_window: HWND) -> io::Result<Self> {
        static CLASS_REGISTERED: OnceLock<Result<(), i32>> = OnceLock::new();
        let instance = unsafe { GetModuleHandleW(null()) };
        let registered = CLASS_REGISTERED.get_or_init(|| unsafe {
            let window_class = WNDCLASSW {
                hInstance: instance,
                lpfnWndProc: Some(window_proc),
                lpszClassName: CLASS.as_ptr(),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                ..std::mem::zeroed()
            };
            if RegisterClassW(&window_class) == 0 {
                return Err(io::Error::last_os_error().raw_os_error().unwrap_or(1));
            }
            Ok(())
        });
        if let Err(code) = registered {
            return Err(io::Error::from_raw_os_error(*code));
        }

        let (popup_send, popup_result) = mpsc::channel();
        let state = Box::new(State {
            ctx: ctx.clone(),
            main_window,
            menus: RefCell::default(),
            popup_open: Cell::new(false),
            popup_send,
            popup_result,
            events: RefCell::default(),
            drag: Cell::new(None),
            size: Cell::new([1, 1]),
        });
        let title = wide("Simple PSD Mascot");
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                CLASS.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        };
        if hwnd.is_null() {
            return Err(io::Error::last_os_error());
        }
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&*state as *const State) as isize);
        }
        Ok(Self {
            hwnd,
            state,
            drawn: None,
            topmost: None,
        })
    }

    pub fn events(&self) -> Vec<StageEvent> {
        self.state.events.take()
    }

    pub fn update(
        &mut self,
        id: TextureId,
        image: &ColorImage,
        scale: f32,
        topmost: bool,
        menus: Menus,
    ) -> io::Result<()> {
        self.state.menus.replace(menus);
        let size = image
            .size
            .map(|n| (n as f32 * scale).round().clamp(1.0, 8192.0) as u32);
        if self.drawn != Some((id, size)) {
            let (x, y) = if self.drawn.is_some() {
                let mut rect: RECT = unsafe { std::mem::zeroed() };
                unsafe {
                    GetWindowRect(self.hwnd, &mut rect);
                }
                (rect.left, rect.top)
            } else {
                let mut rect: RECT = unsafe { std::mem::zeroed() };
                if unsafe {
                    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut rect as *mut RECT).cast(), 0)
                } != 0
                {
                    (
                        (rect.right - size[0] as i32 - 48).max(rect.left),
                        (rect.bottom - size[1] as i32 - 48).max(rect.top),
                    )
                } else {
                    (48, 48)
                }
            };
            self.paint(image, size, POINT { x, y })?;
            self.state.size.set(size);
            if self.drawn.is_none() {
                unsafe {
                    ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                }
            }
            self.drawn = Some((id, size));
        }
        if self.topmost != Some(topmost) {
            let after = if topmost {
                HWND_TOPMOST
            } else {
                HWND_NOTOPMOST
            };
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    after,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            self.topmost = Some(topmost);
        }
        Ok(())
    }

    fn paint(
        &self,
        image: &ColorImage,
        [width, height]: [u32; 2],
        position: POINT,
    ) -> io::Result<()> {
        let [source_width, source_height] = image.size.map(|n| n as u32);
        let mut pixels = image::RgbaImage::new(source_width, source_height);
        for (out, input) in pixels.pixels_mut().zip(&image.pixels) {
            *out = image::Rgba(dib_pixel(*input));
        }
        let pixels = if (source_width, source_height) == (width, height) {
            pixels
        } else {
            image::imageops::resize(
                &pixels,
                width,
                height,
                image::imageops::FilterType::Triangle,
            )
        };
        let size = SIZE {
            cx: width as i32,
            cy: height as i32,
        };
        let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size.cx,
            biHeight: -size.cy,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..unsafe { std::mem::zeroed() }
        };

        // A top-down DIB provides premultiplied BGRA directly to the desktop compositor.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err(io::Error::last_os_error());
            }
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                let error = io::Error::last_os_error();
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
                DeleteDC(dc);
                return Err(error);
            }
            let original = SelectObject(dc, bitmap);
            if original.is_null() || original as isize == -1 {
                let error = io::Error::last_os_error();
                DeleteObject(bitmap);
                DeleteDC(dc);
                return Err(error);
            }
            let bytes = pixels.as_raw();
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), bits.cast(), bytes.len());
            let source = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let updated = UpdateLayeredWindow(
                self.hwnd,
                null_mut(),
                &position,
                &size,
                dc,
                &source,
                0,
                &blend,
                ULW_ALPHA,
            );
            let result = if updated == 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            };
            SelectObject(dc, original);
            DeleteObject(bitmap);
            DeleteDC(dc);
            result
        }
    }
}

fn dib_pixel(pixel: eframe::egui::Color32) -> [u8; 4] {
    let [r, g, b, a] = pixel.to_array();
    match a {
        0 => [0; 4],
        255 => [b, g, r, 255],
        _ => {
            // egui premultiplies in linear light, while a Windows DIB uses byte-space alpha.
            let [r, g, b, _] = pixel.to_srgba_unmultiplied();
            let premultiply = |channel| ((channel as u16 * a as u16 + 127) / 255) as u8;
            [premultiply(b), premultiply(g), premultiply(r), a]
        }
    }
}

#[cfg(test)]
#[test]
fn dib_pixels_use_byte_space_premultiplication() {
    use eframe::egui::Color32;
    assert_eq!(dib_pixel(Color32::TRANSPARENT), [0, 0, 0, 0]);
    assert_eq!(
        dib_pixel(Color32::from_rgb(220, 20, 80)),
        [80, 20, 220, 255]
    );
    let [b, g, r, a] = dib_pixel(Color32::from_rgba_unmultiplied(220, 20, 80, 128));
    assert_eq!(a, 128);
    for (actual, expected) in [(b, 40), (g, 10), (r, 110)] {
        assert!(actual.abs_diff(expected) <= 1);
    }
}

#[cfg(test)]
#[test]
fn hide_command_hides_the_native_window_before_repaint() {
    let stage = Stage::new(&Context::default(), null_mut()).unwrap();
    unsafe {
        SetWindowPos(
            stage.hwnd,
            null_mut(),
            -32000,
            -32000,
            0,
            0,
            SWP_NOZORDER | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        ShowWindow(stage.hwnd, SW_SHOWNOACTIVATE);
        assert_ne!(IsWindowVisible(stage.hwnd), 0);
    }

    stage.state.command(stage.hwnd, StageEvent::Hide);

    assert_eq!(unsafe { IsWindowVisible(stage.hwnd) }, 0);
    assert!(stage
        .events()
        .iter()
        .any(|event| matches!(event, StageEvent::Hide)));
}

impl Drop for Stage {
    fn drop(&mut self) {
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            DestroyWindow(self.hwnd);
        }
    }
}

impl State {
    fn push(&self, event: StageEvent) {
        self.events.borrow_mut().push(event);
        self.ctx.request_repaint();
    }

    fn command(&self, hwnd: HWND, event: StageEvent) {
        if matches!(event, StageEvent::Hide) {
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
            }
        }
        self.events.borrow_mut().push(event);
        // Wake the main window even when it did not receive the mouse input.
        self.ctx.request_repaint_of(ViewportId::ROOT);
        if !self.main_window.is_null() {
            unsafe {
                RedrawWindow(
                    self.main_window,
                    null(),
                    null_mut(),
                    RDW_INVALIDATE | RDW_INTERNALPAINT,
                );
            }
        }
    }
}

const MENU_RESULT: u32 = WM_APP + 17;

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const State;
    let Some(state) = state.as_ref() else {
        return DefWindowProcW(hwnd, message, wparam, lparam);
    };
    match message {
        WM_CLOSE => state.command(hwnd, StageEvent::Hide),
        MENU_RESULT => {
            state.popup_open.set(false);
            if let Ok(Some(action)) = state.popup_result.try_recv() {
                state.command(hwnd, action);
            }
        }
        WM_LBUTTONDOWN => {
            let mut rect: RECT = std::mem::zeroed();
            let mut cursor: POINT = std::mem::zeroed();
            if GetWindowRect(hwnd, &mut rect) != 0 && GetCursorPos(&mut cursor) != 0 {
                state.drag.set(Some(Drag {
                    cursor,
                    origin: POINT {
                        x: rect.left,
                        y: rect.top,
                    },
                    moved: false,
                }));
                SetCapture(hwnd);
            }
            state.push(StageEvent::Activity);
        }
        WM_MOUSEMOVE => {
            if let Some(mut drag) = state.drag.get() {
                let mut cursor: POINT = std::mem::zeroed();
                if GetCursorPos(&mut cursor) != 0 {
                    let dx = cursor.x - drag.cursor.x;
                    let dy = cursor.y - drag.cursor.y;
                    if drag.moved || dx.abs() >= 4 || dy.abs() >= 4 {
                        drag.moved = true;
                        state.drag.set(Some(drag));
                        SetWindowPos(
                            hwnd,
                            null_mut(),
                            drag.origin.x + dx,
                            drag.origin.y + dy,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                }
            }
            state.push(StageEvent::Activity);
        }
        WM_CAPTURECHANGED => state.drag.set(None),
        WM_LBUTTONUP => {
            if let Some(drag) = state.drag.take() {
                ReleaseCapture();
                if !drag.moved {
                    let [width, height] = state.size.get();
                    let x = (lparam as i16) as f32 / width as f32;
                    let y = ((lparam >> 16) as i16) as f32 / height as f32;
                    if (0.0..1.0).contains(&x) && (0.0..1.0).contains(&y) {
                        state.push(StageEvent::Touch(x, y));
                    }
                }
            }
        }
        WM_RBUTTONUP => {
            state.push(StageEvent::Activity);
            show_menu(hwnd, state);
        }
        _ => return DefWindowProcW(hwnd, message, wparam, lparam),
    }
    0
}

unsafe fn show_menu(hwnd: HWND, state: &State) {
    if state.popup_open.get() {
        return;
    }
    let mut cursor: POINT = std::mem::zeroed();
    if GetCursorPos(&mut cursor) == 0 {
        return;
    }
    let entries = state.menus.borrow().clone();
    state.popup_open.set(true);
    let sender = state.popup_send.clone();
    SetForegroundWindow(hwnd);
    let owner = hwnd as usize;
    let spawned = std::thread::Builder::new()
        .name("mascot-menu".into())
        .spawn(move || {
            let stage = owner as HWND;
            let result = show_popup(stage, cursor, entries);
            if sender.send(result).is_ok() {
                PostMessageW(stage, MENU_RESULT, 0, 0);
            }
        });
    if spawned.is_err() {
        state.popup_open.set(false);
    }
}

unsafe fn show_popup(stage: HWND, cursor: POINT, entries: Menus) -> Option<StageEvent> {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return None;
    }
    let mut actions = Vec::new();
    for (section, items) in [
        (
            "着替え",
            entries
                .outfits
                .into_iter()
                .map(|name| (name.clone(), StageEvent::Outfit(name)))
                .collect::<Vec<_>>(),
        ),
        (
            "セリフ",
            entries
                .voices
                .into_iter()
                .map(|(id, name)| (name, StageEvent::Voice(id)))
                .collect::<Vec<_>>(),
        ),
    ] {
        if items.is_empty() {
            continue;
        }
        let submenu = CreatePopupMenu();
        if submenu.is_null() {
            continue;
        }
        for (name, action) in items {
            actions.push(action);
            AppendMenuW(submenu, MF_STRING, actions.len(), wide(&name).as_ptr());
        }
        if AppendMenuW(menu, MF_POPUP, submenu as usize, wide(section).as_ptr()) == 0 {
            DestroyMenu(submenu);
        }
    }
    actions.push(StageEvent::Hide);
    AppendMenuW(
        menu,
        MF_STRING,
        actions.len(),
        wide("マスコットを隠す").as_ptr(),
    );
    let mut popup = Popup {
        handle: menu,
        actions,
    };
    // The native menu loop and its owner both belong to this thread.
    let owner = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        CLASS.as_ptr(),
        null(),
        WS_POPUP,
        -32000,
        -32000,
        1,
        1,
        stage,
        null_mut(),
        GetModuleHandleW(null()),
        null(),
    );
    if owner.is_null() {
        return None;
    }
    ShowWindow(owner, SW_SHOWNOACTIVATE);
    SetForegroundWindow(owner);
    let command = TrackPopupMenuEx(
        menu,
        TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_NOANIMATION,
        cursor.x,
        cursor.y,
        owner,
        null(),
    );
    DestroyWindow(owner);
    if command > 0 && (command as usize) <= popup.actions.len() {
        Some(popup.actions.swap_remove(command as usize - 1))
    } else {
        None
    }
}
fn wide(text: &str) -> Vec<u16> {
    text.replace('\0', " ")
        .encode_utf16()
        .chain(Some(0))
        .collect()
}
