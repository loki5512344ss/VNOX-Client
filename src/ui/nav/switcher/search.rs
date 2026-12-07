use super::{SwitchCandidate, SwitchTarget};

fn score(label: &str, query: &str) -> Option<usize> {
    let label = label.to_lowercase();
    if label == query {
        return Some(0);
    }
    if label.contains(query) {
        return Some(1);
    }
    let mut remaining = label.chars();
    query
        .chars()
        .all(|wanted| remaining.by_ref().any(|c| c == wanted))
        .then_some(2)
}

pub(crate) fn search(
    candidates: &[SwitchCandidate],
    recent: &[String],
    query: &str,
) -> Vec<SwitchCandidate> {
    let query = query.trim();
    if query.is_empty() {
        let mut result = Vec::new();
        for key in recent {
            if result.len() >= 6 {
                break;
            }
            if let Some(item) = candidates.iter().find(|c| &c.key == key)
                && !result.iter().any(|c: &SwitchCandidate| c.key == item.key)
                && !matches!(
                    item.target,
                    SwitchTarget::Settings | SwitchTarget::ConnectNode | SwitchTarget::Friends
                )
            {
                result.push(item.clone());
            }
        }
        result.extend(
            candidates
                .iter()
                .filter(|c| {
                    matches!(
                        c.target,
                        SwitchTarget::Settings | SwitchTarget::ConnectNode | SwitchTarget::Friends
                    )
                })
                .cloned(),
        );
        return result;
    }
    let prefix = query
        .chars()
        .next()
        .filter(|c| matches!(c, '#' | '@' | '>'));
    let query = if prefix.is_some() { &query[1..] } else { query }
        .trim()
        .to_lowercase();
    let mut matches: Vec<_> = candidates
        .iter()
        .filter(|c| match prefix {
            Some('#') => matches!(c.target, SwitchTarget::Channel { .. }),
            Some('@') => matches!(c.target, SwitchTarget::Dm(_) | SwitchTarget::Person(_)),
            Some('>') => matches!(
                c.target,
                SwitchTarget::Settings | SwitchTarget::ConnectNode | SwitchTarget::Friends
            ),
            _ => true,
        })
        .filter_map(|c| score(&c.label, &query).map(|score| (score, c)))
        .collect();
    matches.sort_by_key(|(score, _)| *score);
    matches.into_iter().map(|(_, c)| c.clone()).collect()
}

pub(crate) fn moved_selection(current: usize, delta: i32, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    ((current.min(len - 1) as i128 + i128::from(delta)).rem_euclid(len as i128)) as usize
}
