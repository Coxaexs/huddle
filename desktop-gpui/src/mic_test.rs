//! Settings -> Voice & Video -> Mic test (voice-input.tsx): hear the microphone straight back and
//! watch its level. An AVAudioEngine plays the input to an output; a tap on its input node meters it.
//! On macOS one engine has one device for both directions, so the chosen microphone is used and the
//! sound comes out of that device's speakers when it has any (a headset), else the system's output.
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
            if string_property(device, four(b"uid ")) == id_or_name || string_property(device, four(b"lnam")) == id_or_name {
                return Some(device);
            }
        }
    }
    None
}

pub struct MicTest {
    engine: id,
    level: Arc<AtomicU32>,
}

// Only touched from the UI thread.
unsafe impl Send for MicTest {}

impl MicTest {
    /// `input` and `output` are the chosen devices' (id, name), when one is chosen.
    pub fn start(input: Option<(String, String)>, output: Option<(String, String)>) -> Result<Self, String> {
        match crate::recorder::permission() {
            0 => {
                crate::recorder::ask_permission(|_| {});
                return Err("Allow the microphone in the prompt, then press Let's check again.".into());
            }
            3 => {}
            _ => return Err("Microphone access was blocked.".into()),
        }
        let level = Arc::new(AtomicU32::new((-80f32).to_bits()));
        // SAFETY: plain AVAudioEngine calls on objects made here; the engine is released in Drop.
        unsafe {
            let engine: id = msg_send![class!(AVAudioEngine), new];
            let input_node: id = msg_send![engine, inputNode];
            let mixer: id = msg_send![engine, mainMixerNode];
            // The chosen microphone; else, when only a speaker is chosen, that device.
            let device = input
                .and_then(|(id, name)| find_device(&id, true).or_else(|| find_device(&name, true)))
                .or_else(|| output.and_then(|(id, name)| find_device(&id, false).or_else(|| find_device(&name, false))));
            if let Some(device) = device {
                let unit: *mut c_void = msg_send![input_node, audioUnit];
                if !unit.is_null() {
                    // kAudioOutputUnitProperty_CurrentDevice, global scope, element 0.
                    let status = AudioUnitSetProperty(unit, 2000, 0, 0, &device as *const u32 as *const c_void, 4);
                    crate::trace(format!("mic test: device {device}, status {status}"));
                }
            }
            let format: id = msg_send![input_node, outputFormatForBus: 0usize];
            let _: () = msg_send![engine, connect: input_node to: mixer format: format];
            // The level: RMS of each buffer the input node hands over.
            let meter = level.clone();
            let tap = block::ConcreteBlock::new(move |buffer: id, _when: id| {
                let frames: u32 = msg_send![buffer, frameLength];
                let channels: *const *const f32 = msg_send![buffer, floatChannelData];
                if channels.is_null() || frames == 0 {
                    return;
                }
                let samples = std::slice::from_raw_parts(*channels, frames as usize);
                let rms = (samples.iter().map(|s| s * s).sum::<f32>() / frames as f32).sqrt();
                // The web's meter: dBFS from -80 up to 0 (voice-input.tsx meterPercent).
                let db = if rms > 0. { 20. * rms.log10() } else { -80. };
                meter.store(db.clamp(-80., 0.).to_bits(), Ordering::Relaxed);
            })
            .copy();
            let _: () = msg_send![input_node, installTapOnBus: 0usize bufferSize: 1024u32 format: format block: &*tap];
            std::mem::forget(tap);
            let mut error: id = nil;
            let started: bool = msg_send![engine, startAndReturnError: &mut error];
            if !started {
                let _: () = msg_send![input_node, removeTapOnBus: 0usize];
                let _: () = msg_send![engine, release];
                return Err("Couldn't start the microphone. Check that one is connected and on.".into());
            }
            Ok(Self { engine, level })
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
            let _: () = msg_send![input_node, removeTapOnBus: 0usize];
            let _: () = msg_send![self.engine, stop];
            let _: () = msg_send![self.engine, release];
        }
    }
}
