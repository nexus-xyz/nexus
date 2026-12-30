//! Video runs only in a local app. No version 1 or headless fallback can play a project.

use super::*;

impl AppRelay {
    pub(super) fn offers_video(&self) -> bool {
        self.server
            .get()
            .and_then(|(weak, _)| weak.upgrade())
            .is_some_and(|server| server.local.is_some() && !server.on_cloud())
            && self.hub.v2.offers(&Feature::Video)
    }

    pub(crate) fn granted_video(&self, session: &str) -> bool {
        lock(&self.grants).has_video(session)
    }

    pub(super) fn video_in_app(&self, grant: &Grant, message: &Value, stream: &TcpStream) -> Value {
        const GONE: &str = "Open Nexus on this computer and retry the Video tool.";
        let Some((server, runtime)) = self
            .server
            .get()
            .and_then(|(weak, runtime)| Some((weak.upgrade()?, runtime)))
        else {
            return relayed(message, Err(GONE.into()));
        };
        let ask = |command: String, args: Value| async move {
            if !self.offers_video() {
                return Err(GONE.to_owned());
            }
            let ask = UiAsk {
                id: format!("ui_{}", uuid::Uuid::now_v7().simple()),
                feature: video_routing::FEATURE.into(),
                summary: command.clone(),
                command,
                args,
            };
            // Each call owns its connection. Closing it withdraws just this question in the app.
            let socket = stream.try_clone().map_err(|_| GONE.to_owned())?;
            socket.set_nonblocking(true).map_err(|_| GONE.to_owned())?;
            let socket = tokio::net::TcpStream::from_std(socket).map_err(|_| GONE.to_owned())?;
            let mut byte = [0];
            let answer = tokio::select! {
                biased;
                _ = socket.peek(&mut byte) => Err(Unanswered::Ended),
                answer = self.hub.v2.ask(server.api.workbench(), &grant.thread, ask, video_routing::WAIT) => answer,
            };
            drop(socket);
            stream.set_nonblocking(false).map_err(|_| GONE.to_owned())?;
            answer.map_err(|why| match why {
                Unanswered::Failed(why) | Unanswered::Refused(why) => why,
                Unanswered::Denied => "Wait for the person to allow playback in Video.".to_owned(),
                Unanswered::Unavailable => GONE.to_owned(),
                Unanswered::Ended => "Start a new turn before using Video.".to_owned(),
            })
        };
        runtime.block_on(video_routing::handle(message, crate::VERSION, ask))
    }
}
