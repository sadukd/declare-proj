use std::collections::HashSet;

use bxes::models::domain::{bxes_event_log::BxesEventLog, bxes_value::BxesValue};

use super::Error;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Statistics {
    pub traces: u64,
    pub events: u64,
    pub unique_activities: usize,
    pub unique_variants: usize,
}

/// Count traces and events by multiplicity, identifying activities by event name.
pub fn statistics(log: &BxesEventLog) -> Result<Statistics, Error> {
    let mut result = Statistics::default();
    let mut activities = HashSet::new();
    let mut variants = HashSet::new();
    for variant in &log.variants {
        let count = u64::from(variant.traces_count);
        if count == 0 {
            continue;
        }

        let events = u64::try_from(variant.events.len()).map_err(|_| Error::CountOverflow)?;
        result.traces = result
            .traces
            .checked_add(count)
            .ok_or(Error::CountOverflow)?;
        let weighted_events = events.checked_mul(count).ok_or(Error::CountOverflow)?;
        result.events = result
            .events
            .checked_add(weighted_events)
            .ok_or(Error::CountOverflow)?;

        let mut sequence = Vec::with_capacity(variant.events.len());
        for event in &variant.events {
            let BxesValue::String(name) = event.name.as_ref() else {
                return Err(Error::Upstream(
                    "compute statistics",
                    "bXES event name is not a string".into(),
                ));
            };
            activities.insert(name.as_ref());
            sequence.push(name.as_ref());
        }
        variants.insert(sequence);
    }
    result.unique_activities = activities.len();
    result.unique_variants = variants.len();
    Ok(result)
}
