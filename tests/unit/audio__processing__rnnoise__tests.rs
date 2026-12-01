use super::{DenoiseState, FRAME_SIZE};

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
