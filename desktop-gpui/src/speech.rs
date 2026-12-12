//! "Caption my voice": the web hands the browser's speech recognizer (Chrome's Web Speech API) your
//! microphone and shares what it hears; here it is macOS's SFSpeechRecognizer fed by an
//! AVAudioEngine tap on the microphone. Like the browser's, a recognition run ends after silence or
//! about a minute, so it is picked back up a moment later until `stop`.
#![allow(unexpected_cfgs)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use cocoa::base::{id, nil};
use cocoa::foundation::NSString;
use objc::{class, msg_send, sel, sel_impl};

#[link(name = "Speech", kind = "framework")]
unsafe extern "C" {}
#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {}

/// What the recognizer reports back (on its own threads).
pub enum Event {
    /// The words so far, and whether the sentence is finished.
    Text(String, bool),
    /// Recognition cannot go on (`not-allowed` or `language-not-supported` on the web).
    Fatal(Failure),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    NotAllowed,
    LanguageNotSupported,
}

fn ns(text: &str) -> id {
    // SAFETY: an autoreleased NSString from a Rust string.
    unsafe { NSString::alloc(nil).init_str(text) }
}

/// SFSpeechRecognizer's answer: 0 not asked yet, 1 denied, 2 restricted, 3 allowed.
fn speech_status() -> i64 {
    // SAFETY: a class method without arguments.
    unsafe { msg_send![class!(SFSpeechRecognizer), authorizationStatus] }
}

/// Both permissions speech recognition needs (speech recognition, then the microphone), asking
/// macOS for what is missing; `done` hears whether it can go on, on some other thread.
pub fn ask_permission(done: impl Fn(bool) + Send + Sync + 'static) {
    let done = Arc::new(done);
    let after_speech: Arc<dyn Fn(bool) + Send + Sync> = {
        let done = done.clone();
        Arc::new(move |allowed: bool| {
            if !allowed {
                done(false);
                return;
            }
            match crate::recorder::permission() {
                3 => done(true),
                0 => {
                    let done = done.clone();
                    crate::recorder::ask_permission(move |granted| done(granted))
                }
                _ => done(false),
            }
        })
    };
    match speech_status() {
        3 => after_speech(true),
        0 => {
            let again = after_speech.clone();
            let block = block::ConcreteBlock::new(move |status: i64| again(status == 3)).copy();
            // SAFETY: the block is copied to the heap; Speech keeps it until it answers.
            unsafe {
                let _: () = msg_send![class!(SFSpeechRecognizer), requestAuthorization: &*block];
            }
        }
        _ => done(false),
    }
}

/// The recognition request the microphone tap currently feeds (a pointer; 0 when none).
struct Shared {
    request: Mutex<usize>,
}

pub struct Captioner {
    engine: id,
    recognizer: id,
    shared: Arc<Shared>,
    task: Arc<Mutex<usize>>,
    stopped: Arc<AtomicBool>,
}

// Only started and stopped from the UI thread; the recognizer's callbacks never touch these fields.
unsafe impl Send for Captioner {}

/// A fresh request, with a task listening to it; replaces (and ends) the old ones.
fn begin(recognizer: id, shared: &Arc<Shared>, task_slot: &Arc<Mutex<usize>>, stopped: &Arc<AtomicBool>, events: &Arc<dyn Fn(Event) + Send + Sync>) {
    // SAFETY: plain Speech calls on objects made here; the request and task are retained by alloc/init
    // and `retain`, and released when replaced or stopped.
    unsafe {
        let request: id = msg_send![class!(SFSpeechAudioBufferRecognitionRequest), alloc];
        let request: id = msg_send![request, init];
        let _: () = msg_send![request, setShouldReportPartialResults: true];
        let (shared_again, slot, stop_flag, sink) = (shared.clone(), task_slot.clone(), stopped.clone(), events.clone());
        let this_request = request as usize;
        let handler = block::ConcreteBlock::new(move |result: id, error: id| {
            if stop_flag.load(Ordering::Relaxed) {
                return;
            }
            let mut finished = error != nil;
            if result != nil {
                let best: id = msg_send![result, bestTranscription];
                let text: id = msg_send![best, formattedString];
                let cstr: *const std::os::raw::c_char = msg_send![text, UTF8String];
                let text = if cstr.is_null() { String::new() } else { std::ffi::CStr::from_ptr(cstr).to_string_lossy().trim().to_string() };
                let is_final: bool = msg_send![result, isFinal];
                if !text.is_empty() {
                    sink(Event::Text(text, is_final));
                }
                finished |= is_final;
            }
            if finished {
                // Only the run still current restarts (a stale one's end must not start a second).
                let current = *shared_again.request.lock().unwrap() == this_request;
                if !current {
                    return;
                }
                if error != nil {
                    let code: i64 = msg_send![error, code];
                    // 203 "no speech detected", 216 "request was canceled", 1110 no speech: all just silence.
                    crate::trace(format!("speech: run ended ({code})"));
                }
                let (recognizer, shared_next, slot_next, stop_next, sink_next) = (recognizer as usize, shared_again.clone(), slot.clone(), stop_flag.clone(), sink.clone());
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    if !stop_next.load(Ordering::Relaxed) {
                        begin(recognizer as id, &shared_next, &slot_next, &stop_next, &sink_next);
                    }
                });
            }
        })
        .copy();
        let task: id = msg_send![recognizer, recognitionTaskWithRequest: request resultHandler: &*handler];
        let _: id = msg_send![task, retain];
        // Swap in: the tap feeds the new request from now on; the old one is ended and let go.
        let old_request = std::mem::replace(&mut *shared.request.lock().unwrap(), request as usize);
        let old_task = std::mem::replace(&mut *task_slot.lock().unwrap(), task as usize);
        if old_request != 0 {
            let _: () = msg_send![old_request as id, endAudio];
            let _: () = msg_send![old_request as id, release];
        }
        if old_task != 0 {
            let _: () = msg_send![old_task as id, cancel];
            let _: () = msg_send![old_task as id, release];
        }
    }
}

impl Captioner {
    /// Starts listening to the microphone in `locale` ("tr-TR"), reporting through `events`.
    /// Permission must have been granted already (`ask_permission`).
    pub fn start(locale: &str, events: impl Fn(Event) + Send + Sync + 'static) -> Result<Self, Failure> {
        let events: Arc<dyn Fn(Event) + Send + Sync> = Arc::new(events);
        if speech_status() != 3 || crate::recorder::permission() != 3 {
            return Err(Failure::NotAllowed);
        }
        // SAFETY: plain Speech / AVFoundation calls on objects made here; all retained until `stop`.
        unsafe {
            let loc: id = msg_send![class!(NSLocale), localeWithLocaleIdentifier: ns(locale)];
            let recognizer: id = msg_send![class!(SFSpeechRecognizer), alloc];
            let recognizer: id = msg_send![recognizer, initWithLocale: loc];
            if recognizer == nil {
                return Err(Failure::LanguageNotSupported);
            }
            let available: bool = msg_send![recognizer, isAvailable];
            if !available {
                crate::trace(format!("speech: recognizer for {locale} is not available right now"));
            }
            let shared = Arc::new(Shared { request: Mutex::new(0) });
            let task = Arc::new(Mutex::new(0usize));
            let stopped = Arc::new(AtomicBool::new(false));
            let engine: id = msg_send![class!(AVAudioEngine), alloc];
            let engine: id = msg_send![engine, init];
            let input: id = msg_send![engine, inputNode];
            let feed = shared.clone();
            let tap = block::ConcreteBlock::new(move |buffer: id, _when: id| {
                let request = *feed.request.lock().unwrap();
                if request != 0 {
                    let _: () = msg_send![request as id, appendAudioPCMBuffer: buffer];
                }
            })
            .copy();
            // A format clash (AirPods switching to call mode as the mic opens) raises an
            // Objective-C exception that would abort the app; treat it as "would not start".
            let mut error: id = nil;
            let started = objc_exception::r#try(|| {
                let _: () = msg_send![input, installTapOnBus: 0usize bufferSize: 1024u32 format: nil block: &*tap];
                let _: () = msg_send![engine, prepare];
                let ok: bool = msg_send![engine, startAndReturnError: &mut error];
                ok
            })
            .unwrap_or(false);
            if !started {
                crate::trace("speech: the audio engine would not start".to_string());
                let _: () = msg_send![input, removeTapOnBus: 0usize];
                let _: () = msg_send![engine, release];
                let _: () = msg_send![recognizer, release];
                return Err(Failure::NotAllowed);
            }
            begin(recognizer, &shared, &task, &stopped, &events);
            Ok(Self { engine, recognizer, shared, task, stopped })
        }
    }

    pub fn stop(&mut self) {
        if self.stopped.swap(true, Ordering::Relaxed) {
            return;
        }
        // SAFETY: undoing what `start` and `begin` made, once.
        unsafe {
            let input: id = msg_send![self.engine, inputNode];
            let _: () = msg_send![input, removeTapOnBus: 0usize];
            let _: () = msg_send![self.engine, stop];
            let request = std::mem::replace(&mut *self.shared.request.lock().unwrap(), 0);
            let task = std::mem::replace(&mut *self.task.lock().unwrap(), 0);
            if request != 0 {
                let _: () = msg_send![request as id, endAudio];
                let _: () = msg_send![request as id, release];
            }
            if task != 0 {
                let _: () = msg_send![task as id, cancel];
                let _: () = msg_send![task as id, release];
            }
            let _: () = msg_send![self.engine, release];
            let _: () = msg_send![self.recognizer, release];
        }
    }
}

impl Drop for Captioner {
    fn drop(&mut self) {
        self.stop();
    }
}
