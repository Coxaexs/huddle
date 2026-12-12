//! Settings -> Voice & Video -> Mic test (voice-input.tsx): hear the microphone straight back and
//! watch its level. An AVAudioEngine plays the input to the default output; an AVAudioRecorder
//! (its file thrown away) meters it, as the voice-message recorder does.
#![allow(unexpected_cfgs)]

use cocoa::base::{id, nil};
use objc::{class, msg_send, sel, sel_impl};

use crate::recorder::Recorder;

pub struct MicTest {
    meter: Recorder,
    engine: id,
}

// Only touched from the UI thread.
unsafe impl Send for MicTest {}

impl MicTest {
    pub fn start() -> Result<Self, String> {
        match crate::recorder::permission() {
            0 => {
                crate::recorder::ask_permission(|_| {});
                return Err("Allow the microphone in the prompt, then press Let's check again.".into());
            }
            3 => {}
            _ => return Err("Microphone access was blocked.".into()),
        }
        let meter = Recorder::start()?;
        // SAFETY: plain AVAudioEngine calls on objects made here; the engine is released in Drop.
        unsafe {
            let engine: id = msg_send![class!(AVAudioEngine), new];
            let input: id = msg_send![engine, inputNode];
            let mixer: id = msg_send![engine, mainMixerNode];
            let format: id = msg_send![input, outputFormatForBus: 0usize];
            let _: () = msg_send![engine, connect: input to: mixer format: format];
            let mut error: id = nil;
            let started: bool = msg_send![engine, startAndReturnError: &mut error];
            if !started {
                let _: () = msg_send![engine, release];
                meter.cancel();
                return Err("Couldn't start the microphone. Check that one is connected and on.".into());
            }
            Ok(Self { meter, engine })
        }
    }

    /// The level now, 0 to 1.
    pub fn level(&mut self) -> f32 {
        let level = self.meter.sample();
        self.meter.levels.clear();
        level
    }
}

impl Drop for MicTest {
    fn drop(&mut self) {
        // SAFETY: balances `new` in start().
        unsafe {
            let _: () = msg_send![self.engine, stop];
            let _: () = msg_send![self.engine, release];
        }
        let path = self.meter.path.clone();
        let _ = std::fs::remove_file(path);
    }
}
