use serde_json::{Value, json};

/// Keep these limits in step with the desktop's Video tools.
pub fn tool_definitions() -> Vec<Value> {
    let tool = |name: &str, description: &str, properties: Value| {
        json!({"name":name,"description":description,
            "inputSchema":{"type":"object","properties":properties,"additionalProperties":false}})
    };
    let mut status = tool(
        "video_export_status",
        "Check the export id from video_export. Set cancel to true only to stop that export.",
        json!({"id":{"type":"string","minLength":1,"maxLength":128},"cancel":{"type":"boolean"}}),
    );
    status["inputSchema"]["required"] = json!(["id"]);
    vec![
        tool(
            "video_open",
            "Open Video beside this chat. Choose a project by its folder relative to the session and a film by composition id. \
             Only the person can allow playback. After editing files, check video_frames and video_problems on the new revision.",
            json!({"path":{"type":"string","maxLength":1000,"description":"Use an empty string for the session folder."},
                   "composition":{"type":"string","minLength":1,"maxLength":200}}),
        ),
        tool(
            "video_timeline",
            "Read the frame rate, duration, scenes and sounds. Ranges include the first frame and exclude the end. \
             A timeline from playback may be incomplete.",
            json!({}),
        ),
        tool(
            "video_frames",
            "Inspect one numbered image. Give up to 12 exact zero-based frames, or use around for consecutive frames near an edit. \
             With neither, sample the whole film. Use count only for samples. Defaults to six frames, each 480 pixels wide.",
            json!({"frames":{"type":"array","minItems":1,"maxItems":12,"items":{"type":"integer","minimum":0}},
                   "around":{"type":"integer","minimum":0},"count":{"type":"integer","minimum":1,"maximum":12},
                   "width":{"type":"integer","minimum":64,"maximum":1600}}),
        ),
        tool(
            "video_problems",
            "Check the latest build or playback error and its source location. A clean result covers only what has run.",
            json!({}),
        ),
        tool(
            "video_export",
            "When asked, start an MP4 export with the project's Remotion CLI. Poll video_export_status with the returned id for the final path.",
            json!({}),
        ),
        status,
    ]
}
