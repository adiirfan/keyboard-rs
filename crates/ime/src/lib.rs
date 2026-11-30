//! Android JNI entry point and dedicated OpenGL ES 3.0 render thread for `keyboard-rs`.
//! Zero `INTERNET` permission — 100% local-only Dark Holo keyboard.
#![cfg(target_os = "android")]

mod draw_ime;

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use jni::objects::{Global, JByteArray, JClass, JObject, JString, JValue};
use jni::sys::{jfloat, jint, jobject};
use jni::{EnvUnowned, JavaVM, jni_sig, jni_str};
use kbd_core::clipboard::ClipboardStore;
use kbd_core::dict::LocalDict;
use kbd_core::emoji::RecentEmoji;
use kbd_core::layout::{KeyLayout, total_height_px};
use kbd_core::settings::Settings;
use kbd_core::state::{ImeCmd, KeyboardState, PointerEvent, SoundKind, TouchKind};
use kbd_draw::batch::Batch;
use kbd_platform::gl_surface::GlSurface;
use kbd_platform::holo;
use kbd_platform::render::{Renderer, RendererConfig};
use ndk_sys::ANativeWindow;

enum Msg {
    Init {
        data_dir: PathBuf,
        density: f32,
        service: Global<JObject<'static>>,
    },
    SurfaceReady {
        window: usize, // *mut ANativeWindow (already acquired via ANativeWindow_fromSurface)
        bottom_inset: f32,
    },
    SurfaceResized {
        bottom_inset: f32,
    },
    SurfaceDestroyed(Arc<(Mutex<bool>, Condvar)>),
    WindowHidden,
    StartInput {
        ime_action: i32,
        input_flags: u32,
        before_cursor: String,
    },
    Touch(PointerEvent),
    ClipboardChanged(String),
    ReloadSettings,
    ClearDict,
    ClearClips,
}

struct Engine {
    queue: Arc<(Mutex<VecDeque<Msg>>, Condvar)>,
}

static ENGINE: OnceLock<Engine> = OnceLock::new();

fn send(msg: Msg) {
    if let Some(eng) = ENGINE.get() {
        let (lock, cv) = &*eng.queue;
        lock.lock().unwrap().push_back(msg);
        cv.notify_one();
    }
}

fn ensure_engine(vm: JavaVM) {
    ENGINE.get_or_init(|| {
        let logger = android_logger::AndroidLogger::new(
            android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("keyboardrs"),
        );
        if log::set_logger(Box::leak(Box::new(logger))).is_ok() {
            log::set_max_level(log::LevelFilter::Info);
        }
        let queue = Arc::new((Mutex::new(VecDeque::<Msg>::new()), Condvar::new()));
        let q = queue.clone();
        let vm_bg = vm.clone();
        thread::Builder::new()
            .name("ime-gl".into())
            .spawn(move || gl_thread(vm_bg, q))
            .expect("ime-gl thread");
        Engine { queue }
    });
}

fn gl_thread(vm: JavaVM, queue: Arc<(Mutex<VecDeque<Msg>>, Condvar)>) {
    let mut data_dir = PathBuf::from("/data/local/tmp");
    let mut density = 3.0f32;
    let mut bottom_inset = 0.0f32;
    let mut service: Option<Global<JObject<'static>>> = None;

    let mut window: *mut ANativeWindow = std::ptr::null_mut();
    let mut gfx: Option<GlSurface> = None;
    let mut renderer: Option<Renderer> = None;
    let mut batch = Batch::new();
    let mut failed_emoji: HashSet<String> = HashSet::new();

    let mut state = KeyboardState::new(Settings::default(), LocalDict::default(), ClipboardStore::default(), RecentEmoji::default());
    let mut last_layout: Option<KeyLayout> = None;
    let mut dirty = false;

    loop {
        let can_render = !window.is_null() && gfx.as_ref().is_some_and(|g| g.has_surface());
        let msgs: Vec<Msg> = {
            let (lock, cv) = &*queue;
            let mut q = lock.lock().unwrap();
            if q.is_empty() && (!dirty || !can_render) {
                let wait = if can_render {
                    state.next_timer_ms(last_layout.as_ref(), Instant::now())
                } else {
                    None
                };
                q = match wait {
                    Some(ms) => cv.wait_timeout(q, Duration::from_millis(ms.max(8))).unwrap().0,
                    None => cv.wait(q).unwrap(),
                };
            }
            q.drain(..).collect()
        };

        let mut cmds = Vec::new();
        for msg in msgs {
            match msg {
                Msg::Init { data_dir: dir, density: d, service: svc } => {
                    data_dir = dir;
                    density = d.max(0.75);
                    service = Some(svc);
                    let settings = std::fs::read_to_string(data_dir.join("settings.txt"))
                        .map(|t| Settings::from_text(&t))
                        .unwrap_or_default();
                    let dict = std::fs::read_to_string(data_dir.join("words.txt"))
                        .map(|t| LocalDict::from_text(&t))
                        .unwrap_or_default();
                    let clips = std::fs::read_to_string(data_dir.join("clipboard.txt"))
                        .map(|t| ClipboardStore::from_text(&t))
                        .unwrap_or_default();
                    let emoji = std::fs::read_to_string(data_dir.join("recent_emoji.txt"))
                        .map(|t| RecentEmoji::from_text(&t))
                        .unwrap_or_default();
                    holo::set_accent(settings.accent.rgb());
                    state = KeyboardState::new(settings, dict, clips, emoji);
                    dirty = true;
                }
                Msg::SurfaceReady { window: ptr, bottom_inset: ins } => {
                    bottom_inset = ins.max(0.0);
                    let new_win = ptr as *mut ANativeWindow;
                    if !window.is_null() {
                        if let Some(g) = gfx.as_mut() {
                            g.suspend();
                        }
                        unsafe { ndk_sys::ANativeWindow_release(window) };
                    }
                    window = new_win;
                    if !window.is_null() {
                        let res = match gfx.as_mut() {
                            Some(g) => unsafe { g.resume(window) },
                            None => unsafe { GlSurface::new(window) }.map(|g| gfx = Some(g)),
                        };
                        if let Err(e) = res {
                            log::error!("IME GL init failed: {e}");
                        }
                        dirty = true;
                    }
                }
                Msg::SurfaceResized { bottom_inset: ins } => {
                    bottom_inset = ins.max(0.0);
                    if !window.is_null() {
                        if let Some(g) = gfx.as_mut() {
                            if !g.has_surface() {
                                let _ = unsafe { g.resume(window) };
                            }
                        }
                        dirty = true;
                    }
                }
                Msg::SurfaceDestroyed(ack) => {
                    if let Some(g) = gfx.as_mut() {
                        g.suspend();
                    }
                    if !window.is_null() {
                        unsafe { ndk_sys::ANativeWindow_release(window) };
                        window = std::ptr::null_mut();
                    }
                    state.on_window_hidden();
                    dirty = false;
                    let (lock, cv) = &*ack;
                    let mut done = lock.lock().unwrap();
                    *done = true;
                    cv.notify_all();
                }
                Msg::WindowHidden => {
                    if let Some(g) = gfx.as_mut() {
                        g.suspend();
                    }
                    state.on_window_hidden();
                    dirty = false;
                }
                Msg::StartInput { ime_action, input_flags, before_cursor } => {
                    let settings = std::fs::read_to_string(data_dir.join("settings.txt"))
                        .map(|t| Settings::from_text(&t))
                        .unwrap_or(state.settings);
                    state.settings = settings;
                    holo::set_accent(settings.accent.rgb());
                    state.on_start_input(ime_action, input_flags, &before_cursor);
                    dirty = true;
                }
                Msg::Touch(ev) => {
                    if let Some(lay) = &last_layout {
                        cmds.extend(state.pointer(lay, ev));
                        dirty = true;
                    }
                }
                Msg::ClipboardChanged(txt) => {
                    if state.on_clipboard_changed(&txt) {
                        let _ = std::fs::write(data_dir.join("clipboard.txt"), state.clips.to_text());
                        dirty = true;
                    }
                }
                Msg::ReloadSettings => {
                    if let Ok(t) = std::fs::read_to_string(data_dir.join("settings.txt")) {
                        state.settings = Settings::from_text(&t);
                        holo::set_accent(state.settings.accent.rgb());
                        dirty = true;
                    }
                }
                Msg::ClearDict => {
                    state.dict.clear();
                    state.refresh_suggestions();
                    let _ = std::fs::write(data_dir.join("words.txt"), "");
                    dirty = true;
                }
                Msg::ClearClips => {
                    state.clips.clear_all();
                    let _ = std::fs::write(data_dir.join("clipboard.txt"), "");
                    dirty = true;
                }
            }
        }

        if let Some(lay) = &last_layout {
            let (t_dirty, t_cmds) = state.tick(lay, Instant::now());
            dirty |= t_dirty;
            cmds.extend(t_cmds);
        }

        if !cmds.is_empty() {
            dispatch_cmds(&vm, service.as_ref(), &data_dir, &state, cmds);
        }

        if dirty
            && !window.is_null()
            && let Some(g) = gfx.as_mut()
        {
            if unsafe { g.outgrown(window) } {
                let _ = unsafe { g.resume(window) };
            }
            if g.has_surface() {
                let screen = g.size();
                if screen.0 > 0 && screen.1 > 0 {
                    let r = renderer.get_or_insert_with(|| {
                        let mut r = Renderer::new(g.gl(), RendererConfig::LAUNCHER);
                        r.set_glyph_budget(Duration::MAX);
                        r
                    });
                    r.reserve_icons(g.gl(), 96, draw_ime::EMOJI_PX);
                    r.begin_frame();
                    batch.clear();

                    let layout = KeyLayout::build(
                        screen.0 as f32,
                        screen.1 as f32,
                        density,
                        bottom_inset,
                        state.settings,
                        state.page,
                        state.shift,
                        state.enter,
                    );
                    draw_ime::draw_keyboard(g.gl(), r, &mut batch, &state, &layout, &mut failed_emoji, |em, px| {
                        rasterize_emoji_jni(&vm, service.as_ref(), em, px)
                    });
                    last_layout = Some(layout);

                    r.draw(g.gl(), &batch, screen);
                    if let Err(e) = g.swap() {
                        log::error!("IME swap failed: {e}, recreating EGL surface once");
                        if unsafe { g.resume(window) }.is_ok() {
                            r.draw(g.gl(), &batch, screen);
                            if let Err(e2) = g.swap() {
                                log::error!("IME swap retry failed: {e2}, suspending until next show");
                                g.suspend();
                            }
                        } else {
                            g.suspend();
                        }
                        dirty = false;
                    } else {
                        dirty = r.wants_redraw();
                    }
                } else {
                    dirty = false;
                }
            }
        }
    }
}

fn dispatch_cmds(
    vm: &JavaVM,
    service: Option<&Global<JObject<'static>>>,
    data_dir: &PathBuf,
    state: &KeyboardState,
    cmds: Vec<ImeCmd>,
) {
    let mut persist_dict = false;
    let mut persist_clips = false;
    let mut persist_emoji = false;

    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        for cmd in cmds {
            match cmd {
                ImeCmd::PersistDict => persist_dict = true,
                ImeCmd::PersistClips => persist_clips = true,
                ImeCmd::PersistEmoji => persist_emoji = true,
                other => {
                    let Some(svc) = service else { continue };
                    match other {
                        ImeCmd::Commit(txt) => {
                            let s = env.new_string(&txt)?;
                            let _ = env.call_method(svc, jni_str!("onCommitText"), jni_sig!("(Ljava/lang/String;)V"), &[JValue::Object(&s)]);
                        }
                        ImeCmd::DeleteChars(n) => {
                            let _ = env.call_method(svc, jni_str!("onDeleteChars"), jni_sig!("(I)V"), &[JValue::Int(n as i32)]);
                        }
                        ImeCmd::DeleteWord => {
                            let _ = env.call_method(svc, jni_str!("onDeleteWord"), jni_sig!("()V"), &[]);
                        }
                        ImeCmd::MoveCursor(delta) => {
                            let _ = env.call_method(svc, jni_str!("onMoveCursor"), jni_sig!("(I)V"), &[JValue::Int(delta)]);
                        }
                        ImeCmd::EnterAction => {
                            let _ = env.call_method(svc, jni_str!("onEnterAction"), jni_sig!("()V"), &[]);
                        }
                        ImeCmd::CopySelection => {
                            let _ = env.call_method(svc, jni_str!("onContextAction"), jni_sig!("(I)V"), &[JValue::Int(0)]);
                        }
                        ImeCmd::CutSelection => {
                            let _ = env.call_method(svc, jni_str!("onContextAction"), jni_sig!("(I)V"), &[JValue::Int(1)]);
                        }
                        ImeCmd::PasteClipboard => {
                            let _ = env.call_method(svc, jni_str!("onContextAction"), jni_sig!("(I)V"), &[JValue::Int(2)]);
                        }
                        ImeCmd::Vibrate => {
                            let _ = env.call_method(svc, jni_str!("onVibrate"), jni_sig!("()V"), &[]);
                        }
                        ImeCmd::PlaySound(kind) => {
                            let code = match kind {
                                SoundKind::Standard => 0,
                                SoundKind::Space => 1,
                                SoundKind::Delete => 2,
                                SoundKind::Return => 3,
                            };
                            let _ = env.call_method(svc, jni_str!("onKeySound"), jni_sig!("(I)V"), &[JValue::Int(code)]);
                        }
                        ImeCmd::OpenSettings => {
                            let _ = env.call_method(svc, jni_str!("onOpenSettings"), jni_sig!("()V"), &[]);
                        }
                        ImeCmd::PersistDict | ImeCmd::PersistClips | ImeCmd::PersistEmoji => {}
                    }
                }
            }
        }
        Ok(())
    });

    if persist_dict {
        let _ = std::fs::write(data_dir.join("words.txt"), state.dict.to_text());
    }
    if persist_clips {
        let _ = std::fs::write(data_dir.join("clipboard.txt"), state.clips.to_text());
    }
    if persist_emoji {
        let _ = std::fs::write(data_dir.join("recent_emoji.txt"), state.recent_emoji.to_text());
    }
}

fn rasterize_emoji_jni(
    vm: &JavaVM,
    service: Option<&Global<JObject<'static>>>,
    emoji: &str,
    size: u32,
) -> Option<Vec<u8>> {
    let svc = service?;
    vm.attach_current_thread(|env| -> jni::errors::Result<Option<Vec<u8>>> {
        let s = env.new_string(emoji)?;
        let obj = env
            .call_method(
                svc,
                jni_str!("rasterizeEmoji"),
                jni_sig!("(Ljava/lang/String;I)[B"),
                &[JValue::Object(&s), JValue::Int(size as i32)],
            )?
            .l()?;
        if obj.is_null() {
            return Ok(None);
        }
        let arr = env.cast_local::<JByteArray>(obj)?;
        Ok(Some(env.convert_byte_array(&arr)?))
    })
    .ok()
    .flatten()
}

// --- JNI Exports called from HoloImeService & SettingsActivity ---

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_keyboardrs_app_HoloImeService_nativeInit<'l>(
    mut unowned_env: EnvUnowned<'l>,
    _class: JClass<'l>,
    service: JObject<'l>,
    data_dir: JString<'l>,
    density: jfloat,
) {
    let outcome = unowned_env.with_env(|env| -> jni::errors::Result<()> {
        let vm = env.get_java_vm()?;
        ensure_engine(vm);
        let dir: String = data_dir.mutf8_chars(env)?.into();
        let global = env.new_global_ref(service)?;
        send(Msg::Init { data_dir: PathBuf::from(dir), density, service: global });
        Ok(())
    });
    outcome.resolve::<jni::errors::LogErrorAndDefault>();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_keyboardrs_app_HoloImeService_nativeComputeHeight<'l>(
    mut unowned_env: EnvUnowned<'l>,
    _class: JClass<'l>,
    data_dir: JString<'l>,
    density: jfloat,
    bottom_inset: jint,
) -> jint {
    let outcome = unowned_env.with_env(|env| -> jni::errors::Result<jint> {
        let dir: String = data_dir.mutf8_chars(env)?.into();
        let settings = std::fs::read_to_string(PathBuf::from(dir).join("settings.txt"))
            .map(|t| Settings::from_text(&t))
            .unwrap_or_default();
        Ok(total_height_px(density.max(0.75), settings, bottom_inset.max(0) as f32))
    });
    outcome.resolve::<jni::errors::LogErrorAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_keyboardrs_app_HoloImeService_nativeSurfaceReady<'l>(
    mut unowned_env: EnvUnowned<'l>,
    _class: JClass<'l>,
    surface: jobject,
    bottom_inset: jint,
) {
    let outcome = unowned_env.with_env(|env| -> jni::errors::Result<()> {
        if !surface.is_null() {
            let win = unsafe { ndk_sys::ANativeWindow_fromSurface(env.get_raw() as *mut _, surface as *mut _) };
            if !win.is_null() {
                send(Msg::SurfaceReady { window: win as usize, bottom_inset: bottom_inset.max(0) as f32 });
            }
        }
        Ok(())
    });
    outcome.resolve::<jni::errors::LogErrorAndDefault>();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_keyboardrs_app_HoloImeService_nativeSurfaceResized<'l>(
    _env: EnvUnowned<'l>,
    _class: JClass<'l>,
    bottom_inset: jint,
) {
    send(Msg::SurfaceResized { bottom_inset: bottom_inset.max(0) as f32 });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_keyboardrs_app_HoloImeService_nativeSurfaceDestroyed<'l>(
    _env: EnvUnowned<'l>,
    _class: JClass<'l>,
) {
    if ENGINE.get().is_none() {
        return;
    }
    let ack = Arc::new((Mutex::new(false), Condvar::new()));
    send(Msg::SurfaceDestroyed(ack.clone()));
    let (lock, cv) = &*ack;
    let guard = lock.lock().unwrap();
    if !*guard {
        let _ = cv.wait_timeout(guard, Duration::from_millis(250));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_keyboardrs_app_HoloImeService_nativeWindowHidden<'l>(
    _env: EnvUnowned<'l>,
    _class: JClass<'l>,
) {
    send(Msg::WindowHidden);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_keyboardrs_app_HoloImeService_nativeStartInput<'l>(
    mut unowned_env: EnvUnowned<'l>,
    _class: JClass<'l>,
    ime_action: jint,
    input_flags: jint,
    before_cursor: JString<'l>,
) {
    let outcome = unowned_env.with_env(|env| -> jni::errors::Result<()> {
        let before: String = before_cursor.mutf8_chars(env)?.into();
        send(Msg::StartInput { ime_action, input_flags: input_flags as u32, before_cursor: before });
        Ok(())
    });
    outcome.resolve::<jni::errors::LogErrorAndDefault>();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_keyboardrs_app_HoloImeService_nativeTouch<'l>(
    _env: EnvUnowned<'l>,
    _class: JClass<'l>,
    pointer_id: jint,
    kind: jint,
    x: jfloat,
    y: jfloat,
) {
    let tk = match kind {
        0 => TouchKind::Down,
        1 => TouchKind::Move,
        2 => TouchKind::Up,
        _ => TouchKind::Cancel,
    };
    send(Msg::Touch(PointerEvent { id: pointer_id, kind: tk, x, y, t: Instant::now() }));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_keyboardrs_app_HoloImeService_nativeClipboardChanged<'l>(
    mut unowned_env: EnvUnowned<'l>,
    _class: JClass<'l>,
    text: JString<'l>,
) {
    let outcome = unowned_env.with_env(|env| -> jni::errors::Result<()> {
        let txt: String = text.mutf8_chars(env)?.into();
        send(Msg::ClipboardChanged(txt));
        Ok(())
    });
    outcome.resolve::<jni::errors::LogErrorAndDefault>();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_keyboardrs_app_HoloImeService_nativeReloadSettings<'l>(
    _env: EnvUnowned<'l>,
    _class: JClass<'l>,
) {
    send(Msg::ReloadSettings);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_keyboardrs_app_HoloImeService_nativeClearDict<'l>(
    _env: EnvUnowned<'l>,
    _class: JClass<'l>,
) {
    send(Msg::ClearDict);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_keyboardrs_app_HoloImeService_nativeClearClips<'l>(
    _env: EnvUnowned<'l>,
    _class: JClass<'l>,
) {
    send(Msg::ClearClips);
}
