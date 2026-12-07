#[cfg(feature = "rnnoise")]
#[path = "enabled.rs"]
mod imp;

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
