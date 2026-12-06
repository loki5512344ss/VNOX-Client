use super::{AudioTrack, Peer, RemoteFeed, Tracks, error};
use crate::media::{AudioFrame, VideoFrame};
use gst::prelude::*;
use gstreamer as gst;
use gstreamer_webrtc as rtc;
use std::sync::{Arc, atomic::Ordering};

impl Peer {
    pub fn push_video(&self, frame: &VideoFrame) -> Result<(), String> {
        frame.validate()?;
        let source = self.video.as_ref().ok_or("Peer does not publish video")?;
        source.set_caps(Some(
            &gst::Caps::builder("video/x-raw")
                .field("format", "RGBA")
                .field("width", frame.width as i32)
                .field("height", frame.height as i32)
                .field("framerate", gst::Fraction::new(30, 1))
                .build(),
        ));
        source
            .push_buffer(gst::Buffer::from_mut_slice(frame.rgba.clone()))
            .map_err(error)?;
        Ok(())
    }
    pub fn push_audio(&self, track: AudioTrack, frame: &AudioFrame) -> Result<(), String> {
        frame.validate()?;
        let source = match track {
            AudioTrack::Application => &self.app,
            AudioTrack::Microphone => &self.mic,
        }
        .as_ref()
        .ok_or("Audio track was not explicitly enabled")?;
        source.set_caps(Some(
            &gst::Caps::builder("audio/x-raw")
                .field("format", "F32LE")
                .field("layout", "interleaved")
                .field("rate", frame.rate as i32)
                .field("channels", i32::from(frame.channels))
                .build(),
        ));
        let bytes: Vec<u8> = frame
            .samples
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect();
        let clock = match track {
            AudioTrack::Application => &self.app_time,
            AudioTrack::Microphone => &self.mic_time,
        };
        let mut next = clock
            .lock()
            .map_err(|_| "Audio timestamp clock unavailable")?;
        let pts = next.unwrap_or_else(|| {
            self.pipeline
                .current_running_time()
                .map(|time| time.nseconds())
                .unwrap_or(0)
        });
        let duration = (frame.samples.len() as u64 / u64::from(frame.channels)) * 1_000_000_000
            / u64::from(frame.rate);
        let mut buffer = gst::Buffer::from_mut_slice(bytes);
        if let Some(buffer) = buffer.get_mut() {
            buffer.set_pts(gst::ClockTime::from_nseconds(pts));
            buffer.set_duration(gst::ClockTime::from_nseconds(duration));
        }
        *next = Some(pts.saturating_add(duration));
        source.push_buffer(buffer).map_err(error)?;
        Ok(())
    }
}

pub(super) fn add_sender(
    pipeline: &gst::Pipeline,
    rtc: &gst::Element,
    payload: i32,
    msid: &str,
    video: bool,
) -> Result<gstreamer_app::AppSrc, String> {
    let description = if video {
        format!(
            "appsrc name=source is-live=true format=time do-timestamp=true block=false max-bytes=8388608 leaky-type=downstream ! queue max-size-buffers=2 leaky=downstream ! videoconvert ! vp8enc deadline=1 cpu-used=8 target-bitrate=1500000 keyframe-max-dist=60 ! rtpvp8pay pt={payload} ! capsfilter caps=\"application/x-rtp,media=video,encoding-name=VP8,payload={payload},clock-rate=90000\""
        )
    } else {
        format!(
            "appsrc name=source is-live=true format=time do-timestamp=true block=false max-bytes=384000 leaky-type=downstream ! queue max-size-buffers=8 leaky=downstream ! audioconvert ! audioresample ! opusenc bitrate=64000 ! rtpopuspay pt={payload} ! capsfilter caps=\"application/x-rtp,media=audio,encoding-name=OPUS,payload={payload},clock-rate=48000\""
        )
    };
    let bin = gst::parse::bin_from_description(&description, true).map_err(error)?;
    let source = bin
        .by_name("source")
        .ok_or("Missing media appsrc")?
        .downcast::<gstreamer_app::AppSrc>()
        .map_err(|_| "Wrong media source type")?;
    pipeline.add(&bin).map_err(error)?;
    let src = bin.static_pad("src").ok_or("Missing RTP source pad")?;
    let sink = rtc
        .request_pad_simple("sink_%u")
        .ok_or("WebRTC refused a media track")?;
    sink.set_property("msid", msid);
    let transceiver = sink.property::<rtc::WebRTCRTPTransceiver>("transceiver");
    transceiver.set_property("direction", rtc::WebRTCRTPTransceiverDirection::Sendonly);
    src.link(&sink).map_err(error)?;
    Ok(source)
}

pub(super) fn receive(
    pipeline: &gst::Pipeline,
    pad: &gst::Pad,
    feed: &RemoteFeed,
    tracks: Tracks,
) -> Result<(), String> {
    let caps = pad.current_caps().ok_or("Incoming track has no caps")?;
    let payload = caps
        .structure(0)
        .ok_or("Incoming track has no format")?
        .get::<i32>("payload")
        .map_err(error)?;
    let video = payload == 96;
    if !(video || payload == 97 && tracks.application_audio || payload == 98 && tracks.microphone) {
        return Err("Unannounced remote track rejected".into());
    }
    let description = if video {
        "queue max-size-buffers=2 leaky=downstream ! rtpvp8depay ! vp8dec ! videoconvert ! video/x-raw,format=RGBA,width=[1,1920],height=[1,1080] ! appsink name=sink sync=false max-buffers=1 drop=true"
    } else {
        "queue max-size-buffers=8 leaky=downstream ! rtpopusdepay ! opusdec ! audioconvert ! audioresample ! audio/x-raw,format=F32LE,layout=interleaved,rate=48000,channels=2 ! appsink name=sink sync=false max-buffers=4 drop=true"
    };
    let bin = gst::parse::bin_from_description(description, true).map_err(error)?;
    let sink = bin
        .by_name("sink")
        .ok_or("Remote sink missing")?
        .downcast::<gstreamer_app::AppSink>()
        .map_err(|_| "Wrong remote sink")?;
    let feed = feed.clone();
    sink.set_callbacks(
        gstreamer_app::AppSinkCallbacks::builder()
            .new_sample(move |sink| {
                let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                if video {
                    let frame = crate::media::capture::copy_video(&sample)
                        .map_err(|_| gst::FlowError::Error)?;
                    *feed.video.lock().map_err(|_| gst::FlowError::Error)? = Some(Arc::new(frame));
                    feed.video_frames.fetch_add(1, Ordering::Relaxed);
                } else {
                    let map = sample
                        .buffer()
                        .ok_or(gst::FlowError::Error)?
                        .map_readable()
                        .map_err(|_| gst::FlowError::Error)?;
                    if map.len() > 384000 {
                        return Err(gst::FlowError::Error);
                    }
                    let samples: Vec<f32> = map
                        .as_slice()
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|bytes| f32::from_le_bytes(*bytes))
                        .collect();
                    let count = samples.len() as u64;
                    let frame = AudioFrame {
                        samples,
                        rate: 48000,
                        channels: 2,
                    };
                    frame.validate().map_err(|_| gst::FlowError::Error)?;
                    let (queue, received) = if payload == 97 {
                        (&feed.app, &feed.application_samples)
                    } else {
                        (&feed.mic, &feed.microphone_samples)
                    };
                    let mut queue = queue.lock().map_err(|_| gst::FlowError::Error)?;
                    if queue.len() == 8 {
                        queue.pop_front();
                    }
                    queue.push_back(frame);
                    received.fetch_add(count, Ordering::Relaxed);
                }
                Ok(gst::FlowSuccess::Ok)
            })
            .build(),
    );
    pipeline.add(&bin).map_err(error)?;
    bin.sync_state_with_parent().map_err(error)?;
    pad.link(&bin.static_pad("sink").ok_or("Missing remote RTP sink")?)
        .map_err(error)?;
    Ok(())
}
