# Channels

Open Channels to read conversations, reply in a thread, or send a direct message.
Unread puts mentions and direct messages first. Threads lists recent conversations.
Drafts takes you back to the message box where you left your text or attachment.

## Ask Nexus

1. Type `@nexus` in a channel or choose **Ask Nexus in thread**.
2. Choose a model and effort from the message box. You can also type `/model` or `/effort` on its own.
3. Choose an option. The command stays out of the conversation.
4. Write your question after `@nexus` and send it. Complete the private sign-in step if the app asks.

The first request uses the starter’s connected plan. The service must offer that plan for the channel.
Everyone with access to the thread can read its answers, including earlier ones.
Only the starter can send a follow-up to that session. Choose **Reply to Nexus** or type `@nexus` again.
A reply without a mention stays in the conversation.

The session and its child sessions stay out of personal lists.
**Retry answer** checks delivery again. It does not send another question.

## View an attachment

Choose a picture to fill the window. Zoom in to read small text.
Use the arrow keys to move between attachments. Press Escape to return to your draft.
Choose **Play** on a video to watch it. Use **Download** to save a file.

The app checks the file format and size before it displays media. The limit is 4 MiB per attachment.
Playback also depends on the codecs that your browser or desktop supports.

## Check a change

Run these commands from `apps/desktop-next`. Use the sample workspace for automated tests.

- Run `npm run dev:fake -- channels` for the desktop app.
- Run `npm run dev:web` and open `/?world=channels#/channel/general` for the browser.
- Run `npm run shots channels` to exercise the views in both themes.
- Run `npm run check` to check the code and app performance.

The sample service simulates an answer and a follow-up. It cannot measure production latency or plan usage.
