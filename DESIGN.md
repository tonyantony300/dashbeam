# DashBeam design system

The single reference for how DashBeam's UI looks and is built. It is the code-side copy of the
Doop canvas **"DashBeam — desktop redesign"** (https://doop.design/c/Y7rvzKe9dC): its tokens, its
style guide `redesign-dashbeam-desktop`, its component system and the **Design system** page.
When this file and the canvas disagree, the canvas wins; update this file in the same change.

Related files:

- `docs/design/doop-components.css` – the canvas components' exact CSS (reference, not imported).
- `docs/design/doop-frame-layouts.css` – page-level CSS from the key frames (reference).
- `.claude/skills/dashbeam-design` – the rules below, condensed for agents.
- `.claude/skills/build-from-doop-frame` – the workflow for turning a Doop frame into a page.

---

## 1. Principles

1. **Say less.** One line of copy per element. Icons plus short labels; detail goes in a tooltip
   or a badge. Empty states are an icon, a 3–5 word title and one action.
2. **Neutral foreground on light ground, colour means state.** The brand is neutral. Colour only carries status, and it
   is always paired with a word: success = online / sent / saved / trusted / on; info = in
   progress / incoming; warning = relayed / needs attention; danger = failed / stop. The primary
   action is foreground, never a hue.
3. **Hierarchy by role.** Six text roles (below). Never two roles at one size and weight.
4. **Plain status.** No tinted, soft-background alert banners: they read as "AI-made". Use a plain
   inline status line (icon + one short sentence in the status colour) or a Badge. Loading and
   checking states use a **shimmer**, not a spinner block or skeleton slab. Speeds always show an
   **up/down arrow icon** in semantic colour (down = info, up = success), never a text arrow.
5. **Don't cut the design down.** If a designed control has no backend yet, build the UI and wire
   what exists; do not drop the designed element without asking.

## 2. Tokens

Values per theme. Dark mode is the `.dark` class on `<html>` (the canvas uses
`data-doop-theme="dark"`); never hand-pick a colour for dark.

### Colour

| Token | Light | Dark | Role |
|---|---|---|---|
| `--color-ground` | `#FFFFFF` | `#141414` | Page background, main column |
| `--color-sidebar` | `#F7F7F6` | `#1A1A1A` | Rail, section nav, right side panel, mobile tab bar |
| `--color-surface` | `#F2F2F1` | `#242424` | Tiles, chips, secondary buttons, hover, selected row |
| `--color-raised` | `#FFFFFF` | `#1E1E1E` | Cards, active nav pill, popovers |
| `--color-foreground` | `#161616` | `#F2F2F2` | Primary text, primary button |
| `--color-foreground-secondary` | `#555555` | `#A3A3A3` | Descriptions, ghost buttons, nav items |
| `--color-foreground-tertiary` | `#737373` | `#8A8A8A` | Captions, overlines, meta, idle icons |
| `--color-primary-foreground` | `#FFFFFF` | `#141414` | Text on a foreground fill |
| `--color-line` | `#E9E9E7` | `#2A2A2A` | Borders, dividers |
| `--color-line-strong` | `#D6D6D3` | `#3A3A3A` | Dashed drop tray, file icon outline, offline dot |
| `--color-success` / `-soft` | `#15803D` / `#EAF7EE` | `#4ADE80` / `#13301D` | Sent, saved, trusted, on |
| `--color-info` / `-soft` | `#1D5FD6` / `#EBF2FF` | `#7AA7FF` / `#15233F` | Sending, receiving, new, counts |
| `--color-warning` / `-soft` | `#B45309` / `#FDF4E3` | `#FBBF24` / `#33260D` | Relayed, not trusted, attention |
| `--color-danger` / `-soft` | `#D92D20` / `#FDECEB` | `#F87171` / `#3A1715` | Failed, decline, stop, remove |
| `--color-presence` | `#22A55B` | `#4ADE80` | Online dot on device tiles |
| `--color-scrim` | `rgba(0,0,0,.32)` | `rgba(0,0,0,.56)` | Dialog backdrop |
| `--color-qr-ground` / `-ink` | `#FFFFFF` / `#161616` | same | QR codes stay dark-on-white in both themes |

`-soft` fills are for Badges, Tiles with a status tone and the danger Button only, never for
banners or whole cards.

### Type

Font: **Geist** (`--font-sans`), **Geist Mono** (`--font-mono`) for codes, links and passphrases.
Weight is never below 400 under 18px. Numbers that change (sizes, %, speeds, times) use
`font-variant-numeric: tabular-nums`.

| Role | Size / weight | Line height | Colour | Use |
|---|---|---|---|---|
| title | 24 / 600, −0.02em | 1.2 | foreground | Page title ("Send", "Paired devices") |
| heading | 15 / 600 | 1.35 | foreground | Section header, card title, side panel title |
| label | 14 / 500 | 1.35 | foreground | Row title, button text, nav item |
| desc | 13 / 400 | 1.35 | foreground-secondary | Row description, page subtitle |
| caption | 12 / 500, tabular | 1.35 | foreground-tertiary | Meta, counts, badge text |
| overline | 11 / 600, uppercase, +0.05em | – | foreground-tertiary | Nav group labels, "SEND TO" |

### Spacing, radius, elevation

- 4px grid: `4 8 12 16 20 24 32 40 48`. 8px inside a group, ≥16px between groups, 24–32px
  between sections. Separator lines only where space can't do the job.
- Radius: `xs 6` (sm buttons) · `sm 8` (buttons, chips, inputs) · `md 10` (rows, tiles, rail items)
  · `lg 14` (inner cards, side-panel cards) · `xl 18` (main cards) · `full`. Keep corners
  concentric: outer = inner + padding.
- Shadows for elevation, borders for structure. Cards: `1px line` border + `0 1px 2px rgba(0,0,0,.04)`.
  Active nav pill / rail item: `0 0 0 1px line, 0 1px 2px rgba(0,0,0,.05)` on `raised`.
- Motion: buttons scale to 0.97 on press (100ms); colours transition 150ms; progress width 300ms.

## 3. Icons

**Gravity UI only** (`@gravity-ui/icons`), drawn in `currentColor`. Sizes: 12 (`xs`, in badges),
16 (`sm`, in buttons), 18 (`md`, nav / rows / tiles, the default), 22 (`lg`). Outline glyphs
everywhere; the filled `CircleCheckFill` / `CircleExclamationFill` / `CircleXmarkFill` appear
only inside status badges. Active navigation is shown by the container (raised pill + foreground), not by
a filled glyph. Computers = `Display`, phones and tablets = `Smartphone`. No Phosphor icons in
redesigned screens. No emoji or Unicode symbols as icons.

| Design name | Gravity UI export | Design name | Gravity UI export |
|---|---|---|---|
| send | `LocationArrowFill` | receive | `ArrowDownToSquare` |
| history | `ClockArrowRotateLeft` | settings | `Gear` |
| desktop / laptop | `Display` | phone / tablet | `Smartphone` |
| plus | `Plus` | link | `Link` |
| qr | `QrCode` | upload | `ArrowUpFromSquare` |
| folder / folder-open | `Folder` / `FolderOpen` | file | `File` |
| file-pdf | `FileText` | file-image | `Picture` |
| file-video | `Video` | file-zip | `FileZipper` |
| pencil (text / message) | `Pencil` | copy | `Copy` |
| check | `Check` | check-circle | `CircleCheckFill` |
| warning | `CircleExclamationFill` | x / x-circle | `Xmark` / `CircleXmarkFill` |
| retry | `ArrowRotateRight` | stop | `StopFill` |
| pause / play | `PauseFill` / `PlayFill` | more | `Ellipsis` |
| trash | `TrashBin` | search | `Magnifier` |
| caret-right / caret-down | `ChevronRight` / `ChevronDown` | shield (trust) | `ShieldCheck` |
| relay | `Cloud` | wifi / signal | `Signal` |
| broadcast (network) | `BroadcastSignal` | bell | `Bell` |
| palette | `Palette` | globe / translate | `Globe` |
| info | `CircleInfo` | lock / lock-open | `Lock` / `LockOpen` |
| sent (up arrow) | `ArrowUpRight` | received (down arrow) | `ArrowDownLeft` |
| download | `ArrowDownToLine` | clock | `Clock` |
| moon / sun | `Moon` / `Sun` | eye / eye-slash | `Eye` / `EyeSlash` |
| key | `Key` | persons | `Persons` |
| speedometer | `Speedometer` | lightning | `ThunderboltFill` |
| sliders | `Sliders` | grip | `Grip` |

The `send` icon is always `LocationArrowFill`. A spinner is a 2px ring in `currentColor` with a
transparent right edge rotating every 0.8s, sized like the icon it replaces.

## 4. Components

Each canvas component maps to one React component. The exact CSS lives in
`docs/design/doop-components.css` under the same name. Code paths below are the planned homes.

| Component | Code | Spec |
|---|---|---|
| **Button** | `components/ds/button.tsx` | 36px, radius sm, 14/500, padding 0 14, gap 8. Tones: primary (foreground fill, primary-foreground text, hover opacity .88), secondary (surface fill, foreground), ghost (transparent, foreground-secondary, hover surface), danger (danger-soft fill, danger text). Size sm: 30px, 13px text, radius xs. Icon slot 16px. One primary per view. The Send button names its target ("Send to Pixel 8", "Send to 2 devices"). |
| **IconButton** | `components/ds/icon-button.tsx` | 32px square, radius sm. Ghost (foreground-tertiary, hover surface + foreground) for row actions; secondary (surface) for toolbars. |
| **SplitButton** | `components/ds/split-button.tsx` | Foreground primary joined to a caret that opens a small menu (each option: label + one-line desc). Mobile Receive only: Accept + [Accept once, Trust & accept]. |
| **Badge** | `components/ds/badge.tsx` | 22px pill, 12/500 tabular, padding 0 8, gap 5. Tones neutral (surface / foreground-secondary), success, info, warning, danger (soft fill + strong text). Optional leading 6px dot or 12px icon. In-progress badges lead with a spinner, done badges with `CircleCheckFill`, Failed with `CircleExclamationFill`. |
| **Checkbox** | `components/ds/checkbox.tsx` (`CheckMark`) | 20px square, radius 6, line-strong border on raised; on = foreground fill with a primary-foreground `Check`. Sits in a ListRow trail; the row carries `role="checkbox"`. |
| **Tile** | `components/ds/tile.tsx` | 36px (lg 48px) square, radius md (lg 14), surface fill, foreground icon 18px. Status tone tints fill + icon. Optional presence dot 10px bottom-right with a 2px ground ring: online = presence, offline = line-strong. |
| **FileType** | `components/reui/file-type.tsx` | reUI File Type look: 28×34 page with folded corner, extension on a foreground tag. No per-type colours. Folders use Tile + `Folder`. |
| **ListRow** | `components/ds/list-row.tsx` | The one row pattern. min-height 56, padding 8 12, gap 12, radius md. Lead (Tile / FileType) · title (label) over desc (desc, truncates) · optional `below` (Progress, 6px top) · trailing (badge, actions). `trail="status"` reserves 88px so badges line up. States: selected (surface fill, title 600, lead tile turns raised), dim (lead + text at 50%, offline). Hover = surface. |
| **Progress** | `components/ds/progress.tsx` | 4px track, surface background, radius full. Tones info (running), success (done), danger (failed), warning (paused), neutral (queued). |
| **SectionHeader** | `components/ds/section-header.tsx` | min-height 32. Heading (15/600) + inline caption (count, "Today") + trailing ghost actions ("All history", "Clear"). |
| **StagedChip** | `components/sender/staged-chip.tsx` | 30px, radius sm, surface, 13/500, max-width 220 truncating. Lead icon (foreground-secondary), remove `Xmark` (foreground-tertiary). Message chip reads "Message: <first words>". |
| **TargetChip** | `components/sender/target-chip.tsx` | Mobile recipient picker inside the To-send card: device icon, name, presence dot; selected = foreground outline + check. Scrolls horizontally with a fade on the right edge. |
| **IncomingCard** | `components/receiver/IncomingCard.tsx` | Request or message on Receive: radius xl card, 1px info border while waiting (`tone=info`), line border once handled. Head: Tile with presence · title (device) + desc ("wants to send 3 files · 48 MB") · badge (Not trusted = warning, New = info dot). Body: file chips or MessageBody. Footer right-aligned actions: Decline (danger), Trust & accept (secondary, shield icon), Accept (primary, check). |
| **MessageBody** | `components/receiver/message-body.tsx` | Received text on a surface block, radius lg, padding 12 14, keeps line breaks, links underlined in info. Clamp to 3 lines in a feed. |
| **Input** / **TextField** | `components/ui/input.tsx` | 40px, radius md, 1px line border, leading icon foreground-tertiary, trailing inline action (e.g. secondary sm "Receive"). Focus = foreground edge + soft ring; error = danger edge. Mono for codes. |
| **Segmented** | `components/ds/segmented.tsx` | 2–3 options on a surface track, the selected one a raised pill. Visibility (Everyone / Paired / Off), theme. |
| **Switch** | `components/ds/switch.tsx` | On = success fill. |
| **Select** / **MenuItem** / **Popover** | `components/ui/select.tsx`, `menu.tsx`, `popover.tsx` | Raised surface, line border, soft shadow. MenuItem: icon · label · hint · check when selected; danger tone for destructive. |
| **SettingsGroup** | `components/ds/settings-group.tsx` | Heading (15/600) + one-line desc + optional actions on the right, above a radius-lg bordered card of ListRows split by full-width dividers. |
| **NavItem** | `components/layouts/section-nav.tsx` | 36px, radius md, 18px icon + label 14/500 foreground-secondary. Active = raised pill + foreground + ring shadow. Optional info count. |
| **Rail** / **RailItem** | `components/layouts/app-rail.tsx` | 60px column on sidebar fill, right border. Top: 30px DashBeam logo (`components/ds/logo.tsx`, the app icon: green beam rings on a dark tile; Jaden 2026-12-16: never the bolt icon from the canvas). Nav: 40px icon-only items, radius md, foreground-secondary; active = raised square + foreground + ring shadow; hover = surface. Count bubble 16px info, 10/600, top-right, 2px sidebar ring. Foot: Settings item, then this device's tile with presence dot. Label is the tooltip and aria-label. |
| **SectionNav** | `components/layouts/SettingLayout.tsx` (`SettingsNav`; sections in `components/settings/settings-sections.ts`) | 240px second column (Settings): title (heading), search Input, grouped NavItems under overline labels with dividers between groups, footer caption ("DashBeam 0.7.3 · Up to date"). |
| **TabBar** | `components/layouts/mobile-tab-bar.tsx` | Mobile bottom nav replacing the rail: Send, Receive, History, Settings, icon over 12px label. Active = foreground icon on a raised pill + foreground label; others foreground-tertiary. Receive count bubble. Sidebar fill, top line, safe-area padding. |
| **ThisDevice** | in the rail foot | Device tile + presence; tooltip shows name and "Online", "Connecting…" or "Offline" (+ "LAN only"). |
| **Rate** | `components/ds/rate.tsx` | Arrow icon in semantic colour (down = info, up = success) + tabular value + unit. |
| **Dialog** | `components/ui/dialog.tsx` | Center: 480px raised card on scrim. Sheet (mobile): full-width bottom sheet with a grab handle. Title + one-line desc + close; foot has a caption and actions (one primary). |
| **DetailRow**, **Metric**, **SignalBars**, **SpeedDial**, **TransfersSummary**, **Notice**, **QRCode** | – | Roadmap screens (share controls, diagnostics, parallel send). Build when those features land; specs are on the canvas. `Notice` is only for a finished batch result at the top of a feed, never a warning banner. |

Prefer the existing coss-ui primitives in `components/ui` (Base UI) for behaviour (menus,
popovers, dialogs, switches, tooltips) and restyle them to these specs; put new design-system
pieces in `components/ds/`.

## 5. App shell and breakpoints

| Width | Shell |
|---|---|
| ≥ 1024px | **Rail** (60px) + page. Send: main column + 320px Devices column on ground. Receive: main column + 320px side panel (sidebar fill, left border, padding 24 20). Settings: Rail + SectionNav (240px) + content. |
| 640–1023px | Rail + page. Side panels move under the main column as cards; Settings keeps SectionNav. |
| < 640px | No rail. **TabBar** pinned to the bottom. One column, padding 16, title row 36px. Settings becomes a list (SectionNav as a page), each section opens as its own screen with a back button. |

History stays a separate destination in the Rail and TabBar. Desktop and mobile layouts of a page
are built in the same change.

## 6. Pages

Frame ids are on https://doop.design/c/Y7rvzKe9dC (open a frame with `?frame=<id>`).

### Send (approved 2026-12-11: "PR 377 + C")

Frame: `-W1NrdF_Ac` (ready_for_dev, Desktop page y −3000). Related: `SJGXLKlqPQ` sending to 2,
`KqD9Hnwftn` done with 1 failed. Mobile: `rxD3i7JMNI` ready, `GQSyoocUA9` long device list (their
grouped device lists are superseded by the single "Devices" list below). The older Send C,
link-first and PR 377 frames are on the "Archive · Send" page. The app shell stays the Rail
(Jaden, 2026-12-13), not the wide sidebar the frame shows.

- Title row 72px: "Send" + success Badge with `BroadcastSignal` ("1 link live") while a link is
  up, info Badge with spinner ("1 sending") while devices are being sent to.
- Main column + 320px Devices column, gap 32, on ground (no panel fill or border).
- **Add tray**: dashed 1.5px line-strong border, radius lg, `ArrowUpFromSquare` + "Drop here, or add"
  on the left; secondary sm Files / Folder / Text on the right. Mobile: the three buttons fill it.
- **Items card** (radius xl, raised, line border): header "10 items" (label 600) + size caption +
  ghost "Clear"; then ListRows (FileType lead, size desc, ghost `Xmark` remove) that scroll in
  place at 270px with a bottom fade (`scroll-fade`). Folders: "Folder · size"; text:
  "Message · N characters", click to edit.
- **Transfers**: SectionHeader "Transfers · N today" + ghost "All history". The list scrolls in
  place on desktop. One row per send, "first item + N more". 2+ devices = parent row (info Tile
  `ArrowUpRight`, "To 2 devices · 4 items · 1.6 GB", info badge "0 of 2 sent", stop) with an
  indented RecipientRow per device (Asking…, Waiting for accept, Receiving, Sent, Declined,
  Not reachable). Sent = success badge; failed = danger badge.
- **Devices column**: search Input + secondary 40px `Plus` icon button (tooltip "Pair a device").
  "Devices N" + "Recently used ⌄" sort menu (Recently used / Name). One list, no groups: rows say
  "Online · last sent 15:02" / "never sent" / "Nearby · not paired"; offline rows stay in place,
  dimmed. Each row has a Checkbox (20px, foreground fill when on); ticked rows stay in place.
  Pinned at the bottom: primary full-width "Send to X" / "Send to N devices" (plain "Send",
  disabled, when nothing is ticked; "Also send to X" while a share is live), then secondary
  full-width "Send with a link or QR" (`Link`).
- Mobile: one column: tray, items card, Devices (search when more than 6), ListRows "Pair a
  device" and "Send with a link or QR" with a chevron, Transfers; the Send button sits pinned
  above the TabBar.
- Engine limits: one share at a time. Several devices = invites to one share in broadcast mode,
  stopped once every device finished or dropped out. Offline devices can't be ticked yet.

### Receive (option A, "inbox feed")

Frames: `UCCIBbs0K8` feed, `oR99s2oxos` empty, `yTYVYuPmZk` dark, `qaiEtDljll` / `K1EKBacvrr`
message. Mobile: `-f_oK-tAPq` feed, `GYHF2P9ea1` empty, `-mmLjvPQhm` dark.

- Title "Receive" + info Badge "1 receiving".
- **Requests** (SectionHeader + "2 waiting"): IncomingCards. File request: file chips, Decline
  (danger) · Trust & accept (secondary) · Accept (primary). Message: MessageBody, Dismiss (ghost)
  · Save as .txt · Copy.
- **Received · Today**: ListRows, Receiving = info badge + Progress + stop; Saved = success badge +
  open-folder IconButton.
- **This device panel** (320px): "Who can find me" Segmented (Everyone / Paired / Off); "Have a
  link?" Input with `Link` icon and inline "Receive"; "Save to" row with folder Tile, path desc
  and ghost "Change"; bottom card "Auto-accept trusted" with shield Tile, device names desc and a
  Switch.
- Mobile: visibility is a ghost button in the header ("Everyone" with `BroadcastSignal`), the paste
  Input sits under the title, Save to and auto-accept live in Settings, and Accept + Trust & accept
  are one SplitButton. Desktop keeps separate buttons.

### Settings (double sidebar, the full designed version)

Frames: `CEAKNy1AHG` light, `lfjdLy8yaU` dark.

- Rail + SectionNav: search box; groups **Devices** (This device, Paired devices), **App**
  (Transfers, Notifications, Preferences = theme + language; Jaden 2026-12-16), **Connection**
  (Network, Privacy, About). On phones a section opened from elsewhere (Send → Pair a device)
  gets a back link to where it came from.
  Footer caption with version and update state.
- Content: centred 600px column, padding 40 48, gap 32. Page header: title + one-line desc.
  SettingsGroups, e.g. Paired devices → "Devices · 3 online · 1 offline" + primary "Pair device";
  rows with presence Tiles, Trusted (success + shield) / Ask first (neutral) / Offline badges and a
  more menu. "Trust" group: Auto-accept from trusted devices, Require a code for new devices
  (Switches).
- Existing settings (relay, discovery, autostart, tray, updates, debug, changelog, theme, language,
  history) are regrouped into these sections, restyled as SettingsGroups. Nothing is dropped.

## 7. Copy

- Sentence case. Short: "Drop here, or add", "Pair a device", "Paste link or code".
- Status words: Sending, Sent, Delivered, Failed, Not delivered, Receiving, Saved, Trusted,
  Ask first, Not trusted, Offline, New.
- Meta joins with " · ": "To Mai's iPhone · 62% · 4 s left", "From Studio iMac · 96 MB · 14:32".
- All strings go through i18n (`frontend/src/locales/en/*.json`); add keys, don't inline English.

## 8. Do / don't

- Do use tokens through Tailwind classes (`bg-ground`, `text-foreground-secondary`, `border-line`,
  `text-label`). Don't write hex values or arbitrary colours in components.
- Do pair every status colour with a word. Don't use colour alone or for decoration.
- Do show loading with a shimmer and progress with Progress. Don't add tinted alert banners.
- Do keep one primary button per view. Don't make destructive actions primary; use danger.
- Do use ListRow for every list. Don't invent new row layouts.
- Do check light and dark, desktop (1280×800) and mobile (390×844) for every page you touch.
