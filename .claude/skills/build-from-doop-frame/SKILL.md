---
name: build-from-doop-frame
description: Workflow for implementing a DashBeam screen from its Doop canvas frame (desktop and mobile together), then verifying it with screenshots. Use when asked to build, port or match a page to the DashBeam design.
---

# Build a DashBeam page from its Doop frame

Design source: Doop canvas `Y7rvzKe9dC` ("DashBeam — desktop redesign"). Pages: "Page 1"
(desktop), "Mobile", "Roadmap", "Components", "Design system". Frame ids per page are listed in
`DESIGN.md` §6. Follow the `dashbeam-design` skill for every rule.

## 1. Read the design

With the Doop MCP connected:

1. `get_guide({topic: "doop-instructions"})` once, then `get_canvas({canvas_id: "Y7rvzKe9dC"})`
   to confirm the frame ids and see newer frames (a newer proposal may supersede one in DESIGN.md:
   ask the owner which to build when it is unclear).
2. `get_frame_screenshot` for the desktop frame, its dark twin and the mobile frame(s). Keep these
   as the target images.
3. `get_frame` with `expand_components: true` to read exact sizes, gaps and copy. Component CSS is
   scoped as `:where([data-doop-instance="…"])`; the de-scoped copy is in
   `docs/design/doop-components.css`.
4. `get_tokens({format: "css"})` if tokens may have changed; update `frontend/src/index.css` and
   DESIGN.md §2 together.
5. Read the Design system page frames (`DS 0 · Overview`, `DS 1 · Colour`, …) for any rule the
   page relies on.

Without the Doop MCP: work from DESIGN.md and `docs/design/*.css` and say so in the PR.

Never edit frames you were not asked to edit; the canvas is shared.

## 2. Map before coding

Write down, for the page:

- Each design component → its React component (DESIGN.md §4). Missing ones go in
  `frontend/src/components/ds/` first, built from their CSS spec, then used.
- Each piece of data shown → the store/hook that provides it (`store/*`, `hooks/useSender`,
  `useReceiver`, `usePairing`, …). Mark anything with no backend yet: it still gets built, wired
  to a disabled or placeholder state, and listed in the PR.
- Desktop vs mobile differences (DESIGN.md §6 lists them per page).

## 3. Build

- One route/page component; layout switches by breakpoint (`lg:` for the side panel, `sm:` for
  rail vs TabBar), not by duplicating logic. Shared state and handlers live once.
- Tailwind classes on tokens only (`bg-surface`, `text-desc`, `rounded-xl`…). No hex, no
  arbitrary colours.
- Icons from `@gravity-ui/icons` through `components/ds/icon.tsx`.
- File icons: reUI File Type at `frontend/src/components/reui/file-type.tsx`. reui.io is blocked
  by the cloud network: fetch registry items through an MCP (Composio remote bash `curl -L`), then
  add them locally.
- New strings → `frontend/src/locales/en/common.json` (other locales fall back to English).

## 4. Verify

1. `pnpm lint` (biome + tsc) and `pnpm test:lib` must pass.
2. Run the web build (`pnpm dev:web`, needs the wasm bridge; or the plain Vite dev server with
   the Tauri API mocked) and take Playwright screenshots at 1280×800 and 390×844, light and dark
   (toggle the `dark` class on `<html>`).
3. Put each screenshot next to the Doop frame screenshot and fix differences in spacing, type
   role, colour, alignment and copy. Repeat until they match. States the app can't reach easily
   (transfer in progress, failed, incoming request) can be checked with a temporary story-like
   fixture; remove it before committing.
4. In the PR, attach or link the screenshots per page and list anything not wired yet.
