//! Generated LNEx protobuf messages, shared verbatim with the gateway schema.
include!(concat!(env!("OUT_DIR"), "/lnex.rs"));

pub fn encode(message: &impl prost::Message) -> anyhow::Result<Vec<u8>> {
    Ok(message.encode_to_vec())
}
pub fn decode<T: prost::Message + Default>(bytes: &[u8]) -> anyhow::Result<T> {
    Ok(T::decode(bytes)?)
}
