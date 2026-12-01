pub(crate) fn catalogue_sources() -> Vec<&'static str> {
    let mut all = super::KNOWN_ERRORS.to_vec();
    all.push(super::SERVER_RETURNED);
    all.push(super::PROCESSING_FAILED);
    all
}
