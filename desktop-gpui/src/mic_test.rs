//! Settings -> Voice & Video -> Mic test (voice-input.tsx): hear the microphone straight back and
//! watch its level. An AVAudioEngine plays the input to an output; a tap on its input node meters it.
//! On macOS one engine drives one device for both directions, so a second engine plays the sound on
//! the system output (or the chosen speaker) while the first listens on the chosen microphone.
#![allow(unexpected_cfgs)]

use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use cocoa::base::{id, nil};
use objc::{class, msg_send, sel, sel_impl};

#[repr(C)]
struct Address {
    selector: u32,
    scope: u32,
    element: u32,
}

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyDataSize(object: u32, address: *const Address, qualifier_size: u32, qualifier: *const c_void, size: *mut u32) -> i32;
    fn AudioObjectGetPropertyData(object: u32, address: *const Address, qualifier_size: u32, qualifier: *const c_void, size: *mut u32, data: *mut c_void) -> i32;
}

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioUnitSetProperty(unit: *mut c_void, property: u32, scope: u32, element: u32, data: *const c_void, size: u32) -> i32;
}

const fn four(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

fn cf_string(value: id) -> String {
    if value == nil {
        return String::new();
    }
    // SAFETY: a CFString is an NSString; UTF8String is valid while the string lives.
    unsafe {
        let cstr: *const std::os::raw::c_char = msg_send![value, UTF8String];
        if cstr.is_null() { String::new() } else { std::ffi::CStr::from_ptr(cstr).to_string_lossy().into_owned() }
    }
}

fn string_property(device: u32, selector: u32) -> String {
    let address = Address { selector, scope: four(b"glob"), element: 0 };
    let mut value: id = nil;
    let mut size = std::mem::size_of::<id>() as u32;
    // SAFETY: the property is a retained CFStringRef written into `value`.
    unsafe {
        if AudioObjectGetPropertyData(device, &address, 0, std::ptr::null(), &mut size, &mut value as *mut id as *mut c_void) != 0 {
            return String::new();
        }
        let text = cf_string(value);
        let _: () = msg_send![value, release];
        text
    }
}

/// The CoreAudio device with this uid or name that has sound going in (`input`) or out.
pub fn find_device(id_or_name: &str, input: bool) -> Option<u32> {
    let list = Address { selector: four(b"dev#"), scope: four(b"glob"), element: 0 };
    let mut size = 0u32;
    // SAFETY: standard CoreAudio property reads into buffers sized by the system.
    unsafe {
        if AudioObjectGetPropertyDataSize(1, &list, 0, std::ptr::null(), &mut size) != 0 {
            return None;
        }
        let mut devices = vec![0u32; size as usize / 4];
        if AudioObjectGetPropertyData(1, &list, 0, std::ptr::null(), &mut size, devices.as_mut_ptr() as *mut c_void) != 0 {
            return None;
        }
        for device in devices {
            let streams = Address { selector: four(b"stm#"), scope: four(if input { b"inpt" } else { b"outp" }), element: 0 };
            let mut stream_size = 0u32;
            if AudioObjectGetPropertyDataSize(device, &streams, 0, std::ptr::null(), &mut stream_size) != 0 || stream_size == 0 {
                continue;
            }
            // audio.json keeps libwebrtc's id for macOS, the numeric AudioObjectID ("117").
            if id_or_name.parse::<u32>().ok() == Some(device) || string_property(device, four(b"uid ")) == id_or_name || string_property(device, four(b"lnam")) == id_or_name {
                return Some(device);
            }
        }
    }
    None
}

pub struct MicTest {
    engine: id,
    out_engine: id,
    player: id,
    format: id,
    level: Arc<AtomicU32>,
    /// What the tap hears, mono, while `recording` is set (record-a-sample, measuring the voice).
    rec: Arc<std::sync::Mutex<Vec<f32>>>,
    recording: Arc<std::sync::atomic::AtomicBool>,
    pub rate: u32,
}

// Only touched from the UI thread.
unsafe impl Send for MicTest {}

impl MicTest {
    /// `input` and `output` are the chosen devices' (id, name), when one is chosen.
    pub fn start(input: Option<(String, String)>, output: Option<(String, String)>) -> Result<Self, String> {
        Self::open(input, output, true)
    }

    /// Listens on the chosen microphone with nothing played back, for recording a sample or measuring a voice.
    pub fn listen(input: Option<(String, String)>) -> Result<Self, String> {
        Self::open(input, None, false)
    }

    /// Starts keeping what the microphone hears, from now.
    pub fn start_recording(&self) {
        self.rec.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.recording.store(true, Ordering::Relaxed);
    }

    /// How many seconds have been kept so far.
    pub fn recorded_seconds(&self) -> f32 {
        self.rec.lock().map(|r| r.len() as f32 / self.rate.max(1) as f32).unwrap_or(0.)
    }

    /// Stops keeping and hands over what was heard, with its sample rate.
    pub fn finish_recording(&self) -> (Vec<f32>, u32) {
        self.recording.store(false, Ordering::Relaxed);
        (std::mem::take(&mut *self.rec.lock().unwrap_or_else(|e| e.into_inner())), self.rate)
    }

    fn open(input: Option<(String, String)>, output: Option<(String, String)>, play: bool) -> Result<Self, String> {
        match crate::recorder::permission() {
            0 => {
                crate::recorder::ask_permission(|_| {});
                return Err("Allow the microphone in the prompt, then press Let's check again.".into());
            }
            3 => {}
            _ => return Err("Microphone access was blocked.".into()),
        }
        let level = Arc::new(AtomicU32::new((-80f32).to_bits()));
        // On macOS one AVAudioEngine drives a single device for both directions, so a microphone
        // with no speaker side (the MacBook's own) can't start an engine that also plays. Two
        // engines instead: one listens on the chosen microphone and meters it, the other plays
        // what it hears on the system output. Every AVAudioEngine call that can raise an
        // Objective-C exception (format clashes, e.g. AirPods dropping into 24 kHz call mode) is
        // caught, since an exception crossing Rust would abort the whole app.
        // SAFETY: plain AVAudioEngine calls on objects made here; both engines are released in Drop.
        unsafe {
            let failed = |engines: &[id]| {
                for e in engines {
                    let _: () = msg_send![*e, stop];
                    let _: () = msg_send![*e, release];
                }
            };
            let in_engine: id = msg_send![class!(AVAudioEngine), new];
            let input_node: id = msg_send![in_engine, inputNode];
            let device = input
                .and_then(|(id, name)| find_device(&id, true).or_else(|| find_device(&name, true)));
            if let Some(device) = device {
                let unit: *mut c_void = msg_send![input_node, audioUnit];
                if !unit.is_null() {
                    // kAudioOutputUnitProperty_CurrentDevice, global scope, element 0.
                    let status = AudioUnitSetProperty(unit, 2000, 0, 0, &device as *const u32 as *const c_void, 4);
                    crate::trace(format!("mic test: device {device}, status {status}"));
                }
            }
            let format: id = match objc_exception::r#try(|| {
                let f: id = msg_send![input_node, outputFormatForBus: 0usize];
                f
            }) {
                Ok(f) if f != nil => f,
                _ => {
                    failed(&[in_engine]);
                    return Err("Couldn't open this microphone. Pick another one, or try again.".into());
                }
            };
            let rate: f64 = msg_send![format, sampleRate];
            let channels: u32 = msg_send![format, channelCount];
            if rate <= 0. || channels == 0 {
                failed(&[in_engine]);
                return Err("Couldn't open this microphone. Pick another one, or try again.".into());
            }
            let _: id = msg_send![format, retain];

            // The playback engine on the system output (or the chosen speaker when it is one).
            let out_engine: id = msg_send![class!(AVAudioEngine), new];
            let player: id = msg_send![class!(AVAudioPlayerNode), new];
            if let Some(device) = output.and_then(|(id, name)| find_device(&id, false).or_else(|| find_device(&name, false))) {
                let out_node: id = msg_send![out_engine, outputNode];
                let unit: *mut c_void = msg_send![out_node, audioUnit];
                if !unit.is_null() {
                    let _ = AudioUnitSetProperty(unit, 2000, 0, 0, &device as *const u32 as *const c_void, 4);
                }
            }
            let playing = play && objc_exception::r#try(|| {
                let mixer: id = msg_send![out_engine, mainMixerNode];
                let _: () = msg_send![out_engine, attachNode: player];
                let _: () = msg_send![out_engine, connect: player to: mixer format: format];
                let mut error: id = nil;
                let ok: bool = msg_send![out_engine, startAndReturnError: &mut error];
                if ok {
                    let _: () = msg_send![player, play];
                }
                ok
            })
            .unwrap_or(false);
            crate::trace(format!("mic test: {rate} Hz x{channels}, playback {playing}"));
            let rec = Arc::new(std::sync::Mutex::new(Vec::<f32>::new()));
            let recording = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let (rec_tap, recording_tap) = (rec.clone(), recording.clone());

            // The level, and a copy of each buffer for the player.
            let meter = level.clone();
            let player_for_tap = if playing { player as usize } else { 0 };
            let format_for_tap = format as usize;
            let tap = block::ConcreteBlock::new(move |buffer: id, _when: id| {
                let frames: u32 = msg_send![buffer, frameLength];
                let data: *const *const f32 = msg_send![buffer, floatChannelData];
                if data.is_null() || frames == 0 {
                    return;
                }
                let samples = std::slice::from_raw_parts(*data, frames as usize);
                let rms = (samples.iter().map(|s| s * s).sum::<f32>() / frames as f32).sqrt();
                // The web's meter: dBFS from -80 up to 0 (voice-input.tsx meterPercent).
                let db = if rms > 0. { 20. * rms.log10() } else { -80. };
                meter.store(db.clamp(-80., 0.).to_bits(), Ordering::Relaxed);
                if recording_tap.load(Ordering::Relaxed) {
                    if let Ok(mut r) = rec_tap.try_lock() {
                        r.extend_from_slice(samples);
                    }
                }
                if player_for_tap == 0 {
                    return;
                }
                // Only buffers in the format the player was wired for (the device can change).
                let buffer_format: id = msg_send![buffer, format];
                let same: bool = msg_send![buffer_format, isEqual: format_for_tap as id];
                if !same {
                    return;
                }
                let copy: id = msg_send![class!(AVAudioPCMBuffer), alloc];
                let copy: id = msg_send![copy, initWithPCMFormat: format_for_tap as id frameCapacity: frames];
                if copy == nil {
                    return;
                }
                let _: () = msg_send![copy, setFrameLength: frames];
                let target: *const *mut f32 = msg_send![copy, floatChannelData];
                if !target.is_null() {
                    for c in 0..channels as usize {
                        std::ptr::copy_nonoverlapping(*data.add(c), *target.add(c), frames as usize);
                    }
                    let _ = objc_exception::r#try(|| {
                        let _: () = msg_send![player_for_tap as id, scheduleBuffer: copy completionHandler: nil];
                    });
                }
                let _: () = msg_send![copy, release];
            })
            .copy();
            let mut error: id = nil;
            let started = objc_exception::r#try(|| {
                let _: () = msg_send![input_node, installTapOnBus: 0usize bufferSize: 1024u32 format: format block: &*tap];
                let ok: bool = msg_send![in_engine, startAndReturnError: &mut error];
                ok
            })
            .unwrap_or(false);
            std::mem::forget(tap);
            if !started {
                let _ = objc_exception::r#try(|| {
                    let _: () = msg_send![input_node, removeTapOnBus: 0usize];
                });
                let _: () = msg_send![player, release];
                failed(&[in_engine, out_engine]);
                return Err("Couldn't start the microphone. Check that one is connected and on.".into());
            }
            Ok(Self { engine: in_engine, out_engine, player, format, level, rec, recording, rate: rate as u32 })
        }
    }

    /// The input level now in dBFS (-80 to 0).
    pub fn db(&mut self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }
}

impl Drop for MicTest {
    fn drop(&mut self) {
        // SAFETY: balances `new` in start().
        unsafe {
            let input_node: id = msg_send![self.engine, inputNode];
            let _ = objc_exception::r#try(|| {
                let _: () = msg_send![input_node, removeTapOnBus: 0usize];
            });
            let _: () = msg_send![self.engine, stop];
            let _: () = msg_send![self.engine, release];
            let _: () = msg_send![self.player, stop];
            let _: () = msg_send![self.out_engine, stop];
            let _: () = msg_send![self.player, release];
            let _: () = msg_send![self.out_engine, release];
            let _: () = msg_send![self.format, release];
        }
    }
}

/// Every CoreAudio device: (id, uid, name, nominal rate, has input, has output), for logs.
pub fn describe_devices() -> Vec<(u32, String, String, f64, bool, bool)> {
    let list = Address { selector: four(b"dev#"), scope: four(b"glob"), element: 0 };
    let mut size = 0u32;
    let mut out = Vec::new();
    // SAFETY: standard CoreAudio property reads.
    unsafe {
        if AudioObjectGetPropertyDataSize(1, &list, 0, std::ptr::null(), &mut size) != 0 {
            return out;
        }
        let mut devices = vec![0u32; size as usize / 4];
        if AudioObjectGetPropertyData(1, &list, 0, std::ptr::null(), &mut size, devices.as_mut_ptr() as *mut c_void) != 0 {
            return out;
        }
        for d in devices {
            let has = |scope: &[u8; 4]| {
                let a = Address { selector: four(b"stm#"), scope: four(scope), element: 0 };
                let mut s = 0u32;
                AudioObjectGetPropertyDataSize(d, &a, 0, std::ptr::null(), &mut s) == 0 && s > 0
            };
            let rate_addr = Address { selector: four(b"nsrt"), scope: four(b"glob"), element: 0 };
            let mut rate = 0f64;
            let mut rs = 8u32;
            AudioObjectGetPropertyData(d, &rate_addr, 0, std::ptr::null(), &mut rs, &mut rate as *mut f64 as *mut c_void);
            out.push((d, string_property(d, four(b"uid ")), string_property(d, four(b"lnam")), rate, has(b"inpt"), has(b"outp")));
        }
        for (what, sel) in [("default input", four(b"dIn ")), ("default output", four(b"dOut"))] {
            let a = Address { selector: sel, scope: four(b"glob"), element: 0 };
            let mut id = 0u32;
            let mut s = 4u32;
            AudioObjectGetPropertyData(1, &a, 0, std::ptr::null(), &mut s, &mut id as *mut u32 as *mut c_void);
            eprintln!("coreaudio {what}: {id}");
        }
    }
    out
}

/// A CoreAudio device's nominal sample rate (0 when unknown). Bluetooth headsets drop to 16 or 24 kHz
/// once their microphone opens (the hands-free profile) and come back to 48 kHz after.
pub fn nominal_rate(device: u32) -> f64 {
    let a = Address { selector: four(b"nsrt"), scope: four(b"glob"), element: 0 };
    let mut rate = 0f64;
    let mut size = 8u32;
    // SAFETY: a plain property read into an f64.
    unsafe {
        AudioObjectGetPropertyData(device, &a, 0, std::ptr::null(), &mut size, &mut rate as *mut f64 as *mut c_void);
    }
    rate
}

/// The system's default input or output device.
pub fn default_device(input: bool) -> Option<u32> {
    let a = Address { selector: four(if input { b"dIn " } else { b"dOut" }), scope: four(b"glob"), element: 0 };
    let mut id = 0u32;
    let mut size = 4u32;
    // SAFETY: a plain property read into a u32.
    let status = unsafe { AudioObjectGetPropertyData(1, &a, 0, std::ptr::null(), &mut size, &mut id as *mut u32 as *mut c_void) };
    (status == 0 && id != 0).then_some(id)
}

/// The sample rates of the devices the call is really using: the chosen (else default) microphone
/// and speaker. A change means a Bluetooth headset switched profile.
pub fn call_rates(input: Option<&str>, output: Option<&str>) -> (u32, u32) {
    let pick = |chosen: Option<&str>, is_input: bool| {
        chosen.filter(|c| !c.is_empty()).and_then(|c| find_device(c, is_input)).or_else(|| default_device(is_input)).map(|d| nominal_rate(d) as u32).unwrap_or(0)
    };
    (pick(input, true), pick(output, false))
}
