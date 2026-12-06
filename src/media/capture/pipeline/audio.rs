use super::error;
use crate::media::capture::session::CaptureFeed;
use gst::prelude::*;
use gstreamer as gst;
use std::sync::{Arc, atomic::Ordering};

pub(in crate::media::capture) fn audio_pipeline(
    source: gst::Element,
    feed: &CaptureFeed,
) -> Result<gst::Pipeline, String> {
    let sink = gstreamer_app::AppSink::builder()
        .max_buffers(2)
        .drop(true)
        .sync(false)
        .build();
    let level = feed.audio.clone();
    let received = feed.received_audio.clone();
    let tx = feed.audio_tx.clone();
    sink.set_callbacks(
        gstreamer_app::AppSinkCallbacks::builder()
            .new_sample(move |sink| {
                let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                let map = sample
                    .buffer()
                    .ok_or(gst::FlowError::Error)?
                    .map_readable()
                    .map_err(|_| gst::FlowError::Error)?;
                if map.len() > 48_000 * 8 {
                    return Err(gst::FlowError::Error);
                }
                let mut samples = Vec::with_capacity(map.len() / 4);
                let mut sum = 0.0f64;
                let mut count = 0u32;
                for bytes in map.as_slice().as_chunks::<4>().0 {
                    let value = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                    if value.is_finite() {
                        samples.push(value);
                        sum += f64::from(value) * f64::from(value);
                        count += 1;
                    }
                }
                let _ = tx.send(Arc::new(crate::media::AudioFrame {
                    samples,
                    rate: 48_000,
                    channels: 2,
                }));
                received.store(true, Ordering::Relaxed);
                *level.lock().map_err(|_| gst::FlowError::Error)? = if count == 0 {
                    0.0
                } else {
                    (sum / f64::from(count)).sqrt().min(1.0) as f32
                };
                Ok(gst::FlowSuccess::Ok)
            })
            .build(),
    );
    let convert = gst::ElementFactory::make("audioconvert")
        .build()
        .map_err(error)?;
    let resample = gst::ElementFactory::make("audioresample")
        .build()
        .map_err(error)?;
    let caps = gst::Caps::builder("audio/x-raw")
        .field("format", "F32LE")
        .field("rate", 48_000i32)
        .field("channels", 2i32)
        .field("layout", "interleaved")
        .build();
    let filter = gst::ElementFactory::make("capsfilter")
        .property("caps", caps)
        .build()
        .map_err(error)?;
    let pipeline = gst::Pipeline::new();
    let elements = [&source, &convert, &resample, &filter, sink.upcast_ref()];
    pipeline.add_many(elements).map_err(error)?;
    gst::Element::link_many(elements).map_err(error)?;
    Ok(pipeline)
}
