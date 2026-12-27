use std::collections::{HashMap, HashSet};

use lapcraft_storage::LapSummary;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LibrarySort {
    #[default]
    Newest,
    Fastest,
    Track,
    Event,
}

impl LibrarySort {
    pub const ALL: [Self; 4] = [Self::Newest, Self::Fastest, Self::Track, Self::Event];

    pub fn label(self) -> &'static str {
        match self {
            Self::Newest => "Newest",
            Self::Fastest => "Fastest",
            Self::Track => "Track",
            Self::Event => "Event",
        }
    }
}

pub fn sort_summaries(summaries: &[LapSummary], sort: LibrarySort) -> Vec<LapSummary> {
    let mut sorted = summaries.to_vec();
    match sort {
        LibrarySort::Newest => sorted.sort_by(|left, right| right.created_at.cmp(&left.created_at)),
        LibrarySort::Fastest => sorted.sort_by_key(|lap| lap.lap_time_ms),
        LibrarySort::Track => sorted.sort_by(|left, right| {
            left.track_label
                .cmp(&right.track_label)
                .then_with(|| left.lap_time_ms.cmp(&right.lap_time_ms))
        }),
        LibrarySort::Event => sorted.sort_by(|left, right| {
            let left_label = left.event.as_ref().map_or("", |event| event.label.as_str());
            let right_label = right
                .event
                .as_ref()
                .map_or("", |event| event.label.as_str());
            left_label
                .cmp(right_label)
                .then_with(|| left.created_at.cmp(&right.created_at))
        }),
    }
    sorted
}

pub fn fastest_per_track(summaries: &[LapSummary]) -> HashSet<String> {
    let mut fastest: HashMap<String, &LapSummary> = HashMap::new();
    for summary in summaries {
        let key = summary.track_key();
        let replace = fastest.get(&key).is_none_or(|previous| {
            summary.lap_time_ms < previous.lap_time_ms
                || (summary.lap_time_ms == previous.lap_time_ms
                    && summary.created_at < previous.created_at)
        });
        if replace {
            fastest.insert(key, summary);
        }
    }
    fastest
        .into_values()
        .map(|summary| summary.lap_id.clone())
        .collect()
}
