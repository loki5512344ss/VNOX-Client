use super::{Peer, Signal, error};
use gst::prelude::*;
use gstreamer as gst;
use gstreamer_webrtc as rtc;
use std::sync::mpsc;

impl Peer {
    /// Create an SDP offer only after the gateway authorizes a viewer subscription.
    pub fn offer(&self) {
        create_description(&self.rtc, true, self.signal_sender());
    }
    fn signal_sender(&self) -> mpsc::SyncSender<Signal> {
        self.tx.clone()
    }
    pub fn apply_offer(&mut self, sdp: &str) -> Result<(), String> {
        self.set_description(sdp, true)?;
        create_description(&self.rtc, false, self.signal_sender());
        Ok(())
    }
    pub fn apply_answer(&mut self, sdp: &str) -> Result<(), String> {
        self.set_description(sdp, false)
    }
    fn set_description(&mut self, text: &str, offer: bool) -> Result<(), String> {
        if text.len() > 65_536 {
            return Err("SDP exceeds limit".into());
        }
        let sdp = gstreamer_sdp::SDPMessage::parse_buffer(text.as_bytes()).map_err(error)?;
        let description = rtc::WebRTCSessionDescription::new(
            if offer {
                rtc::WebRTCSDPType::Offer
            } else {
                rtc::WebRTCSDPType::Answer
            },
            sdp,
        );
        let promise = gst::Promise::new();
        self.rtc
            .emit_by_name::<()>("set-remote-description", &[&description, &promise]);
        if promise.wait() != gst::PromiseResult::Replied {
            return Err("Remote SDP was rejected".into());
        }
        if let Some(reply) = promise.get_reply()
            && reply.has_field("error")
        {
            return Err("Remote SDP was rejected".into());
        }
        self.remote_set = true;
        for (mline, candidate) in self.pending_ice.drain(..) {
            self.rtc
                .emit_by_name::<()>("add-ice-candidate", &[&mline, &candidate]);
        }
        Ok(())
    }
    pub fn add_ice(&mut self, mline: u32, candidate: &str) -> Result<(), String> {
        if mline > 2 || candidate.len() > 2048 || self.pending_ice.len() >= 64 {
            return Err("ICE candidate exceeds limit".into());
        }
        if self.remote_set {
            self.rtc
                .emit_by_name::<()>("add-ice-candidate", &[&mline, &candidate]);
        } else {
            self.pending_ice.push((mline, candidate.into()));
        }
        Ok(())
    }
}

fn create_description(webrtc: &gst::Element, offer: bool, tx: mpsc::SyncSender<Signal>) {
    let weak = webrtc.downgrade();
    let promise = gst::Promise::with_change_func(move |reply| {
        let result = (|| {
            let reply = reply
                .map_err(|e| format!("SDP promise failed: {e:?}"))?
                .ok_or("No SDP reply")?;
            let description = reply
                .get::<rtc::WebRTCSessionDescription>(if offer { "offer" } else { "answer" })
                .map_err(error)?;
            let webrtc = weak.upgrade().ok_or("WebRTC peer closed")?;
            webrtc.emit_by_name::<()>(
                "set-local-description",
                &[&description, &None::<gst::Promise>],
            );
            let text = description.sdp().as_text().map_err(error)?;
            Ok::<_, String>(if offer {
                Signal::Offer(text)
            } else {
                Signal::Answer(text)
            })
        })();
        let _ = tx.try_send(result.unwrap_or_else(Signal::Error));
    });
    webrtc.emit_by_name::<()>(
        if offer {
            "create-offer"
        } else {
            "create-answer"
        },
        &[&None::<gst::Structure>, &promise],
    );
}
