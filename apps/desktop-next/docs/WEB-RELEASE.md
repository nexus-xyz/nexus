# Release the web app

Use **desktop-next-web** in GitHub Actions to change the app files that the website serves in production.
Each push to main that changes the app moves dev.
The website still supplies the document, sign-in and relays.

## Set up the publisher once

1. Open **Settings > Environments > New environment** in the GitHub repository.
   Create `desktop-next-web-dev` and `desktop-next-web-production`.
   For each, under **Deployment branches and tags**, choose **Selected branches and tags**.
   Add a deployment branch rule for `main` only. Add no tag rule.
2. Under **Settings > Secrets and variables > Actions > Variables**, select **New repository variable**.
   Set `WEB_DEV_HOST` and `WEB_LIVE_HOST` to the existing public file hosts for dev and production.
   Set `WEB_PREVIOUS_HOST` to a separate Vercel subdomain for the previous production release.
   Use host names only, without a scheme or path.
3. Open [Vercel Account Settings > Tokens](https://vercel.com/account/tokens).
   Name the token `desktop-next-web`. Under **Scope**, choose the Nexus team, then only the `nexus-app-web` project.
   Set an expiration and select **Create**.
4. In each GitHub environment, select **Environment secrets > Add environment secret**.
   Save the same value as `DESKTOP_NEXT_WEB_TOKEN`. Keep it out of repository and organization secrets.
   Replace both copies before expiry.

[Vercel documents project access for API tokens](https://vercel.com/docs/accounts/access-tokens).
Its [OIDC provider](https://vercel.com/docs/oidc) gives Vercel workloads access to other services.
The publisher uses the [deployment API](https://vercel.com/docs/deployments) with project access.
Both addresses belong to that project. The credential can change either address.
Restrict both environments before adding it.

## From main to dev

The **desktop-next** workflow does this on each app push.
When its tests, size, flicker and smoke checks are green, the job **website files** builds the site without deployment credentials.
It checks file names and scans the bytes.
A separate job, **website on dev**, uploads the files to an unassigned deployment and checks the file list and every public byte.
It then moves dev and checks again. Without the environment secret, the job reports a skip and changes nothing.
A failure of **website on dev** does not make the run red, because a desktop release needs a green run. Look at the job.
After setup, rerun the skipped push if the app has not changed.

Open the app on dev. Check sign-in, a session, an older tab and sign-out.
Run **desktop-next-daily** on main while the commit is still at the tip, or use its scheduled run.
A later commit with the same app files does not qualify.

## Production and recovery

1. Select **Actions > desktop-next-web > Run workflow** on `main`.
2. Choose `release` and paste the full commit from dev.
   The desktop release plan checks main membership and both the push and daily results for that commit.
3. Check the summary for the old and new deployments.
   The job keeps the old deployment under a previous address before it moves production.
   It reuses the upload on dev. It never builds again.

One run at a time can wait for the addresses. A push to main that arrives while your release still waits behind another run
cancels it. Nothing has moved then: start it again.

To undo the last release, choose `back` on main and leave the commit empty.
The job checks the saved deployment first.
Each move checks the public address against the deployment ID, commit in `build.txt` and every file digest.
Older uploads lack a commit file. The job checks their deployment ID and every file.
If verification fails, the job restores the starting deployment, checks it and fails.
If recovery also fails, use the starting ID in the summary to restore the address in Vercel.
