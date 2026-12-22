use super::{Usage, UsageCounts, Value};

pub(super) struct Totals([Option<u64>; 4]);

impl Default for Totals {
    fn default() -> Self {
        Self([Some(0); 4])
    }
}

impl Totals {
    pub(super) fn read(&mut self, usage: &Value, settings: UsageCounts) -> Option<Usage> {
        let counts = ["inputTokens", "outputTokens", "cachedReadTokens", "cachedWriteTokens"]
            .map(|key| usage.get(key).and_then(Value::as_u64));
        let counts = if settings.running_total {
            self.difference(counts, settings.input_includes_cached)?
        } else {
            counts
        };
        let [input, output, read, write] = counts.map(|count| count.unwrap_or_default());
        let input_tokens = if settings.input_includes_cached {
            input.saturating_sub(read).saturating_sub(write)
        } else {
            input
        };
        Some(Usage {
            input_tokens,
            output_tokens: output,
            cache_read_tokens: read,
            cache_write_tokens: write,
            // ACP reports no cache lifetime, so these sessions show no warm-cache timer.
            cache_writes: None,
        })
    }

    fn difference(&mut self, counts: [Option<u64>; 4], input_includes_cached: bool) -> Option<[Option<u64>; 4]> {
        let [Some(_), Some(_), ..] = counts else {
            return None;
        };
        let previous = std::mem::replace(&mut self.0, counts);
        let counts = if counts
            .iter()
            .zip(previous)
            .any(|(now, before)| now.zip(before).is_some_and(|(now, before)| now < before))
        {
            counts
        } else {
            if !input_includes_cached {
                self.0 = std::array::from_fn(|i| counts[i].or(previous[i]));
            }
            // A missing cache count leaves its tokens in input. Its next report establishes a new baseline.
            std::array::from_fn(|i| counts[i].zip(previous[i]).map(|(now, before)| now - before))
        };
        counts.iter().flatten().any(|count| *count > 0).then_some(counts)
    }
}
