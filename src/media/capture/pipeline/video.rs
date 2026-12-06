use super::error;
use crate::media::capture::session::CaptureFeed;
use crate::media::{CaptureOptions, VideoFrame};
use gst::prelude::*;
use gstreamer as gst;
use std::sync::Arc;

pub(in crate::media::capture) fn video_pipeline(
    source: gst::Element,
    feed: &CaptureFeed,
    options: CaptureOptions,
) -> Result<gst::Pipeline, String> {
    let sink = gstreamer_app::AppSink::builder()
        .max_buffers(1)
        .drop(true)
        .sync(false)
        .build();
    let latest = feed.video.clone();
    let tx = feed.video_tx.clone();
    sink.set_callbacks(
        gstreamer_app::AppSinkCallbacks::builder()
            .new_sample(move |sink| {
                let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                let frame = Arc::new(copy_video(&sample).map_err(|_| gst::FlowError::Error)?);
                let _ = tx.send(frame.clone());
                *latest.lock().map_err(|_| gst::FlowError::Error)? = Some(frame);
                Ok(gst::FlowSuccess::Ok)
            })
            .build(),
    );
    let convert = gst::ElementFactory::make("videoconvert")
        .build()
        .map_err(error)?;
    let scale = gst::ElementFactory::make("videoscale")
        .build()
        .map_err(error)?;
    let rate = gst::ElementFactory::make("videorate")
        .property("drop-only", true)
        .build()
        .map_err(error)?;
    let caps: gst::Caps = format!(
        "video/x-raw,format=RGBA,width=[1,{}],height=[1,{}],framerate=[1/1,{}/1]",
        options.max_width, options.max_height, options.max_fps
    )
    .parse()
    .map_err(error)?;
    let filter = gst::ElementFactory::make("capsfilter")
        .property("caps", caps)
        .build()
        .map_err(error)?;
    let pipeline = gst::Pipeline::new();
    let elements = [&source, &convert, &scale, &rate, &filter, sink.upcast_ref()];
    pipeline.add_many(elements).map_err(error)?;
    gst::Element::link_many(elements).map_err(error)?;
    Ok(pipeline)
}

pub(in crate::media) fn copy_video(sample: &gst::Sample) -> Result<VideoFrame, String> {
    let caps = sample.caps().ok_or("Missing video caps")?;
    let info = gstreamer_video::VideoInfo::from_caps(caps).map_err(error)?;
    if info.format() != gstreamer_video::VideoFormat::Rgba
        || info.width() > 1920
        || info.height() > 1080
    {
        return Err("Unbounded or invalid video frame".into());
    }
    let buffer = sample.buffer().ok_or("Missing video buffer")?;
    let frame =
        gstreamer_video::VideoFrameRef::from_buffer_ref_readable(buffer, &info).map_err(error)?;
    use gstreamer_video::prelude::VideoFrameExt;
    let stride = usize::try_from(frame.plane_stride()[0]).map_err(error)?;
    let bytes = frame.plane_data(0).map_err(error)?;
    let width = info.width() as usize * 4;
    let height = info.height() as usize;
    if stride < width
        || bytes.len()
            < stride
                .saturating_mul(height.saturating_sub(1))
                .saturating_add(width)
    {
        return Err("Invalid video stride".into());
    }
    let mut rgba = Vec::with_capacity(width * height);
    for row in 0..height {
        rgba.extend_from_slice(&bytes[row * stride..row * stride + width]);
    }
    let result = VideoFrame {
        width: info.width(),
        height: info.height(),
        rgba,
        timestamp_ns: buffer.pts().map(|v| v.nseconds()),
    };
    result.validate()?;
    Ok(result)
}
