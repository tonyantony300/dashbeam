# Changelog

One file per release: `<version>.md`, for example `0.7.4.md`. It is the single source of that release's notes:

- compiled into the app: Settings → Changelog lists every file here, and "What's new" shows the installed version's,
- copied into `latest.json` and shown for a pending update,
- placed at the top of the GitHub release body.

## Format

```
---
title: Trusted Devices
date: 2026-09-01
---

## Highlights

- **Area** - What changed, in a sentence.
```

The header is optional. `title` is a short name shown next to the version; `date` is `YYYY-MM-DD`. Only the notes below the header go to `latest.json` and GitHub.

The app renders a small subset of Markdown: headings, bullet and numbered lists, paragraphs, `**bold**`, `` `code` `` and `https://` links. Blockquotes, tables, images, HTML and code fences are rejected by `pnpm validate-version`, which every release workflow runs against every file here.

## Writing an entry

`pnpm release <patch|minor|major|X.Y.Z>` drafts the file from the commits since the last tag, dated today. Rewrite the draft for the people using the app before you commit and tag: say what changed for them, not which commits landed. The notes ship inside the build, so they cannot be corrected after tagging (a later release can still fix an older file).
