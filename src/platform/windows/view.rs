//! The sending end of View Screen on Windows: the primary monitor as H.264
//! and the sound as Opus (raw PCM without `opusenc`), for the Mac to show
//! fullscreen. The same streams the Linux end sends (`linux/view.rs`).
//!
//! - **Picture**: Desktop Duplication (`d3d11screencapturesrc`), converted to
//!   NV12 on the GPU and encoded there: NVENC, Quick Sync or AMF where the
//!   card has it, Media Foundation's encoder otherwise, x264 on the CPU last.
//! - **Sound**: WASAPI loopback records whatever the default output plays.
//!   Unlike the Linux end there is no null sink to make: loopback leaves the
//!   speakers alone, and nothing has to be put back afterwards.

use std::sync::{Arc, OnceLock};

use anyhow::{anyhow, bail, Context, Result};
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;

use crate::display::{Frame, Slot};
use crate::platform::{ShareScreen, ShareSound};
use super::display::{gstreamer, primary_mode, watch};
use crate::proto::ScreenMode;

const CAPTURE: &str = "d3d11screencapturesrc";
/// What each encoder is asked for, where it has the setting at all: every
/// frame decodable on arrival, nothing held back to reorder.
const TUNING: [(&str, &str); 5] = [
    ("b-frames", "0"),
    ("bframes", "0"),
    ("low-latency", "true"),
    ("zero-reorder-delay", "true"),
    ("target-usage", "7"),
];
/// Byte stream, one access unit per buffer, SPS and PPS before every
/// keyframe: what the Mac's parser expects.
const TAIL: &str =
    "h264parse config-interval=-1 ! video/x-h264,stream-format=byte-stream,alignment=au \
                    ! appsink name=sink sync=false";
/// The GPU's own encoders take Direct3D 11 textures in NV12, which
/// `d3d11convert` makes from the captured BGRA without leaving the GPU.
const ON_GPU: &str = "d3d11convert ! video/x-raw(memory:D3D11Memory),format=NV12";
/// In the order tried: the vendors' encoders first, Media Foundation (which
/// picks a hardware encoder when there is one) next, the CPU last.
const ENCODERS: [(&str, &str); 5] = [
    ("nvd3d11h264enc", "nvd3d11h264enc name=enc"),
    ("qsvh264enc", "qsvh264enc name=enc"),
    ("amfh264enc", "amfh264enc name=enc"),
    ("mfh264enc", "mfh264enc name=enc"),
    ("x264enc", "x264enc name=enc tune=zerolatency speed-preset=ultrafast"),
];
const PCM: &str = "audio/x-raw,format=S16LE,rate=48000,channels=2,layout=interleaved";
/// 10 ms packets, CELT only: the least delay `opusenc` has, at a bitrate where
/// music sounds like the PCM it replaces.
const OPUS_TUNING: [(&str, &str); 3] = [
    ("bitrate", "128000"),
    ("frame-size", "10"),
    ("audio-type", "restricted-lowdelay"),
];

/// Whether this machine can be viewed. Asked once: it does not change while
/// the daemon runs.
pub fn can_capture() -> bool {
    static CAN: OnceLock<bool> = OnceLock::new();
    *CAN.get_or_init(|| {
        gstreamer()
            && gst::ElementFactory::find(CAPTURE).is_some()
            && gst::ElementFactory::find("h264parse").is_some()
            && encoder().is_ok()
    })
}

/// The screen to send: always the primary monitor.
pub struct Screen {
    mode: ScreenMode,
}

impl ShareScreen for Screen {
    type Encoder = Encoder;

    /// Check everything needed is installed and read the monitor's mode.
    fn prepare() -> Result<Self> {
        if !gstreamer() {
            bail!("install GStreamer from gstreamer.freedesktop.org");
        }
        require(CAPTURE)?;
        require("h264parse")?;
        encoder()?;
        Ok(Self { mode: primary_mode()? })
    }

    fn mode(&self) -> ScreenMode {
        self.mode
    }

    fn encode(&self, slot: Arc<Slot>) -> Result<Encoder> {
        Encoder::start(self, slot)
    }
}

fn require(element: &str) -> Result<()> {
    match gst::ElementFactory::find(element) {
        Some(_) => Ok(()),
        None => bail!("this GStreamer has no {element}; reinstall it with the complete set of plugins"),
    }
}

/// The best H.264 encoder this machine has, as the pipeline after capture.
fn encoder() -> Result<String> {
    let (name, element) = ENCODERS
        .iter()
        .find(|(name, _)| gst::ElementFactory::find(name).is_some())
        .context("no H.264 encoder in this GStreamer")?;
    tracing::debug!("View Screen encodes with {name}");
    Ok(if *name == "x264enc" {
        format!("d3d11download ! videoconvert n-threads=0 ! {element}")
    } else {
        format!("{ON_GPU} ! {element}")
    })
}

/// The screen, encoded and dropped into the slot frame by frame.
pub struct Encoder {
    pipeline: gst::Pipeline,
}

impl Encoder {
    fn start(screen: &Screen, slot: Arc<Slot>) -> Result<Self> {
        let pipeline = launch(&format!(
            "{CAPTURE} show-cursor=true ! video/x-raw(memory:D3D11Memory),framerate={}/1 ! {} ! {TAIL}",
            screen.mode.hz,
            encoder()?
        ))?;
        let enc = pipeline.by_name("enc").context("no encoder")?;
        for (name, value) in TUNING {
            if enc.find_property(name).is_some() {
                enc.set_property_from_str(name, value);
            }
        }
        set_bitrate(&enc, slot.ceiling());
        appsink(&pipeline)?.set_callbacks(frames_into(slot, enc));
        watch(&pipeline);
        pipeline.set_state(gst::State::Playing)?;
        Ok(Self { pipeline })
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

/// Every encoder here counts in kbit/s. Some (`vah264enc`) restart their GOP
/// for a new rate, which costs a keyframe: `Rate` changes it rarely for that.
fn set_bitrate(enc: &gst::Element, bps: u32) {
    if enc.find_property("bitrate").is_some() {
        enc.set_property_from_str("bitrate", &(bps / 1000).to_string());
    }
}

/// Each encoded frame into the slot. A keyframe or a new bitrate asked for (a
/// new receiver, or one that fell behind) is passed to the encoder here, the
/// next time it hands a frame over.
fn frames_into(slot: Arc<Slot>, enc: gst::Element) -> gst_app::AppSinkCallbacks {
    gst_app::AppSinkCallbacks::builder()
        .new_sample(move |sink| {
            let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
            let buffer = sample.buffer().ok_or(gst::FlowError::Error)?;
            let key = !buffer.flags().contains(gst::BufferFlags::DELTA_UNIT);
            let data = buffer.map_readable().map_err(|_| gst::FlowError::Error)?.as_slice().to_vec();
            slot.push(Frame { key, data });
            if let Some(bps) = slot.take_bitrate() {
                set_bitrate(&enc, bps);
            }
            if slot.take_key_request() {
                let ask = gst::Structure::builder("GstForceKeyUnit").field("all-headers", true).build();
                let _ = enc.send_event(gst::event::CustomUpstream::new(ask));
            }
            Ok(gst::FlowSuccess::Ok)
        })
        .build()
}

/// The sound: whatever the default output plays, recorded by WASAPI loopback.
pub struct Sound {
    pipeline: gst::Pipeline,
    /// Whether `chunks` gets Opus packets rather than PCM.
    opus: bool,
}

impl ShareSound for Sound {
    fn is_opus(&self) -> bool {
        self.opus
    }

    /// `chunks` gets one 10 ms Opus packet at a time, or about 10 ms of PCM
    /// without `opusenc`; when it is full, the chunk is dropped rather than
    /// waited for.
    fn start(chunks: tokio::sync::mpsc::Sender<Vec<u8>>) -> Result<Self> {
        if !gstreamer() {
            bail!("GStreamer is not installed");
        }
        require("wasapi2src")?;
        let opus = gst::ElementFactory::find("opusenc").is_some();
        let encode = if opus { " ! opusenc name=opus" } else { "" };
        let pipeline = launch(&format!(
            "wasapi2src loopback=true low-latency=true ! audioconvert ! audioresample ! {PCM}{encode} \
             ! appsink name=sink sync=false"
        ))?;
        if let Some(enc) = pipeline.by_name("opus") {
            for (name, value) in OPUS_TUNING {
                if enc.find_property(name).is_some() {
                    enc.set_property_from_str(name, value);
                }
            }
        }
        appsink(&pipeline)?.set_callbacks(chunks_into(chunks));
        watch(&pipeline);
        pipeline.set_state(gst::State::Playing)?;
        Ok(Self { pipeline, opus })
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

fn chunks_into(chunks: tokio::sync::mpsc::Sender<Vec<u8>>) -> gst_app::AppSinkCallbacks {
    gst_app::AppSinkCallbacks::builder()
        .new_sample(move |sink| {
            let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
            let buffer = sample.buffer().ok_or(gst::FlowError::Error)?;
            // opusenc's OpusHead and OpusTags: the Mac's decoder is set up by
            // the stream's tag instead, and would only fail on them.
            if buffer.flags().contains(gst::BufferFlags::HEADER) {
                return Ok(gst::FlowSuccess::Ok);
            }
            let chunk = buffer.map_readable().map_err(|_| gst::FlowError::Error)?.as_slice().to_vec();
            // Full: the network is behind. A click now beats a delay forever.
            let _ = chunks.try_send(chunk);
            Ok(gst::FlowSuccess::Ok)
        })
        .build()
}

fn launch(description: &str) -> Result<gst::Pipeline> {
    gst::parse::launch(description)?.downcast::<gst::Pipeline>().map_err(|_| anyhow!("not a pipeline"))
}

fn appsink(pipeline: &gst::Pipeline) -> Result<gst_app::AppSink> {
    pipeline
        .by_name("sink")
        .and_then(|e| e.downcast::<gst_app::AppSink>().ok())
        .context("no appsink")
}
