# Skills

A skill is a `SKILL.md` file: YAML front matter with a `name` and a `description`, then instructions for an agent.
A person keeps their skills in Nexus, in versions that never change.
Read this page when the person asks about skills, or asks you to use one.

## A person's own skills

```sh
nexus skills                                  # the person's skills
nexus skills create release-notes             # write a new one in their editor
nexus skills import ./pdf-processing          # add a SKILL.md, or a folder that holds one
nexus skills import ./pdf-processing --update # write a new version of one they have
nexus skills export pdf-processing --out skills
nexus skills delete pdf-processing --yes
```

- A skill belongs to the person, not to an organization. Nobody else can read it.
- A name is 1 to 64 characters: `a-z`, `0-9` and single hyphens. A description is at most 1,024 characters.
- A file holds at most 1 MiB. A person keeps at most 200 skills, and a skill at most 500 versions.
- `import` sends only the `SKILL.md`. It names the other files of the folder and leaves them.

## In Nexus Desktop

Open Settings › Skills under Tools for your own skills.

- Choose **New skill** or **Import a file**. Review the text before you save it.
  Import accepts up to 1 MiB of UTF-8 text.
- Open a skill and select a version to read it. Choose **Export** from its menu to save that version as `SKILL.md`.
- **Edit** starts from the selected version. **Save next version** checks that nobody saved another version since you started editing.
  If the save fails, copy your draft before you cancel.
- **Delete** asks you to confirm before it removes every version.
- To share a version in a company organization, select it and choose **Add to the library** from the menu.
  Pick the organization or one of your teams. You can add a note. Later edits need a new request.

Open the organization's Settings › Skills under Resources.

- **Library** lists approved versions. You can read or export them, but not edit them.
- **Requests** shows your requests or those you can review. Filter by state or choose **Show more**.
  An Inbox notification can open one request or a list.
- Read the full file or compare it with the previous approved version. Desktop shows hidden characters as codes.
  Check warnings about names that look like other skills.
- You cannot approve your own request. To reject a request, give a reason. Confirm your decision.
- You can withdraw your own pending request. Approvers can withdraw one approved version or all approved versions.
  Sessions that already use a withdrawn version keep it.

## The skill library

- A person asks to promote a skill to their organization or to a team they are in.
- The request is held until an approver who is not the author approves it. An approver is an owner, an admin or a team lead.
- An approved version joins the library of that organization or team.

```sh
nexus skills promote pdf-processing --to team/web --note "Used by the web team"
nexus skills promotions          # the requests the person can see
nexus skills approve <id>        # approvers; it needs their sign-in, not an API key
nexus skills refuse <id> --reason "Needs a test"
nexus skills library             # the skills approved for the person to load
```

## Where skills load

| Place | How |
| --- | --- |
| {{skills_launchers}} | The launcher writes the person's skills and the library's into the agent's skills folder. `--no-skills` skips it |
| Nexus chat | The chat lists them and loads the one it needs |

## You and skills

- You do not load skills by yourself. You have no skill tool.
- When the person asks you to use one, export it and read it:

```sh
nexus skills export pdf-processing --out .nexus/skills
```

Then read `.nexus/skills/pdf-processing/SKILL.md` and follow it. Say that you wrote that folder into the workspace.
