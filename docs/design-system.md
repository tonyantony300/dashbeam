# Design system

Every colour lives in `frontend/src/index.css`. Components use semantic tokens only; a theme is a
complete set of values for the same names, so a theme change is a token swap and never a component
edit. DashBeam's own look is neutral greys and black. Status colours (red, green, amber, blue) are
the only hues, and they exist to carry meaning.

## Tiers

| Tier | Where | Rule |
| --- | --- | --- |
| 1. Primitives | first `:root` block in `index.css` (`--neutral-*`, `--red-*`, ...) | Raw `oklch()` values. Never used outside `index.css`, never exposed as utilities. |
| 2. Semantic | second `:root` block (light) and `.dark` (dark) | The shadcn names below. The only tier that changes per theme. Exposed through `@theme inline` as `bg-*`, `text-*`, `border-*`, `ring-*`. |
| Named themes | `[data-theme="..."]` blocks | Optional palettes from the theme picker. They override semantic tokens only. |

`x` is a surface and `x-foreground` is text and icons on it. The status tokens
(`destructive`, `success`, `warning`, `info`) are solid fills that carry their `-foreground`, and are
also dark enough (light theme) or light enough (dark theme) to read as text on `background`, so
`text-success` is correct for status text and `bg-success text-success-foreground` for a solid chip.

## Tokens

Light and dark values are primitives from `index.css`.

| Token | Role | Light | Dark |
| --- | --- | --- | --- |
| `background` / `foreground` | Page and body text | `neutral-0` / `neutral-800` | `neutral-920` / `neutral-100` |
| `card` / `card-foreground` | Raised surface | `neutral-0` / `neutral-800` | `neutral-880` / `neutral-100` |
| `popover` / `popover-foreground` | Menus, tooltips | `neutral-0` / `neutral-800` | `neutral-880` / `neutral-100` |
| `primary` / `primary-foreground` | Main action, selected state | `neutral-800` / `neutral-50` | `neutral-100` / `neutral-800` |
| `secondary` / `secondary-foreground` | Quiet button fill | black 4% / `neutral-800` | white 4% / `neutral-100` |
| `muted` / `muted-foreground` | Subdued surface, secondary text | black 4% / `neutral-550` | white 4% / `neutral-400` |
| `accent` / `accent-foreground` | Hover, selected row | black 4% / `neutral-800` | white 4% / `neutral-100` |
| `destructive` / `-foreground` | Errors, delete | `red-600` / `neutral-0` | `red-400` / `neutral-950` |
| `success` / `-foreground` | Done, ok | `emerald-700` / `neutral-0` | `emerald-400` / `neutral-950` |
| `warning` / `-foreground` | Needs attention | `amber-700` / `neutral-0` | `amber-400` / `neutral-950` |
| `info` / `-foreground` | Neutral notice, in progress | `blue-700` / `neutral-0` | `blue-400` / `neutral-950` |
| `presence` | Online dot | `emerald-600` | `emerald-400` |
| `scrim` | Overlay behind dialogs and sheets | black 32% | black 32% |
| `border`, `input` | Dividers, field edges | black 8% / 10% | white 6% / 8% |
| `ring` | Focus indicator | `neutral-500` | `neutral-500` |
| `chart-1` ... `chart-5` | Charts, greys only | `neutral-800` to `neutral-200` | `neutral-100` to `neutral-800` |
| `sidebar*` | Sidebar surface set | greys | greys |

Contrast is checked with `pnpm check:contrast` (`scripts/check-contrast.js`): every text pair at
4.5:1, `presence` and `ring` at 3:1, both themes. `border` and `input` are printed as INFO because
their faintness is a design choice.

## Which token for...

| Need | Use |
| --- | --- |
| Page background | `bg-background text-foreground` |
| Card or panel | `bg-card text-card-foreground` |
| Hover or selected row | `bg-accent text-accent-foreground` |
| Secondary text | `text-muted-foreground` |
| File or device tile | `bg-muted text-foreground` (the icon carries the type, not a colour) |
| Error / done / warning / info text | `text-destructive`, `text-success`, `text-warning`, `text-info` |
| Solid status chip | `bg-success text-success-foreground` |
| Online dot | `bg-presence` |
| Dialog or sheet backdrop | `bg-scrim` |
| Selected card or radio | `outline-primary` / `text-primary` |
| Focus | `ring-ring` |

## Forbidden

`pnpm lint` runs `node scripts/check-raw-colors.js` over `frontend/src` (generated `wasm/`, `locales/`
and tests are skipped; `index.css` is the token file). It fails with these messages:

- `Tailwind palette class "bg-white". Use a semantic token utility: bg-background, bg-card, ...`
- `Arbitrary colour value "-[#fff]". Add or reuse a token in frontend/src/index.css, then use its utility.`
- `Hex colour #3b82f6 outside the token file. Reference a semantic token: var(--background), var(--primary), ...`
- `Raw colour function oklch(...) outside the token file. Define it as a primitive in frontend/src/index.css and use the semantic token that references it.`
- `Palette variable --color-white. Use a semantic token (var(--border), var(--scrim), ...) or add one in frontend/src/index.css.`
- `Primitive token var(--neutral-500) in feature code. Primitives are for index.css only; use a semantic token.`
- `dark: variant in feature code. Dark mode comes from token values; use semantic utilities so the .dark token set applies automatically.`
- `.dark selector outside the token file. Move the value into a semantic token defined under :root and .dark.`

Exemptions are the `ALLOW` list at the top of `scripts/check-raw-colors.js`, each with a reason, or a
`design-system-allow: <reason>` comment on the line. Current exemptions:

- `components/ui/`: `dark:` variants and white/black alpha highlight edges (vendored coss ui depth styling).
- `components/illustration/`: palette classes in unused file-type artwork (delete, don't migrate).
- `components/sections/ShareLink.tsx`: the QR code keeps a white quiet zone in every theme.

## Theme

`AppThemeProvider` toggles `.dark` / `.light` on `<html>` and sets `data-theme` for named themes.
Dark-based named themes also get `.dark`, so they inherit any token they don't set (`presence`,
`scrim`, charts, status pairs).

## Adding a colour

1. Prefer an existing token. Only add one when no role fits.
2. Add a primitive in the first `:root` block if the value is new.
3. Define the semantic token in both `:root` and `.dark`, referencing primitives.
4. Expose it in `@theme inline` as `--color-<name>: var(--<name>);`.
5. Add its pair to `scripts/check-contrast.js` and its row to the table above.
6. Run `pnpm lint` and `pnpm check:contrast`.
