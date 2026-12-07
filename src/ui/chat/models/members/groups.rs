//! Shared grouping for the client and its native preview.
use super::MemberItem;

pub(crate) fn bucket(member: &MemberItem) -> String {
    if !member.role_name.trim().is_empty() {
        return format!("role:{}", member.role_name);
    }
    match member.presence.as_str() {
        "online" | "idle" | "dnd" => "online",
        "offline" => "offline",
        _ => "",
    }
    .into()
}

pub(crate) fn groups(members: &[MemberItem]) -> Vec<String> {
    let mut roles: Vec<_> = members
        .iter()
        .map(bucket)
        .filter(|g| g.starts_with("role:"))
        .collect();
    roles.sort();
    roles.dedup();
    roles.extend(["online".into(), "offline".into(), String::new()]);
    roles
}
