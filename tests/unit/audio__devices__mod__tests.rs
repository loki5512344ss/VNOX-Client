
use super::{DeviceEntry, DeviceLists};

#[test]
fn picker_labels_start_with_the_system_default() {
    let lists = DeviceLists {
        input: vec![DeviceEntry {
            id: "sysdefault:CARD=PCH".into(),
            label: "HDA Intel PCH".into(),
        }],
        output: Vec::new(),
    };
    assert_eq!(
        lists.input_labels(),
        vec!["System default", "HDA Intel PCH"]
    );
    assert_eq!(lists.output_labels(), vec!["System default"]);
}
