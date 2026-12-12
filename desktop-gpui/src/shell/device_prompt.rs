//! DeviceSwitchPrompt (components/device-switch-prompt.tsx): Discord-style hot-plug handling.
//! Plugging a microphone or speaker in asks whether to switch to it (answering yes saves it, and
//! mid-call moves the call onto it); pulling out the one in use falls back to the system default.
//! The web listens for `devicechange`; this polls libwebrtc's device lists every few seconds.

use std::time::Duration;

use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px, rgb, rgba};

use super::Shell;
use crate::i18n::{t, tv};
use crate::theme::Theme;
use crate::ui;
use crate::voice::{VoiceCmd, load_prefs, save_prefs};

type Devices = Vec<(String, String)>;

/// A newly plugged-in microphone and/or speaker, as (id, name).
#[derive(Clone)]
struct Offer {
    microphone: Option<(String, String)>,
    speaker: Option<(String, String)>,
}

#[derive(Default)]
pub(super) struct Device {
    known: Option<(Devices, Devices)>,
    offer: Option<Offer>,
    /// Bumps with every new offer, so an old offer's 20 s timer leaves a newer one alone.
    seq: u64,
    polling: bool,
}

/// How long an unanswered offer stays up; not answering is "Not now".
const OFFER_SECONDS: u64 = 20;
const POLL_SECONDS: u64 = 4;

/// Chromium appends the USB vendor:product id, which means nothing to a person.
fn device_name(label: &str) -> String {
    let trimmed = label.trim_end();
    if let Some(open) = trimmed.rfind('(')
        && let Some(inner) = trimmed[open..].strip_prefix('(').and_then(|r| r.strip_suffix(')'))
        && let Some((vendor, product)) = inner.split_once(':')
        && [vendor, product].iter().all(|p| p.len() == 4 && p.chars().all(|c| c.is_ascii_hexdigit()))
    {
        return trimmed[..open].trim_end().to_string();
    }
    label.to_string()
}

/// The real devices: not the "default" alias, and not the private aggregates macOS makes on its own
/// while an audio engine runs (CADefaultDeviceAggregate-…, voice-processing ones), which come and go
/// without anyone plugging anything in.
fn real(list: Devices) -> Devices {
    list.into_iter()
        .filter(|(id, _)| id != "default" && id != "communications" && !id.is_empty())
        .filter(|(_, name)| !name.starts_with("CADefaultDeviceAggregate") && !name.starts_with("VPAUAggregateAudioDevice") && !name.contains("Aggregate-"))
        .collect()
}

impl Shell {
    /// Starts the poll once the app is running (not in the screenshot runs, which have no devices to watch).
    pub(super) fn device_prompt_tick(&mut self, cx: &mut Context<Self>) {
        if self.prompts.device.polling || std::env::var_os("GPUI_SNAPSHOT").is_some() {
            return;
        }
        self.prompts.device.polling = true;
        cx.spawn(async move |this, cx| {
            loop {
                let found = cx.background_executor().spawn(async move { crate::voice::list_devices() }).await;
                let alive = this.update(cx, |this, cx| this.devices_seen((real(found.0), real(found.1)), cx)).is_ok();
                if !alive {
                    break;
                }
                cx.background_executor().timer(Duration::from_secs(POLL_SECONDS)).await;
            }
        })
        .detach();
    }

    /// `check`: the baseline first, then what was plugged in and pulled out since.
    fn devices_seen(&mut self, now: (Devices, Devices), cx: &mut Context<Self>) {
        let Some(before) = self.prompts.device.known.replace(now.clone()) else { return };
        // A reading taken before any device was visible is a baseline too.
        if before.0.is_empty() && before.1.is_empty() {
            return;
        }
        let diff = |was: &Devices, is: &Devices| -> (Devices, Devices) {
            (is.iter().filter(|d| !was.iter().any(|w| w.0 == d.0)).cloned().collect(), was.iter().filter(|w| !is.iter().any(|d| d.0 == w.0)).cloned().collect())
        };
        let (added_mics, removed_mics) = diff(&before.0, &now.0);
        let (added_speakers, removed_speakers) = diff(&before.1, &now.1);
        self.unplugged(&removed_mics, &removed_speakers, cx);
        let offer = offer_for(&added_mics, &added_speakers);
        if let Some(offer) = offer {
            self.show_device_offer(offer, cx);
        }
    }

    /// Pulling out the device in use drops back to the system default straight away.
    fn unplugged(&mut self, mics: &Devices, speakers: &Devices, cx: &mut Context<Self>) {
        let mut prefs = load_prefs();
        let mut changed = false;
        for (id, name) in mics {
            if prefs.input.as_deref() == Some(id.as_str()) {
                prefs.input = None;
                changed = true;
                self.toast(tv("voice.devicePrompt.micDisconnected", &[("name", &device_name(name))]), cx);
            }
        }
        for (id, name) in speakers {
            if prefs.output.as_deref() == Some(id.as_str()) {
                prefs.output = None;
                changed = true;
                self.toast(tv("voice.devicePrompt.speakerDisconnected", &[("name", &device_name(name))]), cx);
            }
        }
        if changed {
            save_prefs(&prefs);
            if let Some(s) = self.settings.as_mut() {
                s.audio.input = prefs.input.clone();
                s.audio.output = prefs.output.clone();
            }
            self.voice.send(VoiceCmd::Audio(prefs));
        }
        // An offer for something that is gone again is no offer at all.
        if let Some(offer) = self.prompts.device.offer.as_mut() {
            if offer.microphone.as_ref().is_some_and(|m| mics.iter().any(|g| g.0 == m.0)) {
                offer.microphone = None;
            }
            if offer.speaker.as_ref().is_some_and(|s| speakers.iter().any(|g| g.0 == s.0)) {
                offer.speaker = None;
            }
            if offer.microphone.is_none() && offer.speaker.is_none() {
                self.prompts.device.offer = None;
            }
        }
        cx.notify();
    }

    fn show_device_offer(&mut self, offer: Offer, cx: &mut Context<Self>) {
        self.prompts.device.offer = Some(offer);
        self.prompts.device.seq += 1;
        let seq = self.prompts.device.seq;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(OFFER_SECONDS)).await;
            this.update(cx, |this, cx| {
                if this.prompts.device.seq == seq {
                    this.prompts.device.offer = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Development: HOFFLE_DEV_PROMPT=device:both|mic|speaker shows the offer for a made-up device.
    pub(super) fn dev_device(&mut self, arg: &str, cx: &mut Context<Self>) {
        let mic = || Some(("dev-mic".to_string(), "Studio Headset (046d:0a87)".to_string()));
        let speaker = || Some(("dev-speaker".to_string(), "Studio Headset (046d:0a87)".to_string()));
        let offer = match arg {
            "mic" => Offer { microphone: mic(), speaker: None },
            "speaker" => Offer { microphone: None, speaker: speaker() },
            _ => Offer { microphone: mic(), speaker: speaker() },
        };
        self.show_device_offer(offer, cx);
    }

    /// `accept`: saved as your choice and, mid-call, the call moves onto it.
    fn accept_device_offer(&mut self, cx: &mut Context<Self>) {
        let Some(offer) = self.prompts.device.offer.take() else { return };
        let title = offer_title(&offer);
        let mut prefs = load_prefs();
        if let Some((id, _)) = &offer.microphone {
            prefs.input = Some(id.clone());
        }
        if let Some((id, _)) = &offer.speaker {
            prefs.output = Some(id.clone());
        }
        save_prefs(&prefs);
        if let Some(s) = self.settings.as_mut() {
            s.audio.input = prefs.input.clone();
            s.audio.output = prefs.output.clone();
        }
        self.voice.send(VoiceCmd::Audio(prefs));
        self.toast(tv("voice.devicePrompt.switched", &[("name", &title)]), cx);
        cx.notify();
    }

    pub(super) fn render_device_prompt(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let offer = self.prompts.device.offer.as_ref()?;
        let headset = is_headset(offer);
        let title = offer_title(offer);
        let question = match (&offer.microphone, &offer.speaker) {
            (Some(_), Some(_)) => t("voice.devicePrompt.useBoth"),
            (Some(_), None) => t("voice.devicePrompt.useMic"),
            _ => t("voice.devicePrompt.useSpeaker"),
        };
        let glyph = if headset { "headphones" } else if offer.microphone.is_some() { "mic" } else { "volume-2" };
        // `.discord-btn`: the primary one takes the theme's accent.
        let button = |id: &'static str, text: String, bg: gpui::Hsla, hover: gpui::Hsla, ink: gpui::Hsla| div().id(id).px(px(18.)).py(px(9.)).rounded(px(4.)).bg(bg).hover(move |s| s.bg(hover)).text_size(px(13.5)).line_height(px(18.9)).font_weight(FontWeight::SEMIBOLD).text_color(ink).cursor_pointer().child(text);
        Some(
            div()
                .id("device-prompt")
                .occlude()
                .absolute()
                .right(px(24.))
                .bottom(px(24.))
                .w(px(360.))
                .px(px(16.))
                .py(px(14.))
                .flex()
                .gap(px(12.))
                .rounded(px(8.))
                .bg(rgb(0x2b2d31))
                .border_1()
                .border_color(rgba(0xffffff1a))
                .shadow(vec![gpui::BoxShadow { color: gpui::hsla(0., 0., 0., 0.4), offset: gpui::point(px(0.), px(8.)), blur_radius: px(24.), spread_radius: px(0.) }])
                .text_color(rgb(0xf2f3f5))
                .text_size(px(14.))
                .line_height(px(19.6))
                .child(div().flex_none().pt(px(1.)).child(ui::icon(glyph, 20., rgb(0x5865f2))))
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().font_weight(FontWeight::BOLD).child(t("voice.devicePrompt.title")))
                        .child(div().text_color(rgb(0xb5bac1)).child(SharedString::from(title)))
                        .child(div().child(question))
                        .child(
                            div()
                                .mt(px(10.))
                                .flex()
                                .gap(px(8.))
                                .child(button("dp-switch", t("voice.devicePrompt.switch"), Theme::lavender().into(), crate::theme::mix(Theme::lavender(), 0.82, gpui::black()), rgb(0x15121f).into()).on_click(cx.listener(|this, _, _, cx| this.accept_device_offer(cx))))
                                .child(button("dp-later", t("voice.devicePrompt.notNow"), rgb(0x4e5058).into(), rgb(0x6d6f78).into(), gpui::white()).on_click(cx.listener(|this, _, _, cx| {
                                    this.prompts.device.offer = None;
                                    cx.notify();
                                }))),
                        ),
                )
                .into_any_element(),
        )
    }
}

/// `offerFor`: a headset arrives as a microphone and a speaker at once (here: the same name), and
/// becomes one offer for both.
fn offer_for(mics: &Devices, speakers: &Devices) -> Option<Offer> {
    let microphone = mics.first().cloned();
    let speaker = speakers.iter().find(|s| microphone.as_ref().is_some_and(|m| m.1 == s.1)).or_else(|| speakers.first()).cloned();
    (microphone.is_some() || speaker.is_some()).then_some(Offer { microphone, speaker })
}

fn is_headset(offer: &Offer) -> bool {
    matches!((&offer.microphone, &offer.speaker), (Some(m), Some(s)) if m.1 == s.1)
}

fn offer_title(offer: &Offer) -> String {
    if is_headset(offer) {
        return offer.microphone.as_ref().map(|m| device_name(&m.1)).unwrap_or_default();
    }
    [offer.microphone.as_ref(), offer.speaker.as_ref()].into_iter().flatten().map(|d| device_name(&d.1)).collect::<Vec<_>>().join(" · ")
}
