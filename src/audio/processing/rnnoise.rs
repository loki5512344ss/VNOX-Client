#[cfg(feature = "rnnoise")]
mod imp {
    use anyhow::Result;

    const FRAME_SIZE: usize = nnnoiseless::DenoiseState::FRAME_SIZE;

    pub struct DenoiseState {
        inner: Box<nnnoiseless::DenoiseState<'static>>,
        out_buf: Vec<f32>,
    }

    impl DenoiseState {
        pub fn new() -> Result<Self> {
            let inner = nnnoiseless::DenoiseState::new();
            Ok(Self {
                inner,
                out_buf: vec![0.0; FRAME_SIZE],
            })
        }

        pub fn process(&mut self, pcm: &mut [f32]) {
            for chunk in pcm.as_chunks_mut::<FRAME_SIZE>().0 {
                let input: [f32; FRAME_SIZE] = std::array::from_fn(|index| chunk[index] * 32768.0);
                self.inner.process_frame(&mut self.out_buf, &input);
                for (out, &denoised) in chunk.iter_mut().zip(self.out_buf.iter()) {
                    *out = (denoised / 32768.0).clamp(-1.0, 1.0);
                }
            }
        }
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn repeated_frames_keep_scratch_storage_and_finite_normalized_output() {
            let mut state = DenoiseState::new().unwrap();
            let scratch = state.out_buf.as_ptr();
            for index in 0..32 {
                let mut frame = std::array::from_fn::<_, FRAME_SIZE, _>(|sample| {
                    ((sample + index * FRAME_SIZE) as f32 * 0.03).sin() * 0.2
                });
                state.process(&mut frame);
                assert!(
                    frame
                        .iter()
                        .all(|sample| sample.is_finite() && sample.abs() <= 1.0)
                );
                assert_eq!(state.out_buf.as_ptr(), scratch);
                assert_eq!(state.out_buf.len(), FRAME_SIZE);
            }
        }
    }
}

#[cfg(not(feature = "rnnoise"))]
mod imp {
    pub struct DenoiseState;

    impl DenoiseState {
        pub fn new() -> anyhow::Result<Self> {
            Ok(Self)
        }

        pub fn process(&mut self, _pcm: &mut [f32]) {}
    }
}

pub use imp::DenoiseState;
