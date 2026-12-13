//! Voice rooms through LiveKit, natively.
//!
//! Audio goes through libwebrtc's own device module (`PlatformAudio`): CoreAudio's plain HAL unit on
//! macOS with WebRTC's software echo canceller, noise suppression and gain control, the same path
//! Chrome uses. The web view build (Hoffle Lite on WKWebView) instead lands in Apple's voice-processing
//! unit, which plays the whole room through a 24 kHz phone-call engine.
//!
//! The UI talks to this module over channels: it sends commands and gets `VoiceEvent`s back. LiveKit
//! needs tokio, so the room lives on its own small runtime.

use std::collections::HashSet;

use livekit::options::{AudioEncoding, TrackPublishOptions};
use livekit::prelude::*;
use livekit::{PlatformAudio, RoomOptions};
use smol::channel::{Receiver, Sender, unbounded};
use tokio::sync::mpsc;

pub enum VoiceCmd {
    Join { url: String, token: String, bitrate: u64, muted: bool, deafened: bool },
    /// Leave the room; the sender, if any, hears back once LiveKit was told.
    Leave(Option<std::sync::mpsc::Sender<()>>),
    Mute(bool),
    Deafen(bool),
    /// People this app should not play ("Mute for me"), by user id.
    MuteFor(std::collections::HashSet<String>),
    /// Playback gain per person, by user id (1.0 as sent, 0–2 in the menu, a little over 1 for Speak
    /// Important), through libwebrtc's per-track volume (vendor/).
    Volumes(std::collections::HashMap<String, f64>),
    /// Gain of one person's screen-share sound, by LiveKit identity (the floating preview's slider).
    StreamVolume(String, f64),
    /// Settings → Voice & Video: devices and libwebrtc's processing, now and for later calls.
    Audio(AudioPrefs),
    /// Tune in to (or out of) someone's screen share, by LiveKit identity.
    Watch(String, bool),
    /// Your camera on or off (the saved device, else the system's).
    Camera { on: bool, device: Option<String> },
    /// Your screen on or off, at the chosen height and frame rate (ScreenShareSetup's quality).
    Screen { on: bool, height: u32, fps: u32, film: bool, audio: bool },
    /// Mutes or unmutes the sound of your own screen share (the stream-audio button).
    ScreenAudioMuted(bool),
    /// Hears (or not) one person's screen-share sound, by LiveKit identity (the floating preview's speaker).
    StreamMuted(String, bool),
    /// Your microphone goes to these people only (LiveKit identities), the server enforcing it, or to
    /// everyone again with None (use-voice.ts whisper routing, sfu-voice.ts whisper()).
    Whisper(Option<Vec<String>>),
}

/// The microphone and speakers to use (None: the system's) and the processing switches, kept on
/// this computer like the web's device and mic settings.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AudioPrefs {
    pub input: Option<String>,
    pub output: Option<String>,
    /// The camera to send (its AVFoundation unique id); None: the system's.
    pub camera: Option<String>,
    pub noise_suppression: bool,
    pub echo_cancellation: bool,
    pub auto_gain: bool,
}

impl Default for AudioPrefs {
    fn default() -> Self {
        Self { input: None, output: None, camera: None, noise_suppression: true, echo_cancellation: true, auto_gain: true }
    }
}

fn prefs_path() -> Option<std::path::PathBuf> {
    Some(dirs::config_dir()?.join("Hoffle Lite").join("audio.json"))
}

pub fn load_prefs() -> AudioPrefs {
    let mut prefs: AudioPrefs = prefs_path().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    // Tests: HOFFLE_DEV_AUDIO_INPUT=<libwebrtc id> uses that microphone (a loopback driver, never a real one), the saved one left alone.
    if let Ok(input) = std::env::var("HOFFLE_DEV_AUDIO_INPUT") {
        prefs.input = Some(input);
    }
    prefs
}

pub fn save_prefs(prefs: &AudioPrefs) {
    if let Some(path) = prefs_path() {
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
        let _ = std::fs::write(path, serde_json::to_vec(prefs).unwrap_or_default());
    }
}

/// The microphones and speakers the system has: (id, name) each.
pub fn list_devices() -> (Vec<(String, String)>, Vec<(String, String)>) {
    match PlatformAudio::new() {
        Ok(audio) => (
            audio.recording_devices().map(|d| (d.id.as_str().to_string(), d.name.clone())).collect(),
            audio.playout_devices().map(|d| (d.id.as_str().to_string(), d.name.clone())).collect(),
        ),
        Err(_) => (Vec::new(), Vec::new()),
    }
}

/// Puts the chosen devices and processing on this audio module.
fn apply_prefs(audio: &PlatformAudio, prefs: &AudioPrefs, live: bool) {
    use livekit::{PlayoutDeviceId, RecordingDeviceId};
    if let Some(id) = prefs.input.as_deref().filter(|i| !i.is_empty()) {
        let id = RecordingDeviceId::from_unchecked_guid(id);
        let result = if live { audio.switch_recording_device(&id) } else { audio.set_recording_device(&id) };
        if let Err(e) = result {
            log_err(format!("input device not set: {e}"));
        }
    }
    if let Some(id) = prefs.output.as_deref().filter(|i| !i.is_empty()) {
        let id = PlayoutDeviceId::from_unchecked_guid(id);
        let result = if live { audio.switch_playout_device(&id) } else { audio.set_playout_device(&id) };
        if let Err(e) = result {
            log_err(format!("output device not set: {e}"));
        }
    }
    let _ = audio.set_noise_suppression(prefs.noise_suppression, false);
    let _ = audio.set_echo_cancellation(prefs.echo_cancellation, false);
    let _ = audio.set_auto_gain_control(prefs.auto_gain, false);
}

#[derive(Debug)]
pub enum VoiceEvent {
    Connected,
    Reconnecting,
    /// Gone for good: kicked, network lost past LiveKit's own retries, or left.
    Disconnected(String),
    /// LiveKit identities (`userId|connectionId`) talking right now.
    Speaking(HashSet<String>),
    /// A camera or screen share's newest picture (BGRA, as gpui draws), or None when it stopped.
    Video { identity: String, screen: bool, frame: Option<std::sync::Arc<gpui::RenderImage>> },
    /// Someone shares their screen: nothing is received until you tune in (`VoiceCmd::Watch`).
    ScreenOffered(String),
    /// Your own camera or screen share went on (published) or off (stopped, or ended by itself).
    Sharing { screen: bool, on: bool },
    /// Your screen share carries sound (or not): the stream-audio button is for it.
    ScreenAudio(bool),
    /// The newest picture of your screen share for the hub's "Streaming Now" card (stream-preview).
    StreamPreview { image: String, title: Option<String> },
    /// Something the user should read that does not end the call ("Your camera could not start").
    Notice(String),
    Error(String),
}

pub struct Voice {
    commands: mpsc::UnboundedSender<VoiceCmd>,
    _runtime: tokio::runtime::Runtime,
}

impl Voice {
    pub fn start() -> (Self, Receiver<VoiceEvent>) {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("hoffle-voice")
            .enable_all()
            .build()
            .expect("voice runtime");
        let (commands, rx) = mpsc::unbounded_channel();
        let (events_tx, events_rx) = unbounded();
        runtime.spawn(run(rx, events_tx));
        (Self { commands, _runtime: runtime }, events_rx)
    }

    pub fn send(&self, command: VoiceCmd) {
        let _ = self.commands.send(command);
    }

    /// For quitting: leave and wait (briefly) until LiveKit has been told, so the seat does not
    /// linger for everyone else until the server times it out.
    pub fn leave_blocking(&self, timeout: std::time::Duration) -> bool {
        let (done, wait) = std::sync::mpsc::channel();
        self.send(VoiceCmd::Leave(Some(done)));
        wait.recv_timeout(timeout).is_ok()
    }
}

struct Session {
    room: Room,
    mic: LocalAudioTrack,
    deafened: bool,
    muted_for: std::collections::HashSet<String>,
    volumes: std::collections::HashMap<String, f64>,
    stream_volumes: std::collections::HashMap<String, f64>,
    /// Screen-share sound muted for this app, by identity.
    streams_muted: std::collections::HashSet<String>,
    /// Who the microphone is restricted to right now (whispering), by identity.
    whisper: Option<Vec<String>>,
    /// Screen shares in the call, by identity: kept off until tuned in.
    screens: std::collections::HashMap<String, RemoteTrackPublication>,
    /// Your own camera and screen share, while they are on.
    camera: Option<Share>,
    screen: Option<Share>,
    // Kept alive for as long as the call: dropping the last handle turns the devices off.
    audio: PlatformAudio,
    events: mpsc::UnboundedReceiver<RoomEvent>,
}

/// The round trip to the media server in ms (0 = none yet), read from the nominated ICE pair every
/// few seconds while in a call: TeamSpeak's status bar shows it (shell/retro.rs).
pub static PING_MS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Incoming audio's jitter (ms x 10) and packet loss (% x 10), from the same stats (voice-connection-modal).
pub static JITTER_X10: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub static LOSS_X10: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

async fn measure_quality(room: &Room) {
    use livekit::webrtc::stats::RtcStats;
    let Ok(stats) = room.get_stats().await else { return };
    let (mut jitter, mut n, mut lost, mut got) = (0f64, 0u32, 0i64, 0u64);
    for s in stats.subscriber_stats.iter() {
        if let RtcStats::InboundRtp(r) = s {
            if r.stream.kind == "audio" {
                jitter += r.received.jitter * 1000.;
                n += 1;
                lost += r.received.packets_lost.max(0);
                got += r.received.packets_received;
            }
        }
    }
    let loss = if got + lost as u64 > 0 { lost as f64 / (got + lost as u64) as f64 * 100. } else { 0. };
    JITTER_X10.store(if n > 0 { (jitter / n as f64 * 10.).round() as u32 } else { 0 }, std::sync::atomic::Ordering::Relaxed);
    LOSS_X10.store((loss * 10.).round() as u32, std::sync::atomic::Ordering::Relaxed);
}

async fn measure_ping(room: &Room) -> u32 {
    use livekit::webrtc::stats::RtcStats;
    let Ok(stats) = room.get_stats().await else { return 0 };
    stats
        .publisher_stats
        .iter()
        .chain(stats.subscriber_stats.iter())
        .filter_map(|s| match s {
            RtcStats::CandidatePair(c) if c.candidate_pair.nominated && c.candidate_pair.current_round_trip_time > 0. => Some((c.candidate_pair.current_round_trip_time * 1000.).round() as u32),
            _ => None,
        })
        .next()
        .unwrap_or(0)
}

/// Bluetooth headsets (AirPods) switch to the hands-free profile (16 or 24 kHz, mono) when their
/// microphone opens and back after; libwebrtc keeps the rate it first saw and plays everyone slow and
/// deep. Stopping and starting recording and playout on the same devices makes it read the new rate.
fn restart_audio(audio: &PlatformAudio, prefs: &AudioPrefs) {
    use livekit::{PlayoutDeviceId, RecordingDeviceId};
    let id = |chosen: &Option<String>, input: bool| chosen.clone().filter(|c| !c.is_empty()).or_else(|| crate::mic_test::default_device(input).map(|d| d.to_string()));
    if let Some(i) = id(&prefs.input, true) {
        if let Err(e) = audio.switch_recording_device(&RecordingDeviceId::from_unchecked_guid(&i)) {
            log_err(format!("restart recording ({i}): {e}"));
        }
    }
    if let Some(o) = id(&prefs.output, false) {
        if let Err(e) = audio.switch_playout_device(&PlayoutDeviceId::from_unchecked_guid(&o)) {
            log_err(format!("restart playout ({o}): {e}"));
        }
    }
}

async fn run(mut commands: mpsc::UnboundedReceiver<VoiceCmd>, events: Sender<VoiceEvent>) {
    let mut session: Option<Session> = None;
    let mut prefs = load_prefs();
    let mut ping_tick = tokio::time::interval(std::time::Duration::from_secs(3));
    // The rates of the devices in use, watched once a second while in a call.
    let mut rate_tick = tokio::time::interval(std::time::Duration::from_secs(1));
    let mut rates: Option<(u32, u32)> = None;
    loop {
        let room_event = async {
            match session.as_mut() {
                Some(s) => s.events.recv().await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            _ = rate_tick.tick() => {
                match session.as_ref() {
                    Some(s) => {
                        let now = crate::mic_test::call_rates(prefs.input.as_deref(), prefs.output.as_deref());
                        if rates != Some(now) {
                            crate::trace(format!("audio rates (in, out) {rates:?} -> {now:?}: restarting audio"));
                            restart_audio(&s.audio, &prefs);
                            // The restart itself can settle the headset; read again next time.
                            rates = Some(crate::mic_test::call_rates(prefs.input.as_deref(), prefs.output.as_deref()));
                        }
                    }
                    None => rates = None,
                }
            }
            _ = ping_tick.tick() => {
                if let Some(s) = session.as_ref() {
                    measure_quality(&s.room).await;
                }
                let ms = match session.as_ref() {
                    Some(s) => measure_ping(&s.room).await,
                    None => 0,
                };
                PING_MS.store(ms, std::sync::atomic::Ordering::Relaxed);
            }
            command = commands.recv() => {
                let Some(command) = command else { break };
                match command {
                    VoiceCmd::Join { url, token, bitrate, muted, deafened } => {
                        if let Some(mut old) = session.take() {
                            stop_shares(&mut old).await;
                            let _ = old.room.close().await;
                        }
                        match join(&url, &token, bitrate, muted, deafened, &prefs).await {
                            Ok(s) => {
                                session = Some(s);
                                let _ = events.send(VoiceEvent::Connected).await;
                            }
                            Err(err) => {
                                let _ = events.send(VoiceEvent::Error(err)).await;
                            }
                        }
                    }
                    VoiceCmd::Leave(done) => {
                        if let Some(mut old) = session.take() {
                            stop_shares(&mut old).await;
                            let _ = old.room.close().await;
                        }
                        if let Some(done) = done {
                            let _ = done.send(());
                        }
                        let _ = events.send(VoiceEvent::Disconnected("left".into())).await;
                    }
                    VoiceCmd::Mute(muted) => {
                        if let Some(s) = &session {
                            if muted { s.mic.mute() } else { s.mic.unmute() }
                        }
                    }
                    VoiceCmd::Deafen(deafened) => {
                        if let Some(s) = session.as_mut() {
                            s.deafened = deafened;
                            set_hearing(s);
                        }
                    }
                    VoiceCmd::Watch(identity, on) => {
                        if let Some(publication) = session.as_ref().and_then(|s| s.screens.get(&identity)) {
                            publication.set_enabled(on);
                        }
                    }
                    VoiceCmd::Camera { on, device } => {
                        if let Some(s) = session.as_mut() {
                            if let Some(old) = s.camera.take() {
                                old.stop().await;
                            }
                            if on {
                                let cfg = ShareCfg { height: 720, fps: 30, film: false, device, audio: false };
                                s.camera = Some(start_share(false, cfg, s.room.local_participant(), events.clone()));
                            }
                        }
                    }
                    VoiceCmd::Whisper(targets) => {
                        if let Some(s) = session.as_mut() {
                            s.whisper = targets;
                            apply_whisper(s).await;
                        }
                    }
                    VoiceCmd::StreamMuted(identity, muted) => {
                        if let Some(s) = session.as_mut() {
                            if muted { s.streams_muted.insert(identity) } else { s.streams_muted.remove(&identity) };
                            set_hearing(s);
                        }
                    }
                    VoiceCmd::ScreenAudioMuted(muted) => {
                        if let Some(share) = session.as_ref().and_then(|s| s.screen.as_ref()) {
                            share.audio_muted.store(muted, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                    VoiceCmd::Screen { on, height, fps, film, audio } => {
                        if let Some(s) = session.as_mut() {
                            if let Some(old) = s.screen.take() {
                                old.stop().await;
                            }
                            if on {
                                let cfg = ShareCfg { height, fps, film, device: None, audio };
                                s.screen = Some(start_share(true, cfg, s.room.local_participant(), events.clone()));
                            }
                        }
                    }
                    VoiceCmd::MuteFor(users) => {
                        if let Some(s) = session.as_mut() {
                            s.muted_for = users;
                            set_hearing(s);
                        }
                    }
                    VoiceCmd::Volumes(map) => {
                        if let Some(s) = session.as_mut() {
                            s.volumes = map;
                            set_volumes(s);
                        }
                    }
                    VoiceCmd::StreamVolume(identity, volume) => {
                        if let Some(s) = session.as_mut() {
                            s.stream_volumes.insert(identity, volume);
                            set_volumes(s);
                        }
                    }
                    VoiceCmd::Audio(next) => {
                        if let Some(s) = &session {
                            apply_prefs(&s.audio, &next, true);
                        }
                        prefs = next;
                        rates = None;
                    }
                }
            }
            event = room_event => {
                let Some(event) = event else {
                    session = None;
                    let _ = events.send(VoiceEvent::Disconnected("The voice connection closed.".into())).await;
                    continue;
                };
                match event {
                    RoomEvent::ActiveSpeakersChanged { speakers } => {
                        let ids = speakers.iter().map(|p| p.identity().to_string()).collect();
                        let _ = events.send(VoiceEvent::Speaking(ids)).await;
                    }
                    RoomEvent::TrackSubscribed { track, publication, participant } => {
                        if let RemoteTrack::Video(video) = track {
                            let screen = publication.source() == TrackSource::Screenshare;
                            let identity = participant.identity().to_string();
                            if screen {
                                // Tune-in: a remote screen share arrives paused until you choose to see it.
                                publication.set_enabled(false);
                                if let Some(s) = session.as_mut() {
                                    s.screens.insert(identity.clone(), publication.clone());
                                }
                                let _ = events.send(VoiceEvent::ScreenOffered(identity.clone())).await;
                            }
                            tokio::spawn(watch_video(video, identity, screen, events.clone()));
                            continue;
                        }
                        if let Some(s) = session.as_ref() {
                            set_volumes(s);
                        }
                        // Someone new while deafened (or muted for this app) stays unheard too.
                        if session.as_ref().is_some_and(|s| s.deafened || s.muted_for.contains(user_of(participant.identity().as_str()))) {
                            publication.set_enabled(false);
                        }
                    }
                    RoomEvent::ParticipantConnected(_) | RoomEvent::LocalTrackPublished { .. } => {
                        // Someone new, or a track of ours new, while whispering: the restriction covers them too.
                        if let Some(s) = session.as_ref().filter(|s| s.whisper.is_some()) {
                            apply_whisper(s).await;
                        }
                    }
                    RoomEvent::Reconnecting => {
                        let _ = events.send(VoiceEvent::Reconnecting).await;
                    }
                    RoomEvent::Reconnected => {
                        let _ = events.send(VoiceEvent::Connected).await;
                    }
                    RoomEvent::Disconnected { reason } => {
                        session = None;
                        let _ = events.send(VoiceEvent::Disconnected(format!("{reason:?}"))).await;
                    }
                    _ => {}
                }
            }
        }
    }
}

async fn join(url: &str, token: &str, bitrate: u64, muted: bool, deafened: bool, prefs: &AudioPrefs) -> Result<Session, String> {
    let audio = PlatformAudio::new().map_err(|e| format!("No microphone or speakers found ({e})."))?;
    apply_prefs(&audio, prefs, true);
    let (room, room_events) = Room::connect(url, token, RoomOptions::default())
        .await
        .map_err(|e| format!("Could not reach the voice server: {e}"))?;

    let mic = LocalAudioTrack::create_audio_track("microphone", audio.rtc_source());
    if muted {
        mic.mute();
    }
    // As the web client does (app/lib/sfu-voice.ts): no DTX, and redundant packets up to 192 kbps,
    // above which two copies no longer fit one packet.
    let options = TrackPublishOptions {
        source: TrackSource::Microphone,
        dtx: false,
        red: bitrate <= 192_000,
        audio_encoding: Some(AudioEncoding { max_bitrate: bitrate }),
        ..Default::default()
    };
    // A listen-only seat (stage audience, timed out) has no publish right; stay in and listen.
    if let Err(err) = room.local_participant().publish_track(LocalTrack::Audio(mic.clone()), options).await {
        log_err(format!("microphone not published: {err}"));
    }
    let session = Session { room, mic, deafened, muted_for: Default::default(), volumes: Default::default(), stream_volumes: Default::default(), streams_muted: Default::default(), whisper: None, screens: Default::default(), camera: None, screen: None, audio, events: room_events };
    if deafened {
        set_hearing(&session);
    }
    Ok(session)
}

/// Sets each remote audio track's playback gain (libwebrtc's AudioTrackInterface::SetVolume, added in
/// vendor/webrtc-sys): the person's volume, or for a screen share's sound its stream volume.
fn set_volumes(s: &Session) {
    for participant in s.room.remote_participants().values() {
        let identity = participant.identity().to_string();
        for publication in participant.track_publications().values() {
            if publication.kind() != TrackKind::Audio {
                continue;
            }
            let Some(RemoteTrack::Audio(track)) = publication.track() else { continue };
            let gain = if publication.source() == TrackSource::ScreenshareAudio { s.stream_volumes.get(&identity).copied() } else { s.volumes.get(user_of(&identity)).copied() };
            let gain = gain.unwrap_or(1.0).clamp(0., 10.);
            // Tests: HOFFLE_DEV_REMOTE_VOLUME=0 plays nobody out loud (stats still count what arrives).
            let gain = std::env::var("HOFFLE_DEV_REMOTE_VOLUME").ok().and_then(|v| v.parse().ok()).unwrap_or(gain);
            track.rtc_track().set_volume(gain);
            if std::env::var_os("HOFFLE_DEV_VOICE_LOG").is_some() {
                log_err(format!("volume {gain:.2} on {identity} ({:?})", publication.source()));
            }
        }
    }
}

/// Plays everyone's audio unless deafened, except the people muted for this app.
fn set_hearing(s: &Session) {
    for participant in s.room.remote_participants().values() {
        let on = !s.deafened && !s.muted_for.contains(user_of(participant.identity().as_str()));
        let stream_on = on && !s.streams_muted.contains(participant.identity().as_str());
        for publication in participant.track_publications().values() {
            if publication.kind() == TrackKind::Audio {
                publication.set_enabled(if publication.source() == TrackSource::ScreenshareAudio { stream_on } else { on });
            }
        }
    }
}

/// Restricts the microphone to the whisper's targets, or lifts it. The targets get everything; everyone
/// else gets all of our tracks except the microphone (lib/whisper.ts whisperPermissions), so a camera or
/// screen share keeps flowing. The server enforces it: nobody else is sent the microphone at all.
async fn apply_whisper(s: &Session) {
    use livekit::participant::ParticipantTrackPermission;
    let local = s.room.local_participant();
    let Some(targets) = s.whisper.as_ref() else {
        let _ = local.set_track_subscription_permissions(true, Vec::new()).await;
        return;
    };
    let mic = s.mic.sid();
    let others: Vec<TrackSid> = local.track_publications().keys().filter(|sid| **sid != mic).cloned().collect();
    let permissions: Vec<ParticipantTrackPermission> = s
        .room
        .remote_participants()
        .values()
        .map(|p| {
            let identity = p.identity();
            if targets.iter().any(|t| t == identity.as_str()) {
                ParticipantTrackPermission { participant_identity: identity, allow_all: true, allowed_track_sids: Vec::new() }
            } else {
                ParticipantTrackPermission { participant_identity: identity, allow_all: false, allowed_track_sids: others.clone() }
            }
        })
        .collect();
    let _ = local.set_track_subscription_permissions(false, permissions).await;
}

/// Your own camera or screen share, from the capture to the published track.
struct Share {
    stop: std::sync::Arc<tokio::sync::Notify>,
    /// The screen share's sound is sent as silence while this is set (track.enabled = false).
    audio_muted: std::sync::Arc<std::sync::atomic::AtomicBool>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl Drop for Share {
    fn drop(&mut self) {
        self.stop.notify_one();
    }
}

impl Share {
    /// Stops it and waits (briefly) until the track is unpublished and the device is off.
    async fn stop(mut self) {
        self.stop.notify_one();
        if let Some(task) = self.task.take() {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(5), task).await;
        }
    }
}

struct ShareCfg {
    height: u32,
    fps: u32,
    film: bool,
    device: Option<String>,
    /// Send the sound of the screen along (ScreenShareSetup's "Share audio").
    audio: bool,
}

async fn stop_shares(s: &mut Session) {
    if let Some(share) = s.camera.take() {
        share.stop().await;
    }
    if let Some(share) = s.screen.take() {
        share.stop().await;
    }
}

/// The upload ceiling of a screen share at 30 fps for each height, and the factor each frame rate
/// asks of it (app/lib/sfu-voice.ts screenEncoding).
fn screen_encoding(height: u32, fps: u32, film: bool) -> (livekit::options::VideoEncoding, livekit::options::VideoPreset) {
    use livekit::options::{VideoEncoding, VideoPreset};
    let at30: f64 = match height {
        480 => 1_000_000.,
        720 => 2_000_000.,
        900 => 3_000_000.,
        _ => 4_000_000.,
    };
    let factor = match fps {
        15 => 0.6,
        24 => 0.85,
        60 => 1.5,
        _ => 1.0,
    };
    let max = (at30 * factor).round() as u64;
    let (lw, lh, lb) = if height >= 1080 {
        (1280, 720, 1_000_000)
    } else if height >= 900 {
        (960, 540, 700_000)
    } else if height >= 720 {
        (640, 360, 400_000)
    } else {
        (640, 360, 300_000)
    };
    // A film keeps its frame rate on the small layer too; a desktop may drop frames there.
    let low_fps = if film { fps } else { fps.min(if fps >= 60 { 30 } else { 15 }) };
    (
        VideoEncoding { max_bitrate: max, max_framerate: fps as f64 },
        VideoPreset { encoding: VideoEncoding { max_bitrate: lb.min(max), max_framerate: low_fps as f64 }, width: lw, height: lh },
    )
}

fn start_share(screen: bool, cfg: ShareCfg, participant: LocalParticipant, events: Sender<VoiceEvent>) -> Share {
    let stop = std::sync::Arc::new(tokio::sync::Notify::new());
    let audio_muted = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let task = tokio::spawn(share_task(screen, cfg, participant, events, stop.clone(), audio_muted.clone()));
    Share { stop, audio_muted, task: Some(task) }
}

/// Captures, publishes and, when told (or when the capture ends by itself), unpublishes.
async fn share_task(screen: bool, cfg: ShareCfg, participant: LocalParticipant, events: Sender<VoiceEvent>, stop: std::sync::Arc<tokio::sync::Notify>, audio_muted: std::sync::Arc<std::sync::atomic::AtomicBool>) {
    use crate::capture::{self, Note};
    use livekit::options::VideoEncoding;
    use livekit::webrtc::video_source::RtcVideoSource;
    let identity = participant.identity().to_string();
    let (notes_tx, mut notes) = mpsc::unbounded_channel();
    let fit = if screen { (cfg.height * 16 / 9, cfg.height) } else { (1280, 720) };
    let preview_events = events.clone();
    let preview_identity = identity.clone();
    let sink = capture::Sink::new(
        screen,
        fit,
        cfg.fps,
        notes_tx,
        Box::new(move |frame| {
            let _ = preview_events.try_send(VoiceEvent::Video { identity: preview_identity.clone(), screen, frame });
        }),
    );
    let source = sink.source();
    let snapshots = sink.clone();
    let (fps, device) = (cfg.fps, cfg.device.clone());
    let started = tokio::task::spawn_blocking(move || if screen { capture::start_screen(fps, sink) } else { capture::start_camera(device.as_deref(), sink) }).await;
    let capture = match started {
        Ok(Ok(capture)) => capture,
        Ok(Err(message)) => {
            let _ = events.send(VoiceEvent::Notice(message)).await;
            let _ = events.send(VoiceEvent::Sharing { screen, on: false }).await;
            return;
        }
        Err(_) => return,
    };
    // A screen waits for the picker to be answered (the first picture), a camera for the device.
    let first = tokio::select! {
        note = notes.recv() => matches!(note, Some(Note::Started)),
        _ = stop.notified() => false,
        _ = tokio::time::sleep(std::time::Duration::from_secs(if screen { 300 } else { 30 })) => false,
    };
    let mut published: Option<TrackSid> = None;
    let mut audio_published: Option<(TrackSid, ShareAudio)> = None;
    if first {
        let track = LocalVideoTrack::create_video_track(if screen { "screen" } else { "camera" }, RtcVideoSource::Native(source));
        let options = if screen {
            let (top, low) = screen_encoding(cfg.height, cfg.fps, cfg.film);
            TrackPublishOptions {
                source: TrackSource::Screenshare,
                video_encoding: Some(top),
                simulcast: true,
                simulcast_layers: Some(vec![low]),
                // A film gives up resolution first; a desktop gives up frames first.
                degradation_preference: Some(if cfg.film {
                    livekit::options::DegradationPreference::MaintainFramerate
                } else {
                    livekit::options::DegradationPreference::MaintainResolution
                }),
                ..Default::default()
            }
        } else {
            TrackPublishOptions {
                source: TrackSource::Camera,
                video_encoding: Some(VideoEncoding { max_bitrate: 1_700_000, max_framerate: 30. }),
                simulcast: true,
                ..Default::default()
            }
        };
        match participant.publish_track(LocalTrack::Video(track), options).await {
            Ok(publication) => {
                published = Some(publication.sid());
                let _ = events.send(VoiceEvent::Sharing { screen, on: true }).await;
                if screen {
                    // The sound of the screen: its own track (screen_share_audio), as the web publishes it.
                    if cfg.audio {
                        match publish_share_audio(&participant, audio_muted.clone()).await {
                            Ok((sid, capture)) => {
                                audio_published = Some((sid, capture));
                                let _ = events.send(VoiceEvent::ScreenAudio(true)).await;
                            }
                            Err(message) => {
                                let _ = events.send(VoiceEvent::Notice(message)).await;
                                let _ = events.send(VoiceEvent::ScreenAudio(false)).await;
                            }
                        }
                    } else {
                        let _ = events.send(VoiceEvent::ScreenAudio(false)).await;
                    }
                }
            }
            Err(err) => {
                log_err(format!("{} not published: {err}", if screen { "screen" } else { "camera" }));
                let _ = events
                    .send(VoiceEvent::Notice(if screen { "Screen sharing could not start. Try a lower quality setting.".into() } else { "Your camera could not start. Another app may be using it.".into() }))
                    .await;
            }
        }
    }
    if published.is_some() {
        // startScreenPreviewCapture: one frame shortly after it starts, then every two minutes.
        let mut next = tokio::time::Instant::now() + std::time::Duration::from_millis(2500);
        loop {
            tokio::select! {
                note = notes.recv() => if !matches!(note, Some(Note::Started)) { break },
                _ = stop.notified() => break,
                _ = tokio::time::sleep_until(next) => {
                    next = tokio::time::Instant::now() + std::time::Duration::from_secs(120);
                    if screen && let Some(image) = snapshots.snapshot() {
                        let _ = events.send(VoiceEvent::StreamPreview { image, title: None }).await;
                    }
                }
            }
        }
    }
    if let Some((sid, audio)) = audio_published.take() {
        let _ = participant.unpublish_track(&sid).await;
        let _ = tokio::task::spawn_blocking(move || drop(audio)).await;
    }
    if let Some(sid) = published {
        let _ = participant.unpublish_track(&sid).await;
    }
    let _ = tokio::task::spawn_blocking(move || drop(capture)).await;
    let _ = events.send(VoiceEvent::Video { identity, screen, frame: None }).await;
    let _ = events.send(VoiceEvent::Sharing { screen, on: false }).await;
}

/// The sound capture of a screen share, and the task that forwards it to the published track.
struct ShareAudio {
    _capture: crate::capture::AudioCapture,
    forward: tokio::task::JoinHandle<()>,
}

impl Drop for ShareAudio {
    fn drop(&mut self) {
        self.forward.abort();
    }
}

/// Publishes the screen's sound as a `screen_share_audio` track at the web's 192 kbps.
async fn publish_share_audio(participant: &LocalParticipant, muted: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Result<(TrackSid, ShareAudio), String> {
    use livekit::webrtc::audio_frame::AudioFrame;
    use livekit::webrtc::audio_source::native::NativeAudioSource;
    use livekit::webrtc::audio_source::{AudioSourceOptions, RtcAudioSource};
    // Voices need the echo canceller; game and music sound does not (it would pump and smear).
    let source = NativeAudioSource::new(AudioSourceOptions { echo_cancellation: false, noise_suppression: false, auto_gain_control: false }, crate::capture::SHARE_RATE, 2, 1000);
    let (tx, mut rx) = mpsc::unbounded_channel::<Vec<i16>>();
    let capture = tokio::task::spawn_blocking(move || crate::capture::start_share_audio(tx)).await.map_err(|e| e.to_string())??;
    let feed = source.clone();
    let forward = tokio::spawn(async move {
        while let Some(mut samples) = rx.recv().await {
            if muted.load(std::sync::atomic::Ordering::Relaxed) {
                samples.iter_mut().for_each(|v| *v = 0);
            }
            let per_channel = (samples.len() / 2) as u32;
            let frame = AudioFrame { data: samples.into(), sample_rate: crate::capture::SHARE_RATE, num_channels: 2, samples_per_channel: per_channel };
            let _ = feed.capture_frame(&frame).await;
        }
    });
    let track = LocalAudioTrack::create_audio_track("screen-audio", RtcAudioSource::Native(source));
    let options = TrackPublishOptions { source: TrackSource::ScreenshareAudio, dtx: false, audio_encoding: Some(AudioEncoding { max_bitrate: 192_000 }), ..Default::default() };
    match participant.publish_track(LocalTrack::Audio(track), options).await {
        Ok(publication) => Ok((publication.sid(), ShareAudio { _capture: capture, forward })),
        Err(err) => {
            forward.abort();
            log_err(format!("screen audio not published: {err}"));
            Err("The sound of your screen could not be shared.".into())
        }
    }
}

/// A LiveKit identity is `userId|connectionId`.
/// Development: an I420 picture of one colour (BT.601 limited range), converted the way remote
/// video is, for checking the byte order and the tiles without a second account in the call.
pub fn test_picture(r: u8, g: u8, b: u8, w: u32, h: u32) -> std::sync::Arc<gpui::RenderImage> {
    use livekit::webrtc::prelude::I420Buffer;
    use livekit::webrtc::video_frame::VideoFormatType;
    use livekit::webrtc::video_frame::native::VideoFrameBufferExt;
    let (rf, gf, bf) = (r as f32, g as f32, b as f32);
    let y = (16. + 0.257 * rf + 0.504 * gf + 0.098 * bf).round() as u8;
    let u = (128. - 0.148 * rf - 0.291 * gf + 0.439 * bf).round() as u8;
    let v = (128. + 0.439 * rf - 0.368 * gf - 0.071 * bf).round() as u8;
    let mut i420 = I420Buffer::new(w, h);
    {
        let (ys, us, vs) = i420.data_mut();
        ys.fill(y);
        us.fill(u);
        vs.fill(v);
    }
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    i420.to_argb(VideoFormatType::ARGB, &mut bgra, w * 4, w as i32, h as i32);
    crate::trace(format!("video test picture: asked rgb({r},{g},{b}), first bytes {:?}", &bgra[..4]));
    let image = image::RgbaImage::from_raw(w, h, bgra).expect("picture");
    std::sync::Arc::new(gpui::RenderImage::new(smallvec::smallvec![image::Frame::new(image)]))
}

/// A remote camera or screen share, decoded: at most 30 pictures a second, the widest side kept to
/// 1920px, converted to the BGRA gpui draws. Ends (sending None) when the track does.
async fn watch_video(video: RemoteVideoTrack, identity: String, screen: bool, events: Sender<VoiceEvent>) {
    use futures_util::StreamExt;
    use livekit::webrtc::video_frame::VideoFormatType;
    use livekit::webrtc::video_frame::native::VideoFrameBufferExt;
    use livekit::webrtc::prelude::VideoBuffer;
    use livekit::webrtc::video_stream::native::NativeVideoStream;
    let mut stream = NativeVideoStream::new(video.rtc_track());
    let mut last: Option<std::time::Instant> = None;
    while let Some(frame) = stream.next().await {
        if last.is_some_and(|at| at.elapsed() < std::time::Duration::from_millis(33)) {
            continue;
        }
        last = Some(std::time::Instant::now());
        let buffer = &frame.buffer;
        let i420 = match (buffer.as_native(), buffer.as_i420()) {
            (Some(native), _) => native.to_i420(),
            (None, Some(i420)) => i420.to_i420(),
            _ => continue,
        };
        let (w, h) = (i420.width(), i420.height());
        if w == 0 || h == 0 {
            continue;
        }
        let shrink = (1920f32 / w.max(h) as f32).min(1.);
        let (dw, dh) = (((w as f32 * shrink) as u32).max(2) & !1, ((h as f32 * shrink) as u32).max(2) & !1);
        let mut bgra = vec![0u8; (dw * dh * 4) as usize];
        // libyuv's "ARGB" is B, G, R, A in memory.
        i420.to_argb(VideoFormatType::ARGB, &mut bgra, dw * 4, dw as i32, dh as i32);
        let Some(image) = image::RgbaImage::from_raw(dw, dh, bgra) else { continue };
        let picture = std::sync::Arc::new(gpui::RenderImage::new(smallvec::smallvec![image::Frame::new(image)]));
        if events.send(VoiceEvent::Video { identity: identity.clone(), screen, frame: Some(picture) }).await.is_err() {
            return;
        }
    }
    let _ = events.send(VoiceEvent::Video { identity, screen, frame: None }).await;
}

fn user_of(identity: &str) -> &str {
    identity.split('|').next().unwrap_or(identity)
}

fn log_err(message: String) {
    eprintln!("voice: {message}");
}
