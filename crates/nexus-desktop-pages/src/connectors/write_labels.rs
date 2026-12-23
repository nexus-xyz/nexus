//! Display the current operation's summary and exact ID together. Neither determines permission.

use super::*;

fn words(text: &str) -> Vec<&str> {
    text.split(['_', '.', '-', '/', ':'])
        .filter(|part| !part.is_empty())
        .collect()
}

fn verb(word: &str) -> bool {
    matches!(
        word,
        "add"
            | "create"
            | "delete"
            | "remove"
            | "update"
            | "edit"
            | "export"
            | "start"
            | "stop"
            | "run"
            | "cancel"
            | "pause"
            | "resume"
    )
}

fn parts<'a>(name: &str, id: &'a str) -> Vec<&'a str> {
    let prefix = words(name);
    let mut parts = words(id);
    if parts.len() > prefix.len() && parts.starts_with(&prefix) {
        parts.drain(..prefix.len());
    }
    parts
}

pub(super) fn resource<'a>(name: &str, id: &'a str) -> &'a str {
    match parts(name, id).as_slice() {
        [first, second, ..] if verb(first) => second,
        [first, ..] => first,
        [] => id,
    }
}

fn action(name: &str, id: &str) -> String {
    let mut words = parts(name, id);
    if words.len() > 1 && words.last().is_some_and(|word| verb(word)) {
        words.rotate_right(1);
    }
    plain_summary(&words.join(" "))
}

pub(super) struct WriteLabels<'a> {
    name: &'a str,
    summaries: HashMap<&'a str, String>,
}

impl<'a> WriteLabels<'a> {
    pub(super) fn new(name: &'a str, detail: Option<&'a Value>) -> Self {
        let mut summaries = HashMap::new();
        if let Some(detail) = detail {
            let listed = policy::writes(name, detail);
            for item in list(detail, "operations") {
                if let (Some(id), Some(summary)) = (item["name"].as_str(), item["summary"].as_str())
                    && listed.contains(id)
                {
                    let text = plain_summary(summary);
                    if !text.is_empty() {
                        summaries.insert(id, text);
                    }
                }
            }
        }
        Self { name, summaries }
    }

    pub(super) fn title(&self, id: &str) -> String {
        let fallback = action(self.name, id);
        let Some(summary) = self.summaries.get(id) else {
            return fallback;
        };
        let short = summary.trim_end_matches('.');
        if short.chars().count() <= 48 && short != id {
            short.to_owned()
        } else {
            fallback
        }
    }

    pub(super) fn accessible(&self, id: &str) -> String {
        let title = self.title(id);
        match self.summaries.get(id) {
            Some(summary) if summary.trim_end_matches('.') != title && summary != id => {
                format!("{title}. {summary} · {id}")
            }
            _ => format!("{title} · {id}"),
        }
    }

    pub(super) fn lines(&self, id: &str, palette: Palette) -> Div {
        let title = self.title(id);
        let summary = self
            .summaries
            .get(id)
            .filter(|s| s.trim_end_matches('.') != title && *s != id);
        v_flex()
            .min_w_0()
            .gap(px(3.))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(palette.strong)
                    .child(title),
            )
            .children(summary.map(|text| ui::note(text.clone(), palette).text_size(px(12.))))
            .child(div().text_size(px(11.)).text_color(palette.muted).child(id.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn a_conflicting_summary_cannot_describe_a_saved_permission() {
        let detail = json!({"name":"files","operations":[
            {"name":"files_record_delete","effect":"mutate","summary":"Open the record"},
            {"name":"files_record_delete","effect":"read"}
        ]});
        assert_eq!(
            WriteLabels::new("files", Some(&detail)).title("files_record_delete"),
            "Delete record"
        );
    }

    #[test]
    fn grouping_and_labels_agree_on_compound_service_ids_and_verbs() {
        let ids = [
            "cloud_drive_file_create",
            "cloud_drive_export_file",
            "cloud_drive_pull_edit",
        ]
        .map(str::to_owned);
        let grouped = write_groups::groups("cloud-drive", &ids.clone().into_iter().collect());
        assert_eq!(grouped.get("file").map(Vec::len), Some(2));
        assert_eq!(action("cloud-drive", &ids[2]), "Edit pull");
        assert_eq!(action("cloud-drive", "cloud_other_run"), "Run cloud other");
    }

    #[test]
    fn labels_use_the_service_summary_and_never_mix_in_reads() {
        let detail = json!({"name":"files","operations":[
            {"name":"files_record_create","effect":"mutate","summary":"Write: make a new record."},
            {"name":"files_record_delete","effect":"read","summary":"Open a file"},
            {"name":"files_task_run","effect":"mutate","summary":"Queue a task to process all pending requests across every account."}
        ]});
        let labels = WriteLabels::new("files", Some(&detail));
        assert_eq!(labels.title("files_record_create"), "Make a new record");
        assert_eq!(labels.title("files_record_delete"), "Delete record");
        assert_eq!(labels.title("files_task_run"), "Run task");
        assert!(labels.accessible("files_task_run").contains("all pending requests"));
        assert_eq!(labels.title("fileshare_update"), "Update fileshare");
        assert_eq!(
            WriteLabels::new("other", Some(&detail)).title("files_record_create"),
            "Create files record"
        );
    }
}
