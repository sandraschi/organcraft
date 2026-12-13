//! CLAP gui extension (Windows): the editor drawn by [`crate::editor`] in an egui-baseview
//! window embedded in the host's window.
//!
//! Threads: the window runs on the host's main thread. It reads the organ through the shared
//! [`ConsoleSlot`] (the console is internally locked, so stop and coupler changes take effect at
//! once, held keys included) and the parameter cache. Parameter edits go through a lock-free
//! ring to the audio thread, which applies them and reports them to the host as automation
//! (`process` or `params.flush`). The window never holds the engine lock while drawing; it takes
//! it only to load an organ.

use crate::editor::{self, Action, EditorUi, View, BASE_SIZE};
use crate::engine::{ClapOrganEngine, ConsoleSlot};
use crate::params::{param_index, GuiMsg, N_PARAMS, PARAM_REGISTRATION};
use crate::plugin::this;
use clap_sys::ext::gui::{
    clap_gui_resize_hints, clap_plugin_gui, clap_window, CLAP_WINDOW_API_WIN32,
};
use clap_sys::ext::params::{clap_host_params, CLAP_EXT_PARAMS};
use clap_sys::ext::state::{clap_host_state, CLAP_EXT_STATE};
use clap_sys::host::clap_host;
use clap_sys::plugin::clap_plugin;
use egui_baseview::baseview::dpi::{LogicalSize, PhysicalSize};
use egui_baseview::{baseview, EguiWindow, EguiWindowSettings};
use raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
use std::ffi::{c_char, CStr};
use std::num::NonZeroIsize;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

pub(crate) static GUI_EXT: clap_plugin_gui = clap_plugin_gui {
    is_api_supported: Some(gui_is_api_supported),
    get_preferred_api: Some(gui_get_preferred_api),
    create: Some(gui_create),
    destroy: Some(gui_destroy),
    set_scale: Some(gui_set_scale),
    get_size: Some(gui_get_size),
    can_resize: Some(gui_can_resize),
    get_resize_hints: Some(gui_get_resize_hints),
    adjust_size: Some(gui_adjust_size),
    set_size: Some(gui_set_size),
    set_parent: Some(gui_set_parent),
    set_transient: Some(gui_set_transient),
    suggest_title: Some(gui_suggest_title),
    show: Some(gui_show),
    hide: Some(gui_hide),
};

const MIN_SIZE: (f64, f64) = (640.0, 420.0);

/// The open editor of one plug-in instance (main thread only).
pub(crate) struct Editor {
    window: baseview::Window,
    scale: f64,
}

/// The host's window, as the parent of ours.
struct HostParent(RawWindowHandle);

impl HasWindowHandle for HostParent {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: the host keeps its window alive while it is our parent (CLAP gui contract:
        // `set_parent` names a window that outlives the embedded editor until `destroy`).
        Ok(unsafe { WindowHandle::borrow_raw(self.0) })
    }
}

/// The host pointer, for the callbacks the editor makes from the main thread.
struct HostRef(*const clap_host);

// SAFETY: the editor runs on the host's main thread (baseview windows on Windows live on the
// thread that created them, which CLAP requires to be the main thread). The pointer is only
// dereferenced there, and the host outlives the plug-in instance.
unsafe impl Send for HostRef {}

impl HostRef {
    fn ext<T>(&self, id: &CStr) -> Option<&T> {
        // SAFETY: host pointer valid for the plug-in's lifetime; null handled.
        let host = unsafe { self.0.as_ref() }?;
        let get = host.get_extension?;
        // SAFETY: calling the host's own lookup with its own pointer.
        let ptr = unsafe { get(self.0, id.as_ptr()) };
        // SAFETY: a non-null result is the host's vtable for `id`.
        unsafe { ptr.cast::<T>().as_ref() }
    }

    fn mark_dirty(&self) {
        if let Some(f) = self
            .ext::<clap_host_state>(CLAP_EXT_STATE)
            .and_then(|s| s.mark_dirty)
        {
            // SAFETY: main-thread host callback with the host's pointer.
            unsafe { f(self.0) };
        }
    }

    fn request_flush(&self) {
        if let Some(f) = self
            .ext::<clap_host_params>(CLAP_EXT_PARAMS)
            .and_then(|p| p.request_flush)
        {
            // SAFETY: host callback with the host's pointer; callable from any thread.
            unsafe { f(self.0) };
        }
    }
}

struct EditorApp {
    slot: ConsoleSlot,
    engine: Arc<Mutex<ClapOrganEngine>>,
    params: Arc<[AtomicU32; N_PARAMS]>,
    zoom: Arc<AtomicU32>,
    tx: rtrb::Producer<GuiMsg>,
    host: HostRef,
    ui_state: EditorUi,
    error: Option<String>,
    loader: crate::loader::Loader,
    callback: crate::plugin::HostCallback,
    /// The last view of the console: which console, at which change count. Rebuilt only when
    /// the console reports a change, so the editor takes the console's lock (which the audio
    /// thread takes for every note) on changes only, not ten times a second.
    cache: Option<(usize, u64, View)>,
}

impl EditorApp {
    fn view(&mut self) -> View {
        let console = Arc::clone(&self.slot.lock().unwrap_or_else(PoisonError::into_inner));
        let id = Arc::as_ptr(&console) as usize;
        let changes = console.changes();
        let fresh = !matches!(&self.cache, Some((i, c, _)) if *i == id && *c == changes);
        if fresh {
            let built = View {
                organ_name: console.organ_name(),
                manuals: console.manuals(),
                stops: console.stops(),
                couplers: console.couplers(),
                tremulants: console.tremulants(),
                switches: console.panel_switches(),
                ..View::default()
            };
            self.cache = Some((id, changes, built));
        }
        let base = self.cache.as_ref().map(|c| c.2.clone()).unwrap_or_default();
        View {
            // Lock-free, every frame.
            voices: console.voices(),
            params: editor::params_from_bits(&self.params),
            // The loader's own lock: never the engine's, which `process` needs.
            error: self.error.clone().or_else(|| self.loader.error()),
            loading: self.loader.loading().map(|(p, _)| {
                p.file_name().map_or_else(
                    || p.display().to_string(),
                    |n| n.to_string_lossy().into_owned(),
                )
            }),
            ..base
        }
    }

    fn apply(&mut self, action: Action) {
        let console = Arc::clone(&self.slot.lock().unwrap_or_else(PoisonError::into_inner));
        // A hand change leaves the Registration parameter's step: set it back to Manual (0),
        // which draws nothing, so host and editor stop showing a registration that is gone.
        if matches!(
            action,
            Action::Stop(..)
                | Action::Coupler(..)
                | Action::Tremulant(..)
                | Action::Switch(..)
                | Action::GeneralCancel
        ) {
            if let Some(i) = param_index(PARAM_REGISTRATION) {
                if f32::from_bits(self.params[i].load(Ordering::Relaxed)) != 0.0 {
                    self.params[i].store(0.0f32.to_bits(), Ordering::Relaxed);
                    for m in [
                        GuiMsg::Begin(PARAM_REGISTRATION),
                        GuiMsg::Set(PARAM_REGISTRATION, 0.0),
                        GuiMsg::End(PARAM_REGISTRATION),
                    ] {
                        let _ = self.tx.push(m);
                    }
                    self.host.request_flush();
                }
            }
        }
        match action {
            Action::Stop(i, on) => console.set_stop(i, on),
            Action::Coupler(i, on) => console.set_coupler(i, on),
            Action::Tremulant(i, on) => console.set_tremulant(i, on),
            Action::Switch(i, on) => console.set_switch(i, on),
            Action::GeneralCancel => console.general_cancel(),
            Action::Param(msg) => {
                if let GuiMsg::Set(id, v) = msg {
                    if let Some(i) = param_index(id) {
                        self.params[i].store(v.to_bits(), Ordering::Relaxed);
                    }
                }
                let _ = self.tx.push(msg);
                self.host.request_flush();
            }
            Action::OpenOrgan => self.open_organ(),
        }
        self.host.mark_dirty();
    }

    fn open_organ(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Open a GrandOrgue organ")
            .add_filter("GrandOrgue organ", &["organ", "orgue"])
            .pick_file()
        else {
            return;
        };
        // Decoded on the loader's thread (Pitea takes about 30 s): the host's window and the
        // audio thread go on, the old organ plays meanwhile, and the plug-in installs the set on
        // the main thread when the host calls back.
        let rate = self
            .engine
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .decode_rate();
        self.error = None;
        let cb = self.callback;
        self.loader
            .start(path, rate, crate::loader::Origin::Editor, move || {
                cb.request()
            });
    }
}

impl egui_baseview::App for EditorApp {
    fn build(
        &mut self,
        egui_ctx: egui::Context,
        frame: &mut egui_baseview::Frame,
    ) -> Result<(), baseview::HandlerError> {
        frame.set_clear_color(editor::BG.into());
        editor::fonts(&egui_ctx);
        editor::style(&egui_ctx);
        Ok(())
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut egui_baseview::Frame) {
        let view = self.view();
        let actions = editor::show(ui, &view, &mut self.ui_state);
        for a in actions {
            self.apply(a);
        }
        let ctx = ui.ctx();
        self.zoom
            .store(ctx.zoom_factor().to_bits(), Ordering::Relaxed);
        // Program Change, automation and the control port change the organ from elsewhere.
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

#[repr(C)]
#[derive(Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[link(name = "user32")]
extern "system" {
    fn GetDpiForSystem() -> u32;
    fn GetClientRect(hwnd: isize, rect: *mut Rect) -> i32;
}

/// The display scale (1.0 at 96 dpi). CLAP sizes on Windows are physical pixels, and the host
/// asks for the size before our window exists (and some hosts never call `set_scale`), so the
/// first size has to come from the system's DPI or the host frames a window too small for it.
fn system_scale() -> f64 {
    // SAFETY: no arguments, no preconditions; available since Windows 10 1607.
    let dpi = unsafe { GetDpiForSystem() };
    if dpi == 0 {
        1.0
    } else {
        f64::from(dpi) / 96.0
    }
}

fn editor_of<'a>(p: *const clap_plugin) -> Option<&'a crate::plugin::Plugin> {
    // SAFETY: `p` is a live plug-in from `Plugin::create`, per the CLAP contract.
    unsafe { this(p) }
}

unsafe extern "C" fn gui_is_api_supported(
    _p: *const clap_plugin,
    api: *const c_char,
    is_floating: bool,
) -> bool {
    // SAFETY: NUL-terminated API id from the host; null checked.
    !is_floating && !api.is_null() && unsafe { CStr::from_ptr(api) } == CLAP_WINDOW_API_WIN32
}

unsafe extern "C" fn gui_get_preferred_api(
    _p: *const clap_plugin,
    api: *mut *const c_char,
    is_floating: *mut bool,
) -> bool {
    if api.is_null() || is_floating.is_null() {
        return false;
    }
    // SAFETY: both out-pointers are non-null and writable per the CLAP contract.
    unsafe {
        *api = CLAP_WINDOW_API_WIN32.as_ptr();
        *is_floating = false;
    }
    true
}

unsafe extern "C" fn gui_create(p: *const clap_plugin, api: *const c_char, floating: bool) -> bool {
    // SAFETY: forwarded host arguments.
    if !unsafe { gui_is_api_supported(p, api, floating) } {
        return false;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let Some(pl) = editor_of(p) else {
            return false;
        };
        if pl.editor.borrow().is_some() {
            return true;
        }
        let (tx, rx) = rtrb::RingBuffer::<GuiMsg>::new(512);
        let slot = {
            let mut engine = pl.engine.lock().unwrap_or_else(PoisonError::into_inner);
            engine.gui_rx = Some(rx);
            engine.console_slot()
        };
        let zoom = f32::from_bits(pl.editor_zoom.load(Ordering::Relaxed)).clamp(0.6, 2.5);
        let app = EditorApp {
            slot,
            engine: Arc::clone(&pl.engine),
            params: Arc::clone(&pl.param_cache),
            zoom: Arc::clone(&pl.editor_zoom),
            tx,
            host: HostRef(pl.host),
            ui_state: EditorUi::default(),
            error: None,
            loader: pl.loader.clone(),
            callback: pl.host_callback(),
            cache: None,
        };
        let settings = EguiWindowSettings::new()
            .with_title("OrganCraft")
            .with_size(LogicalSize::new(BASE_SIZE.0, BASE_SIZE.1))
            .with_min_size(Some(LogicalSize::new(MIN_SIZE.0, MIN_SIZE.1)))
            .with_resizable(true)
            .with_zoom_factor(zoom)
            .wait_for_parent();
        let Ok(window) = EguiWindow::create(settings, app) else {
            return false;
        };
        *pl.editor.borrow_mut() = Some(Editor {
            window,
            scale: system_scale(),
        });
        true
    }))
    .unwrap_or(false)
}

unsafe extern "C" fn gui_destroy(p: *const clap_plugin) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Some(pl) = editor_of(p) else {
            return;
        };
        // Release the borrow before closing: the host may call back into the gui while the
        // window is torn down.
        let ed = pl.editor.borrow_mut().take();
        if let Some(ed) = ed {
            ed.window.close();
        }
        if let Ok(mut engine) = pl.engine.lock() {
            engine.gui_rx = None;
        }
    }));
}

unsafe extern "C" fn gui_set_scale(p: *const clap_plugin, scale: f64) -> bool {
    // The window follows the monitor's DPI itself; remember the host's scale for sizes asked
    // before the window exists.
    let Some(pl) = editor_of(p) else {
        return false;
    };
    if let Ok(mut ed) = pl.editor.try_borrow_mut() {
        if let Some(ed) = ed.as_mut() {
            if scale.is_finite() && scale > 0.0 {
                ed.scale = scale;
            }
        }
    }
    true
}

unsafe extern "C" fn gui_get_size(
    p: *const clap_plugin,
    width: *mut u32,
    height: *mut u32,
) -> bool {
    if width.is_null() || height.is_null() {
        return false;
    }
    let Some(pl) = editor_of(p) else {
        return false;
    };
    let Ok(ed) = pl.editor.try_borrow() else {
        return false;
    };
    let Some(ed) = ed.as_ref() else {
        return false;
    };
    let (w, h) = if ed.window.is_open() {
        let s = ed.window.size().physical;
        (s.width, s.height)
    } else {
        let zoom = f64::from(f32::from_bits(pl.editor_zoom.load(Ordering::Relaxed)));
        (
            (BASE_SIZE.0 * zoom * ed.scale).round() as u32,
            (BASE_SIZE.1 * zoom * ed.scale).round() as u32,
        )
    };
    // SAFETY: both out-pointers are non-null and writable.
    unsafe {
        *width = w;
        *height = h;
    }
    true
}

unsafe extern "C" fn gui_can_resize(_p: *const clap_plugin) -> bool {
    true
}

unsafe extern "C" fn gui_get_resize_hints(
    _p: *const clap_plugin,
    hints: *mut clap_gui_resize_hints,
) -> bool {
    // SAFETY: non-null out-pointer per the CLAP contract.
    let Some(h) = (unsafe { hints.as_mut() }) else {
        return false;
    };
    h.can_resize_horizontally = true;
    h.can_resize_vertically = true;
    h.preserve_aspect_ratio = false;
    h.aspect_ratio_width = 0;
    h.aspect_ratio_height = 0;
    true
}

unsafe extern "C" fn gui_adjust_size(
    p: *const clap_plugin,
    width: *mut u32,
    height: *mut u32,
) -> bool {
    if width.is_null() || height.is_null() {
        return false;
    }
    let scale = editor_of(p)
        .and_then(|pl| {
            pl.editor
                .try_borrow()
                .ok()
                .and_then(|e| e.as_ref().map(|e| e.scale))
        })
        .unwrap_or(1.0);
    // SAFETY: both pointers are non-null and point at host-owned u32s.
    unsafe {
        *width = (*width).max((MIN_SIZE.0 * scale) as u32);
        *height = (*height).max((MIN_SIZE.1 * scale) as u32);
    }
    true
}

unsafe extern "C" fn gui_set_size(p: *const clap_plugin, width: u32, height: u32) -> bool {
    let Some(pl) = editor_of(p) else {
        return false;
    };
    let Ok(ed) = pl.editor.try_borrow() else {
        return false;
    };
    ed.as_ref()
        .is_some_and(|ed| ed.window.resize(PhysicalSize::new(width, height)).is_ok())
}

unsafe extern "C" fn gui_set_parent(p: *const clap_plugin, window: *const clap_window) -> bool {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(pl) = editor_of(p) else {
            return false;
        };
        // SAFETY: non-null host window description per the CLAP contract.
        let Some(win) = (unsafe { window.as_ref() }) else {
            return false;
        };
        // SAFETY: the API is win32 (checked in `create`), so the union holds an HWND.
        let hwnd = unsafe { win.specific.win32 } as isize;
        let Some(nz) = NonZeroIsize::new(hwnd) else {
            return false;
        };
        let parent = HostParent(RawWindowHandle::Win32(Win32WindowHandle::new(nz)));
        let Ok(ed) = pl.editor.try_borrow() else {
            return false;
        };
        let Some(ed) = ed.as_ref() else {
            return false;
        };
        if ed.window.set_parent(&parent).is_err() {
            return false;
        }
        // Fill the frame the host made. A DPI-unaware host (REAPER by default) sizes its frame
        // in unscaled pixels while our window is DPI aware: without this the editor overflows
        // the frame and its right side and footer are cut off.
        let mut rect = Rect::default();
        // SAFETY: a valid HWND from the host and a writable RECT.
        if unsafe { GetClientRect(hwnd, &mut rect) } != 0 {
            let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
            if w > 0 && h > 0 {
                let _ = ed
                    .window
                    .resize(PhysicalSize::new(w.unsigned_abs(), h.unsigned_abs()));
            }
        }
        true
    }))
    .unwrap_or(false)
}

unsafe extern "C" fn gui_set_transient(_p: *const clap_plugin, _w: *const clap_window) -> bool {
    false
}

unsafe extern "C" fn gui_suggest_title(_p: *const clap_plugin, _title: *const c_char) {}

unsafe extern "C" fn gui_show(p: *const clap_plugin) -> bool {
    let Some(pl) = editor_of(p) else {
        return false;
    };
    let Ok(ed) = pl.editor.try_borrow() else {
        return false;
    };
    ed.as_ref().is_some_and(|ed| ed.window.show().is_ok())
}

unsafe extern "C" fn gui_hide(p: *const clap_plugin) -> bool {
    let Some(pl) = editor_of(p) else {
        return false;
    };
    let Ok(ed) = pl.editor.try_borrow() else {
        return false;
    };
    ed.as_ref().is_some_and(|ed| ed.window.hide().is_ok())
}
