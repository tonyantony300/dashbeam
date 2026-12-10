---
name: dashbeam-design
description: DashBeam UI rules (tokens, type roles, Gravity UI icons, components, status style). Use before writing or reviewing any DashBeam frontend UI, including restyles and new screens.
---

# DashBeam design rules

The full reference is `DESIGN.md` at the repo root. Read the sections you need before you write
UI; this skill is the checklist.

## Must

- **Tokens through Tailwind, never hex.** Colours: `bg-ground`, `bg-sidebar`, `bg-surface`,
  `bg-raised`, `text-foreground`, `text-foreground-secondary`, `text-foreground-tertiary`, `text-primary-foreground`,
  `border-line`, `border-line-strong`, and status `text-success|info|warning|danger` with
  `bg-*-soft`. Presence dot: `bg-presence`. Dark mode comes from the `.dark` class: never add
  `dark:` colour overrides for design tokens.
- **Type by role**: `text-title` (24/600), `text-heading` (15/600), `text-label` (14/500),
  `text-desc` (13/400, foreground-secondary), `text-caption` (12/500, foreground-tertiary, `tabular-nums`),
  `text-overline` (11/600 uppercase). One role per element; no ad-hoc sizes.
- **Radius**: buttons/chips/inputs `rounded-sm` (8), rows/tiles `rounded-md` (10), inner cards
  `rounded-lg` (14), main cards `rounded-xl` (18). Spacing on the 4px grid.
- **Icons**: `@gravity-ui/icons` only, via the `Icon` wrapper in `components/ds/icon.tsx`
  (sizes xs 12 / sm 16 / md 18 / lg 22, `currentColor`). Map names with the table in DESIGN.md §3.
  `send` = `LocationArrowFill`. Computers `Display`, phones `Smartphone`. No Phosphor in
  redesigned screens, no emoji.
- **Components**: compose pages from `components/ds/*` and the mapped files in DESIGN.md §4
  (Button, IconButton, Badge, Tile, FileType, ListRow, Progress, SectionHeader, StagedChip,
  TargetChip, IncomingCard, MessageBody, Segmented, SettingsGroup, Rail, SectionNav, TabBar). If a
  piece repeats, it is a component. Exact CSS per component: `docs/design/doop-components.css`.
- **Status**: colour only for state and always with a word. Badges: spinner for in progress,
  `CircleCheckFill` for done, `CircleExclamationFill` for failed. Loading/checking = shimmer.
  Speeds = up/down arrow icon in semantic colour (down info, up success).
- **One primary (foreground) button per view**; destructive actions use the danger tone. The send button
  is always labelled "Send".
- **Copy**: one short line per element, sentence case, meta joined with " · ", all strings via
  i18n keys in `frontend/src/locales/en/`.
- **Responsive**: ≥1024 rail + two panes (side panel 320px); 640–1023 rail + stacked; <640
  TabBar at the bottom, padding 16. Build desktop and mobile in the same change.

## Never

- Tinted soft-background alert banners or callouts ("AI-made" look). Use a plain inline status
  line: small icon + one sentence in the status colour.
- Cutting a designed element because the backend lacks it. Build the UI, wire what exists, and
  say what is not wired yet.
- Filled glyphs for active nav (active = raised pill + foreground).
- Per-file-type colours (FileType tags are foreground).

## Review checklist

1. Compared with the Doop frame screenshot at the same size (1280×800 desktop, 390×844 mobile)?
2. Light and dark both checked?
3. Every colour a token, every text a role, every icon Gravity UI?
4. Status = word + colour, loading = shimmer, no banners?
5. Rows are ListRows with aligned trailing lanes (`trail="status"`)?
