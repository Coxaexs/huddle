//! Sending your own camera and screen (use-voice.ts startCamera / startScreenShare), natively.
//!
//! The camera is AVFoundation (AVCaptureSession, BGRA frames); the screen is libwebrtc's own
//! ScreenCaptureKit capturer, which brings Apple's picker of screens, windows and apps. Both end up
//! in a `NativeVideoSource` that voice.rs publishes, and a small mirrored copy goes back to the
//! stage as your own tile. `HOFFLE_DEV_FAKE_CAM=1` swaps both for a moving test pattern, so tests
//! never look at a real camera or screen.
#![allow(unexpected_cfgs)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cocoa::base::{id, nil};
use cocoa::foundation::NSString;
use livekit::webrtc::native::yuv_helper;
use livekit::webrtc::prelude::I420Buffer;
use livekit::webrtc::video_frame::{VideoFrame, VideoRotation};
use livekit::webrtc::video_source::native::NativeVideoSource;
use livekit::webrtc::video_source::VideoResolution;
use objc::declare::ClassDecl;
use objc::runtime::{Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use tokio::sync::mpsc::UnboundedSender;

#[link(name = "AVFoundation", kind = "framework")]
#[link(name = "CoreMedia", kind = "framework")]
#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    static kCVPixelBufferPixelFormatTypeKey: id;
    fn CMSampleBufferGetImageBuffer(sbuf: *mut c_void) -> *mut c_void;
    fn CVPixelBufferLockBaseAddress(pb: *mut c_void, flags: u64) -> i32;
    fn CVPixelBufferUnlockBaseAddress(pb: *mut c_void, flags: u64) -> i32;
    fn CVPixelBufferGetBaseAddress(pb: *mut c_void) -> *const u8;
    fn CVPixelBufferGetBytesPerRow(pb: *mut c_void) -> usize;
    fn CVPixelBufferGetWidth(pb: *mut c_void) -> usize;
    fn CVPixelBufferGetHeight(pb: *mut c_void) -> usize;
    fn dispatch_queue_create(label: *const std::os::raw::c_char, attr: *const c_void) -> *mut c_void;
    fn dispatch_sync_f(queue: *mut c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
    fn dispatch_release(object: *mut c_void);
}

/// What a capture tells the task that publishes it.
pub enum Note {
    /// The first picture arrived (for a screen: after the picker was answered).
    Started,
    /// It stopped by itself: the picker was dismissed, the window closed, the camera was unplugged.
    Ended,
}

/// Where each picture goes: the encoder's source, and a small copy for your own tile.
pub struct Sink {
    source: NativeVideoSource,
    screen: bool,
    /// The camera is shown mirrored to its owner, as the web does.
    mirror: bool,
    fit: (u32, u32),
    gap: Duration,
    notes: UnboundedSender<Note>,
    preview: Box<dyn Fn(Option<Arc<gpui::RenderImage>>) + Send + Sync>,
    started: AtomicBool,
    clock: Instant,
    last: Mutex<(Option<Instant>, Option<Instant>)>,
    /// The camera's effects (blur, backdrops, looks), and the newest screen picture for the
    /// stream-preview thumbnail.
    fx: Mutex<crate::fx::Fx>,
    latest_screen: Mutex<Option<(Vec<u8>, u32, u32)>>,
    kept_ms: std::sync::atomic::AtomicU64,
}

impl Sink {
    pub fn new(
        screen: bool,
        fit: (u32, u32),
        fps: u32,
        notes: UnboundedSender<Note>,
        preview: Box<dyn Fn(Option<Arc<gpui::RenderImage>>) + Send + Sync>,
    ) -> Arc<Self> {
        let source = NativeVideoSource::new(VideoResolution { width: fit.0, height: fit.1 }, screen);
        Arc::new(Self {
            source,
            screen,
            mirror: !screen,
            fit,
            gap: Duration::from_micros(1_000_000 / fps.max(1) as u64),
            notes,
            preview,
            started: AtomicBool::new(false),
            clock: Instant::now(),
            last: Mutex::new((None, None)),
            fx: Mutex::new(crate::fx::Fx::new()),
            latest_screen: Mutex::new(None),
            kept_ms: std::sync::atomic::AtomicU64::new(0),
        })
    }

    pub fn source(&self) -> NativeVideoSource {
        self.source.clone()
    }

    /// One BGRA picture (libyuv's "ARGB"), `stride` bytes a row.
    pub fn push(&self, data: &[u8], stride: u32, w: u32, h: u32) {
        if w < 2 || h < 2 || data.len() < (stride * h) as usize {
            return;
        }
        let now = Instant::now();
        let (send, show) = {
            let mut last = self.last.lock().unwrap();
            let send = last.0.is_none_or(|at| now.duration_since(at) + Duration::from_millis(2) >= self.gap);
            let show = last.1.is_none_or(|at| now.duration_since(at) >= Duration::from_millis(83));
            if send {
                last.0 = Some(now);
            }
            if show {
                last.1 = Some(now);
            }
            (send, show)
        };
        if !self.started.swap(true, Ordering::Relaxed) {
            let _ = self.notes.send(Note::Started);
        }
        if !send && !show {
            return;
        }
        // The camera's effect is on the picture before it is shown and sent, as the web's canvas is.
        let cfg = crate::fx::config();
        let processed = if self.screen || cfg.mode == crate::fx::Mode::None { None } else { self.fx.lock().unwrap().process(&cfg, data, stride, w, h) };
        let (data, stride) = match &processed {
            Some(buf) => (buf.as_slice(), w * 4),
            None => (data, stride),
        };
        if self.screen && show {
            self.keep_screen(data, stride, w, h);
        }
        if send {
            let (w, h) = (w & !1, h & !1);
            let mut i420 = I420Buffer::new(w, h);
            {
                let (sy, su, sv) = i420.strides();
                let (dy, du, dv) = i420.data_mut();
                yuv_helper::argb_to_i420(data, stride, dy, sy, du, su, dv, sv, w as i32, h as i32);
            }
            // Fit inside the quality chosen, as getDisplayMedia's width/height max does.
            let scale = (self.fit.0 as f32 / w as f32).min(self.fit.1 as f32 / h as f32).min(1.);
            if scale < 1. {
                let (dw, dh) = (((w as f32 * scale) as i32 & !1).max(2), ((h as f32 * scale) as i32 & !1).max(2));
                i420 = i420.scale(dw, dh);
            }
            let mut frame = VideoFrame::new(VideoRotation::VideoRotation0, i420);
            frame.timestamp_us = self.clock.elapsed().as_micros() as i64;
            self.source.capture_frame(&frame);
        }
        if show {
            self.show(data, stride, w, h);
        }
    }

    /// Your own tile: at most 640 wide (960 for a screen), mirrored for the camera.
    fn show(&self, data: &[u8], stride: u32, w: u32, h: u32) {
        let cap = if self.screen { 960 } else { 640 };
        let dw = w.min(cap);
        let dh = (h as u64 * dw as u64 / w as u64).max(1) as u32;
        let mut bgra = vec![0u8; (dw * dh * 4) as usize];
        for y in 0..dh {
            let sy = (y as u64 * h as u64 / dh as u64) as usize;
            let row = &data[sy * stride as usize..];
            for x in 0..dw {
                let sx = (x as u64 * w as u64 / dw as u64) as usize;
                let at = if self.mirror { (w as usize - 1 - sx) * 4 } else { sx * 4 };
                let to = ((y * dw + x) * 4) as usize;
                bgra[to..to + 4].copy_from_slice(&row[at..at + 4]);
            }
        }
        let Some(image) = image::RgbaImage::from_raw(dw, dh, bgra) else { return };
        (self.preview)(Some(Arc::new(gpui::RenderImage::new(smallvec::smallvec![image::Frame::new(image)]))));
    }

    /// A small copy of the newest screen picture, for the stream-preview thumbnail.
    fn keep_screen(&self, data: &[u8], stride: u32, w: u32, h: u32) {
        // Once a second is plenty: the thumbnail goes out every two minutes.
        let now = self.clock.elapsed().as_millis() as u64 + 1;
        if now.saturating_sub(self.kept_ms.load(Ordering::Relaxed)) < 1000 && self.kept_ms.load(Ordering::Relaxed) != 0 {
            return;
        }
        self.kept_ms.store(now, Ordering::Relaxed);
        let (dw, dh) = (320u32, 180u32);
        let scale = (dw as f32 / w as f32).min(dh as f32 / h as f32);
        let (rw, rh) = (((w as f32 * scale) as u32).clamp(1, dw), ((h as f32 * scale) as u32).clamp(1, dh));
        let mut out = vec![0u8; (dw * dh * 3) as usize];
        let (ox, oy) = ((dw - rw) / 2, (dh - rh) / 2);
        for y in 0..rh {
            let sy = (y as u64 * h as u64 / rh as u64) as usize;
            for x in 0..rw {
                let sx = (x as u64 * w as u64 / rw as u64) as usize;
                let at = sy * stride as usize + sx * 4;
                let to = (((y + oy) * dw + x + ox) * 3) as usize;
                out[to] = data[at + 2];
                out[to + 1] = data[at + 1];
                out[to + 2] = data[at];
            }
        }
        *self.latest_screen.lock().unwrap() = Some((out, dw, dh));
    }

    /// captureVideoSnapshot: the screen on black, 320x180, as a JPEG (quality 70) data URL.
    pub fn snapshot(&self) -> Option<String> {
        use base64::Engine as _;
        let (rgb, w, h) = self.latest_screen.lock().unwrap().clone()?;
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 70).encode(&rgb, w, h, image::ExtendedColorType::Rgb8).ok()?;
        Some(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(jpeg)))
    }

    fn ended(&self) {
        let _ = self.notes.send(Note::Ended);
    }
}

/// A running capture; dropping it turns the camera or screen off.
pub struct Capture {
    stop: Arc<AtomicBool>,
    session: id,
    output: id,
    queue: *mut c_void,
    delegate: id,
    sink: *const Sink,
}

// The ObjC objects are only touched from drop, which runs wherever the owner is dropped.
unsafe impl Send for Capture {}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if self.session != nil {
            extern "C" fn nothing(_: *mut c_void) {}
            // SAFETY: stopping the session we started; the queue is drained before the sink
            // behind the delegate is freed, so no picture is still being delivered into it.
            unsafe {
                let _: () = msg_send![self.output, setSampleBufferDelegate: nil queue: nil];
                let _: () = msg_send![self.session, stopRunning];
                dispatch_sync_f(self.queue, std::ptr::null_mut(), nothing);
                let _: () = msg_send![self.delegate, release];
                let _: () = msg_send![self.output, release];
                let _: () = msg_send![self.session, release];
                dispatch_release(self.queue);
                drop(Arc::from_raw(self.sink));
            }
        }
    }
}

fn ns(text: &str) -> id {
    // SAFETY: an autoreleased NSString.
    unsafe { NSString::alloc(nil).init_str(text) }
}

fn text(string: id) -> String {
    if string == nil {
        return String::new();
    }
    // SAFETY: an NSString's UTF8String.
    unsafe {
        let cstr: *const std::os::raw::c_char = msg_send![string, UTF8String];
        if cstr.is_null() { String::new() } else { std::ffi::CStr::from_ptr(cstr).to_string_lossy().into_owned() }
    }
}

/// The cameras the Mac has: (unique id, name).
pub fn list_cameras() -> Vec<(String, String)> {
    objc::rc::autoreleasepool(|| {
        let mut out = Vec::new();
        // SAFETY: AVCaptureDevice's list of video devices (AVMediaTypeVideo is "vide").
        unsafe {
            let devices: id = msg_send![class!(AVCaptureDevice), devicesWithMediaType: ns("vide")];
            let count: usize = if devices == nil { 0 } else { msg_send![devices, count] };
            for i in 0..count {
                let device: id = msg_send![devices, objectAtIndex: i];
                let id_: id = msg_send![device, uniqueID];
                let name: id = msg_send![device, localizedName];
                out.push((text(id_), text(name)));
            }
        }
        out
    })
}

/// The camera's permission, asking macOS (its prompt) when it was never asked.
fn camera_allowed() -> Result<(), String> {
    // SAFETY: AVCaptureDevice's class methods; the block is copied and kept by AVFoundation.
    unsafe {
        let status: i64 = msg_send![class!(AVCaptureDevice), authorizationStatusForMediaType: ns("vide")];
        match status {
            3 => Ok(()),
            0 => {
                let (tx, rx) = std::sync::mpsc::channel();
                let block = block::ConcreteBlock::new(move |granted: bool| {
                    let _ = tx.send(granted);
                })
                .copy();
                let _: () = msg_send![class!(AVCaptureDevice), requestAccessForMediaType: ns("vide") completionHandler: &*block];
                match rx.recv_timeout(Duration::from_secs(120)) {
                    Ok(true) => Ok(()),
                    _ => Err("Camera access was blocked. Allow it in System Settings → Privacy & Security → Camera.".into()),
                }
            }
            _ => Err("Camera access was blocked. Allow it in System Settings → Privacy & Security → Camera.".into()),
        }
    }
}

extern "C" fn did_output(this: &Object, _: Sel, _output: id, sample: *mut c_void, _connection: id) {
    // SAFETY: the sample buffer's pixel buffer is locked for reading only while the copy is made;
    // the context is the Arc<Sink> kept alive until Capture::drop has drained the queue.
    unsafe {
        let ctx: *mut c_void = *this.get_ivar("ctx");
        if ctx.is_null() {
            return;
        }
        let sink = &*(ctx as *const Sink);
        let pixels = CMSampleBufferGetImageBuffer(sample);
        if pixels.is_null() || CVPixelBufferLockBaseAddress(pixels, 1) != 0 {
            return;
        }
        let (w, h) = (CVPixelBufferGetWidth(pixels), CVPixelBufferGetHeight(pixels));
        let stride = CVPixelBufferGetBytesPerRow(pixels);
        let base = CVPixelBufferGetBaseAddress(pixels);
        if !base.is_null() {
            sink.push(std::slice::from_raw_parts(base, stride * h), stride as u32, w as u32, h as u32);
        }
        CVPixelBufferUnlockBaseAddress(pixels, 1);
    }
}

fn delegate_class() -> &'static objc::runtime::Class {
    static CLASS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let ptr = *CLASS.get_or_init(|| {
        let mut decl = ClassDecl::new("HoffleCameraDelegate", class!(NSObject)).expect("camera delegate");
        decl.add_ivar::<*mut c_void>("ctx");
        // SAFETY: the signature of captureOutput:didOutputSampleBuffer:fromConnection:.
        unsafe {
            decl.add_method(
                sel!(captureOutput:didOutputSampleBuffer:fromConnection:),
                did_output as extern "C" fn(&Object, Sel, id, *mut c_void, id),
            );
        }
        decl.register() as *const _ as usize
    });
    // SAFETY: the class registered above lives for the whole run.
    unsafe { &*(ptr as *const objc::runtime::Class) }
}

/// Opens the camera (the saved one, else the system's) at up to 1280x720, 30 a second.
pub fn start_camera(device: Option<&str>, sink: Arc<Sink>) -> Result<Capture, String> {
    if std::env::var_os("HOFFLE_DEV_FAKE_CAM").is_some() {
        return Ok(fake(sink));
    }
    camera_allowed()?;
    objc::rc::autoreleasepool(|| {
        // SAFETY: plain AVFoundation calls on objects made here; they are retained and released in
        // Capture::drop.
        unsafe {
            let device_obj: id = match device.filter(|d| !d.is_empty()) {
                Some(unique) => {
                    let found: id = msg_send![class!(AVCaptureDevice), deviceWithUniqueID: ns(unique)];
                    if found != nil { found } else { msg_send![class!(AVCaptureDevice), defaultDeviceWithMediaType: ns("vide")] }
                }
                None => msg_send![class!(AVCaptureDevice), defaultDeviceWithMediaType: ns("vide")],
            };
            if device_obj == nil {
                return Err("Your camera could not start. Another app may be using it.".into());
            }
            let mut error: id = nil;
            let input: id = msg_send![class!(AVCaptureDeviceInput), deviceInputWithDevice: device_obj error: &mut error];
            if input == nil {
                return Err("Your camera could not start. Another app may be using it.".into());
            }
            let session: id = msg_send![class!(AVCaptureSession), new];
            let preset = ns("AVCaptureSessionPreset1280x720");
            let can: bool = msg_send![session, canSetSessionPreset: preset];
            if can {
                let _: () = msg_send![session, setSessionPreset: preset];
            }
            let output: id = msg_send![class!(AVCaptureVideoDataOutput), new];
            // kCVPixelFormatType_32BGRA
            let format: id = msg_send![class!(NSNumber), numberWithUnsignedInt: 0x4247_5241u32];
            let settings: id = msg_send![class!(NSDictionary), dictionaryWithObject: format forKey: kCVPixelBufferPixelFormatTypeKey];
            let _: () = msg_send![output, setVideoSettings: settings];
            let _: () = msg_send![output, setAlwaysDiscardsLateVideoFrames: true];
            let sink_ptr = Arc::into_raw(sink);
            let delegate: id = msg_send![delegate_class(), new];
            (*delegate).set_ivar("ctx", sink_ptr as *mut c_void);
            let queue = dispatch_queue_create(c"hoffle.camera".as_ptr(), std::ptr::null());
            let _: () = msg_send![output, setSampleBufferDelegate: delegate queue: queue];
            let can_in: bool = msg_send![session, canAddInput: input];
            let can_out: bool = msg_send![session, canAddOutput: output];
            if !can_in || !can_out {
                drop(Arc::from_raw(sink_ptr));
                return Err("Your camera could not start. Another app may be using it.".into());
            }
            let _: () = msg_send![session, addInput: input];
            let _: () = msg_send![session, addOutput: output];
            let _: () = msg_send![session, startRunning];
            Ok(Capture { stop: Arc::new(AtomicBool::new(false)), session, output, queue, delegate, sink: sink_ptr })
        }
    })
}

/// Shares a screen, window or app. `fps` paces the capturer; the picker is Apple's own.
pub fn start_screen(fps: u32, sink: Arc<Sink>) -> Result<Capture, String> {
    if std::env::var_os("HOFFLE_DEV_FAKE_CAM").is_some() {
        return Ok(fake(sink));
    }
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<bool>();
    let worker = sink.clone();
    std::thread::Builder::new()
        .name("hoffle-screen".into())
        .spawn(move || {
            use livekit::webrtc::desktop_capturer::*;
            let mut options = DesktopCapturerOptions::new(DesktopCaptureSourceType::Generic);
            options.set_include_cursor(true);
            let Some(mut capturer) = DesktopCapturer::new(options) else {
                let _ = ready_tx.send(false);
                return;
            };
            let _ = ready_tx.send(true);
            let fatal = worker.clone();
            capturer.start_capture(None, move |result| match result {
                Ok(frame) => {
                    let (w, h) = (frame.width().max(0) as u32, frame.height().max(0) as u32);
                    worker.push(frame.data(), frame.stride(), w, h);
                }
                Err(CaptureError::Permanent) => fatal.ended(),
                Err(CaptureError::Temporary) => {}
            });
            let gap = Duration::from_micros(1_000_000 / fps.max(1) as u64);
            while !flag.load(Ordering::Relaxed) {
                let began = Instant::now();
                capturer.capture_frame();
                if let Some(rest) = gap.checked_sub(began.elapsed()) {
                    std::thread::sleep(rest);
                }
            }
        })
        .map_err(|e| e.to_string())?;
    match ready_rx.recv_timeout(Duration::from_secs(5)) {
        Ok(true) => Ok(Capture { stop, session: nil, output: nil, queue: std::ptr::null_mut(), delegate: nil, sink: std::ptr::null() }),
        _ => {
            stop.store(true, Ordering::Relaxed);
            Err("Screen sharing could not start. Allow Hoffle under System Settings → Privacy & Security → Screen Recording.".into())
        }
    }
}

/// Development: a moving test pattern in place of the camera or screen (HOFFLE_DEV_FAKE_CAM=1).
fn fake(sink: Arc<Sink>) -> Capture {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let (w, h) = if sink.screen { (1280u32, 720u32) } else { (640, 360) };
    std::thread::Builder::new()
        .name("hoffle-fake-cam".into())
        .spawn(move || {
            let mut frame = vec![0u8; (w * h * 4) as usize];
            let mut tick = 0u32;
            let bars: [[u8; 3]; 7] = [[235, 235, 235], [235, 235, 16], [16, 235, 235], [16, 235, 16], [235, 16, 235], [235, 16, 16], [16, 16, 235]];
            let hue = if sink.screen { [40u8, 90, 200] } else { [220u8, 120, 60] };
            while !flag.load(Ordering::Relaxed) {
                for y in 0..h {
                    for x in 0..w {
                        let at = ((y * w + x) * 4) as usize;
                        let rgb = if y > h * 3 / 4 {
                            bars[(x * 7 / w) as usize]
                        } else {
                            [hue[0].wrapping_add((x / 8) as u8 / 2), hue[1], hue[2].wrapping_add((y / 8) as u8 / 2)]
                        };
                        frame[at] = rgb[2];
                        frame[at + 1] = rgb[1];
                        frame[at + 2] = rgb[0];
                        frame[at + 3] = 255;
                    }
                }
                // A white block sweeping across, so a still picture is told from a live one.
                let bx = (tick * 12) % (w - 80);
                for y in h / 4..h / 4 + 80 {
                    for x in bx..bx + 80 {
                        let at = ((y * w + x) * 4) as usize;
                        frame[at..at + 3].copy_from_slice(&[255, 255, 255]);
                    }
                }
                tick += 1;
                sink.push(&frame, w * 4, w, h);
                std::thread::sleep(Duration::from_millis(33));
            }
        })
        .ok();
    Capture { stop, session: nil, output: nil, queue: std::ptr::null_mut(), delegate: nil, sink: std::ptr::null() }
}

// ---- the sound of the screen share ---------------------------------------------------------------
//
// libwebrtc's ScreenCaptureKit capturer carries no audio, so the sound comes from a second
// SCStream (capturesAudio) on the main display. It leaves this app's own audio out
// (excludesCurrentProcessAudio), which is what keeps the room's voices from being shared back, the
// same job the web does with restrictOwnAudio and its echo canceller.

#[link(name = "ScreenCaptureKit", kind = "framework")]
unsafe extern "C" {}

#[repr(C)]
struct AudioBuffer {
    channels: u32,
    size: u32,
    data: *mut c_void,
}

#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(
        sbuf: *mut c_void,
        needed: *mut usize,
        list: *mut c_void,
        list_size: usize,
        block_alloc: *const c_void,
        memory_alloc: *const c_void,
        flags: u32,
        block_out: *mut *mut c_void,
    ) -> i32;
    fn CFRelease(object: *const c_void);
}

/// 48 kHz stereo, interleaved 16-bit: what `NativeAudioSource` is made for.
pub const SHARE_RATE: u32 = 48_000;

/// A running audio capture of the screen share; dropping it stops it.
pub struct AudioCapture {
    stop: Arc<AtomicBool>,
    stream: id,
    delegate: id,
    queue: *mut c_void,
    ctx: *mut UnboundedSender<Vec<i16>>,
}

unsafe impl Send for AudioCapture {}

impl Drop for AudioCapture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if self.stream == nil {
            return;
        }
        // SAFETY: stopping the stream started in start_share_audio; the queue is drained before the
        // sender behind the delegate is freed, so no buffer is still being delivered into it.
        unsafe {
            let (tx, rx) = std::sync::mpsc::channel::<()>();
            let block = block::ConcreteBlock::new(move |_error: id| {
                let _ = tx.send(());
            })
            .copy();
            let _: () = msg_send![self.stream, stopCaptureWithCompletionHandler: &*block];
            let _ = rx.recv_timeout(Duration::from_secs(2));
            extern "C" fn nothing(_: *mut c_void) {}
            dispatch_sync_f(self.queue, std::ptr::null_mut(), nothing);
            let _: () = msg_send![self.delegate, release];
            let _: () = msg_send![self.stream, release];
            dispatch_release(self.queue);
            drop(Box::from_raw(self.ctx));
        }
    }
}

extern "C" fn did_output_audio(this: &Object, _: Sel, _stream: id, sample: *mut c_void, kind: i64) {
    // kind 1 = SCStreamOutputTypeAudio
    if kind != 1 {
        return;
    }
    // SAFETY: the sample is only read inside this call; the context is the boxed sender kept alive
    // until AudioCapture::drop has drained the queue.
    unsafe {
        let ctx: *mut c_void = *this.get_ivar("ctx");
        if ctx.is_null() {
            return;
        }
        let tx = &*(ctx as *const UnboundedSender<Vec<i16>>);
        let mut needed = 0usize;
        CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(sample, &mut needed, std::ptr::null_mut(), 0, std::ptr::null(), std::ptr::null(), 0, std::ptr::null_mut());
        if needed == 0 {
            return;
        }
        // 16-byte aligned storage for the list.
        let mut storage = vec![0u128; needed.div_ceil(16)];
        let list = storage.as_mut_ptr() as *mut c_void;
        let mut block: *mut c_void = std::ptr::null_mut();
        if CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(sample, std::ptr::null_mut(), list, needed, std::ptr::null(), std::ptr::null(), 1, &mut block) != 0 {
            return;
        }
        let count = *(list as *const u32) as usize;
        let buffers = std::slice::from_raw_parts((list as *const u8).add(8) as *const AudioBuffer, count);
        let floats = |b: &AudioBuffer| std::slice::from_raw_parts(b.data as *const f32, b.size as usize / 4);
        let to_i16 = |v: f32| (v.clamp(-1., 1.) * 32767.) as i16;
        let mut out: Vec<i16> = Vec::new();
        if count >= 2 && buffers[0].channels == 1 {
            // Planar: one buffer per channel.
            let (l, r) = (floats(&buffers[0]), floats(&buffers[1]));
            out.reserve(l.len() * 2);
            for i in 0..l.len().min(r.len()) {
                out.push(to_i16(l[i]));
                out.push(to_i16(r[i]));
            }
        } else if count == 1 {
            let data = floats(&buffers[0]);
            if buffers[0].channels == 2 {
                out.extend(data.iter().map(|v| to_i16(*v)));
            } else {
                for v in data {
                    out.push(to_i16(*v));
                    out.push(to_i16(*v));
                }
            }
        }
        if !block.is_null() {
            CFRelease(block);
        }
        if !out.is_empty() {
            let _ = tx.send(out);
        }
    }
}

fn audio_delegate_class() -> &'static objc::runtime::Class {
    static CLASS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let ptr = *CLASS.get_or_init(|| {
        let mut decl = ClassDecl::new("HoffleShareAudioDelegate", class!(NSObject)).expect("audio delegate");
        decl.add_ivar::<*mut c_void>("ctx");
        if let Some(protocol) = objc::runtime::Protocol::get("SCStreamOutput") {
            decl.add_protocol(protocol);
        }
        // SAFETY: the signature of stream:didOutputSampleBuffer:ofType:.
        unsafe {
            decl.add_method(sel!(stream:didOutputSampleBuffer:ofType:), did_output_audio as extern "C" fn(&Object, Sel, id, *mut c_void, i64));
        }
        decl.register() as *const _ as usize
    });
    // SAFETY: the class registered above lives for the whole run.
    unsafe { &*(ptr as *const objc::runtime::Class) }
}

/// Captures what the Mac plays (not this app's own sound) and sends it as 48 kHz stereo i16.
/// `HOFFLE_DEV_FAKE_CAM=1`: a quiet 440 Hz tone instead.
pub fn start_share_audio(tx: UnboundedSender<Vec<i16>>) -> Result<AudioCapture, String> {
    if std::env::var_os("HOFFLE_DEV_FAKE_CAM").is_some() {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        std::thread::Builder::new()
            .name("hoffle-fake-audio".into())
            .spawn(move || {
                let mut n = 0u64;
                while !flag.load(Ordering::Relaxed) {
                    let mut chunk = Vec::with_capacity(960);
                    for _ in 0..480 {
                        let v = ((n as f32 * 440. * std::f32::consts::TAU / SHARE_RATE as f32).sin() * 3000.) as i16;
                        chunk.push(v);
                        chunk.push(v);
                        n += 1;
                    }
                    if tx.send(chunk).is_err() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            })
            .ok();
        return Ok(AudioCapture { stop, stream: nil, delegate: nil, queue: std::ptr::null_mut(), ctx: std::ptr::null_mut() });
    }
    objc::rc::autoreleasepool(|| {
        // SAFETY: ScreenCaptureKit calls on objects made here and released in AudioCapture::drop;
        // the completion blocks are copied and kept by the framework until they run.
        unsafe {
            // The main display, asked for (this is where macOS asks for Screen Recording).
            let (tx_c, rx_c) = std::sync::mpsc::channel::<usize>();
            let block = block::ConcreteBlock::new(move |content: id, _error: id| {
                let mut display: id = nil;
                if content != nil {
                    let displays: id = msg_send![content, displays];
                    if displays != nil {
                        let n: usize = msg_send![displays, count];
                        if n > 0 {
                            display = msg_send![displays, objectAtIndex: 0usize];
                            let _: id = msg_send![display, retain];
                        }
                    }
                }
                let _ = tx_c.send(display as usize);
            })
            .copy();
            let _: () = msg_send![class!(SCShareableContent), getShareableContentWithCompletionHandler: &*block];
            let display = rx_c.recv_timeout(Duration::from_secs(10)).unwrap_or(0) as id;
            if display == nil {
                return Err("The sound could not be shared. Allow Hoffle under System Settings → Privacy & Security → Screen Recording.".into());
            }
            let empty: id = msg_send![class!(NSArray), array];
            let filter: id = msg_send![class!(SCContentFilter), alloc];
            let filter: id = msg_send![filter, initWithDisplay: display excludingWindows: empty];
            let config: id = msg_send![class!(SCStreamConfiguration), new];
            let _: () = msg_send![config, setCapturesAudio: true];
            let _: () = msg_send![config, setExcludesCurrentProcessAudio: true];
            let _: () = msg_send![config, setSampleRate: SHARE_RATE as i64];
            let _: () = msg_send![config, setChannelCount: 2i64];
            // The picture side of this stream is not used: the smallest, slowest one there is.
            let _: () = msg_send![config, setWidth: 2usize];
            let _: () = msg_send![config, setHeight: 2usize];
            let stream: id = msg_send![class!(SCStream), alloc];
            let stream: id = msg_send![stream, initWithFilter: filter configuration: config delegate: nil];
            let ctx = Box::into_raw(Box::new(tx));
            let delegate: id = msg_send![audio_delegate_class(), new];
            (*delegate).set_ivar("ctx", ctx as *mut c_void);
            let queue = dispatch_queue_create(c"hoffle.shareaudio".as_ptr(), std::ptr::null());
            let mut error: id = nil;
            // SCStreamOutputTypeAudio = 1
            let added: bool = msg_send![stream, addStreamOutput: delegate type: 1i64 sampleHandlerQueue: queue error: &mut error];
            if !added {
                drop(Box::from_raw(ctx));
                return Err("The sound could not be shared.".into());
            }
            let (tx_s, rx_s) = std::sync::mpsc::channel::<bool>();
            let started = block::ConcreteBlock::new(move |error: id| {
                let _ = tx_s.send(error == nil);
            })
            .copy();
            let _: () = msg_send![stream, startCaptureWithCompletionHandler: &*started];
            if !rx_s.recv_timeout(Duration::from_secs(10)).unwrap_or(false) {
                drop(Box::from_raw(ctx));
                return Err("The sound could not be shared. Allow Hoffle under System Settings → Privacy & Security → Screen Recording.".into());
            }
            Ok(AudioCapture { stop: Arc::new(AtomicBool::new(false)), stream, delegate, queue, ctx })
        }
    })
}
