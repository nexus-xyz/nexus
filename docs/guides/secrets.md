# Sharing secrets with coding agents

Use this guide to share a credential with a coding agent in Nexus Desktop and remove its file later.
Only share a credential if you trust the agent and the computer that runs it.

## Answer a request

Ask the agent to use `request_secret`. Never paste a secret into chat.
For a remote session, keep Desktop open to answer the request.

1. Check the card that replaces the message box. It shows the agent, the secret name and why the agent needs it.
2. Select **Decline** to refuse the request. Nexus creates no file.
3. To approve instead, paste the value into the masked field and select **Provide**.

The agent waits up to 10 minutes for your answer.
Nexus writes the value to a temporary file on the computer that runs the agent.
For a remote session, Desktop sends the value to the server.
The tool returns the file path and a grant ID. The agent can run commands that read the file.

## Check or remove a secret

Select the key icon in the session header to open **Active secrets**.
Check the time left beside each name.
Select **Revoke** to remove one file.
When several secrets appear, select **Revoke all** to remove all the listed files.
If removal fails, retry from the same menu.

![Active secrets shows 15 minutes left for STAGING_API_KEY and DATABASE_URL, a Revoke button for each and Revoke all.](../assets/active-secrets.png)

The agent can call `release_secret` with the grant ID when it finishes using the file.
Otherwise, Nexus removes the file 15 minutes after creation or when the run ends, whichever comes first.
Ordinary turns in the same run do not remove the file or reset the timer.
Reconnecting Desktop to the same running service preserves the original timer.
If you stop the run and restart the agent, it must ask again.

Deleting the file cannot erase copies that commands already made or invalidate the credential.
To disable the credential itself, revoke or rotate it with the service that issued it.
