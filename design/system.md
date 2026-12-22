# Nexo — design system (sync)

Captured read-only from the project sources on 2026-12-04 and re-synced the same day after
commits `400f3a2` (shell), `742f7b3` (Muro) and `ca9cfc8` (kit sizes for Vacaciones). Nothing
here is invented: every row names the file it comes from. Pixel sizes in parentheses are the
Tailwind v4 spacing scale (`0.25rem` per step, 16 px root) applied to the class shown.

- Tokens: `style/tailwind.css` (`@theme static`, Tailwind v4). Each token's **Value** is
  copied from that file. Most values point at the Tailwind v4 default palette
  (`var(--color-slate-50)`, …), which `style/tailwind.css` loads with `@import "tailwindcss"`.
  **Resolved** gives the color that palette entry stands for in Tailwind v4 (oklch). Artboards
  use the resolved value.
- Fonts: `public/fonts/InterVariable.woff2`, `public/fonts/InterVariable-Italic.woff2`
  (Inter 4.1, SIL OFL, `public/fonts/Inter-LICENSE.txt`), declared with `@font-face` in `style/tailwind.css`.
- Component rules: class strings in `src/ui/*.rs`, `src/shell/*.rs` and the shell frame in `src/layout.rs`.
- Page-local patterns (not in the kit): `src/muro/*.rs`, `src/vacaciones/*.rs`.

> Artboards cannot load `/fonts/InterVariable.woff2`, so they use the same stack as
> `--font-sans`. They render in Inter only on machines where Inter is installed locally.

## Typography

| Token | Value | Usage | Source |
| --- | --- | --- | --- |
| `--font-sans` | `"Inter", ui-sans-serif, system-ui, sans-serif, "Apple Color Emoji", "Segoe UI Emoji", "Segoe UI Symbol", "Noto Color Emoji"` | Only font family in the app (variable 100–900, normal and italic) | `style/tailwind.css` |

These type sizes appear in `src/ui/*.rs`. They are Tailwind v4 defaults; the project does not override them.

| Class | Size / line height | Where it is used | Source |
| --- | --- | --- | --- |
| `text-3xl font-bold` | `1.875rem` / `2.25rem`, 700 | Page title (`PageHeader` `<h1>`) | `src/ui/page.rs` |
| `text-xl font-semibold` | `1.25rem` / `1.75rem`, 600 | Stepper title (`<h1>`) | `src/ui/stepper.rs` |
| `text-lg font-semibold` | `1.125rem` / `1.75rem`, 600 | Organization name in the top bar (`hidden sm:block`) | `src/shell/topbar.rs` |
| `text-base font-semibold` | `1rem` / `1.5rem`, 600 | Card title (`Card` `<h2>`), empty-state title, drawer title, `DrawerSection` question, table header cells, sidebar entries | `src/ui/card.rs`, `src/ui/feedback.rs`, `src/ui/drawer.rs`, `src/ui/table.rs`, `src/shell/sidebar.rs` |
| `text-base` | `1rem` / `1.5rem`, 400 | Page subtitle (`text-ink-muted`), inputs, selects, textareas, table body | `src/ui/page.rs`, `src/ui/form.rs`, `src/ui/table.rs` |
| `text-sm font-semibold` | `0.875rem` / `1.25rem`, 600 | Buttons Sm/Md, tabs, top bar actions | `src/ui/button.rs`, `src/ui/page.rs`, `src/shell/topbar.rs` |
| `text-sm font-medium` | `0.875rem` / `1.25rem`, 500 | Field labels, chips, menu items | `src/ui/form.rs`, `src/ui/card.rs`, `src/ui/menu.rs` |
| `text-sm` | `0.875rem` / `1.25rem`, 400 | Field help, error line, search input | `src/ui/form.rs`, `src/ui/filter.rs` |
| `text-xs font-semibold` | `0.75rem` / `1rem`, 600 | Status pills, count badges, sidebar group titles (`uppercase tracking-wide`) | `src/ui/card.rs`, `src/ui/page.rs`, `src/shell/sidebar.rs` |

## Colors — surfaces

| Token | Value | Resolved | Usage | Source |
| --- | --- | --- | --- | --- |
| `--color-canvas` | `var(--color-slate-50)` | `oklch(98.4% 0.003 247.858)` | Neutral background behind content (`body`) | `style/tailwind.css` |
| `--color-surface` | `var(--color-white)` | `#fff` | Cards, top bar, drawers | `style/tailwind.css` |
| `--color-surface-muted` | `var(--color-slate-100)` | `oklch(96.8% 0.007 247.896)` | Table header, form blocks, disabled, hover | `style/tailwind.css` |

## Colors — lines

| Token | Value | Resolved | Usage | Source |
| --- | --- | --- | --- | --- |
| `--color-line` | `var(--color-slate-200)` | `oklch(92.9% 0.013 255.508)` | Card borders, dividers, top bar bottom border | `style/tailwind.css` |
| `--color-line-strong` | `var(--color-slate-300)` | `oklch(86.9% 0.022 252.894)` | Input and select borders, idle chip border | `style/tailwind.css` |

## Colors — text

| Token | Value | Resolved | Usage | Source |
| --- | --- | --- | --- | --- |
| `--color-ink` | `var(--color-slate-900)` | `oklch(20.8% 0.042 265.755)` | Primary text, titles | `style/tailwind.css` |
| `--color-ink-muted` | `var(--color-slate-600)` | `oklch(44.6% 0.043 257.281)` | Secondary text, subtitles | `style/tailwind.css` |
| `--color-ink-subtle` | `var(--color-slate-400)` | `oklch(70.4% 0.04 256.788)` | Placeholders, disabled text. **About 2.5:1 on white, which fails AA for text** | `style/tailwind.css` |

## Colors — brand

| Token | Value | Resolved | Usage | Source |
| --- | --- | --- | --- | --- |
| `--color-brand-50` | `var(--color-blue-50)` | `oklch(97% 0.014 254.604)` | Active pill, active chip, active tab | `style/tailwind.css` |
| `--color-brand-100` | `var(--color-blue-100)` | `oklch(93.2% 0.032 255.585)` | Pill hover, initials avatar background | `style/tailwind.css` |
| `--color-brand-600` | `var(--color-blue-600)` | `oklch(54.6% 0.245 262.881)` | Primary action, active tab underline, focus ring | `style/tailwind.css` |
| `--color-brand-700` | `var(--color-blue-700)` | `oklch(48.8% 0.243 264.376)` | Primary hover, text on brand-50 | `style/tailwind.css` |
| `--color-on-brand` | `var(--color-white)` | `#fff` | Text on brand-600/700 | `style/tailwind.css` |

## Colors — status

| Token | Value | Resolved | Usage | Source |
| --- | --- | --- | --- | --- |
| `--color-success` | `var(--color-emerald-600)` | `oklch(59.6% 0.145 163.225)` | Solid success, online dot | `style/tailwind.css` |
| `--color-success-subtle` | `var(--color-emerald-50)` | `oklch(97.9% 0.021 166.113)` | Success pill background | `style/tailwind.css` |
| `--color-success-fg` | `var(--color-emerald-700)` | `oklch(50.8% 0.118 165.612)` | Text on success-subtle | `style/tailwind.css` |
| `--color-warning` | `var(--color-amber-600)` | `oklch(66.6% 0.179 58.318)` | Solid warning | `style/tailwind.css` |
| `--color-warning-subtle` | `var(--color-amber-50)` | `oklch(98.7% 0.022 95.277)` | Warning pill background | `style/tailwind.css` |
| `--color-warning-fg` | `var(--color-amber-700)` | `oklch(55.5% 0.163 48.998)` | Text on warning-subtle | `style/tailwind.css` |
| `--color-danger` | `var(--color-red-600)` | `oklch(57.7% 0.245 27.325)` | Danger button, error border | `style/tailwind.css` |
| `--color-danger-subtle` | `var(--color-red-50)` | `oklch(97.1% 0.013 17.38)` | Error background | `style/tailwind.css` |
| `--color-danger-fg` | `var(--color-red-700)` | `oklch(50.5% 0.213 27.518)` | Text on danger-subtle, danger hover | `style/tailwind.css` |
| `--color-info` | `var(--color-sky-600)` | `oklch(58.8% 0.158 241.966)` | Solid info | `style/tailwind.css` |
| `--color-info-subtle` | `var(--color-sky-50)` | `oklch(97.7% 0.013 236.62)` | Info pill background | `style/tailwind.css` |
| `--color-info-fg` | `var(--color-sky-700)` | `oklch(50% 0.134 242.749)` | Text on info-subtle | `style/tailwind.css` |
| `--color-neutral` | `var(--color-slate-500)` | `oklch(55.4% 0.046 257.417)` | Draft, inactive, offline dot | `style/tailwind.css` |
| `--color-neutral-subtle` | `var(--color-slate-100)` | `oklch(96.8% 0.007 247.896)` | Neutral pill background | `style/tailwind.css` |
| `--color-neutral-fg` | `var(--color-slate-600)` | `oklch(44.6% 0.043 257.281)` | Text on neutral-subtle | `style/tailwind.css` |
| `--color-done` | `var(--color-teal-600)` | `oklch(60% 0.118 184.704)` | Finished | `style/tailwind.css` |
| `--color-done-subtle` | `var(--color-teal-50)` | `oklch(98.4% 0.014 180.72)` | Finished pill background | `style/tailwind.css` |
| `--color-done-fg` | `var(--color-teal-700)` | `oklch(51.1% 0.096 186.391)` | Text on done-subtle | `style/tailwind.css` |

## Colors — calendar

| Token | Value | Resolved | Usage | Source |
| --- | --- | --- | --- | --- |
| `--color-holiday-subtle` | `var(--color-rose-100)` | `oklch(94.1% 0.03 12.58)` | Holiday tint of a day in the absence timeline (`bg-holiday-subtle`, also under the blocked-day hatch), distinct from the weekend shading (`bg-surface-muted`); never alone: the day header carries the mark and the holiday's name (`title`) | `style/tailwind.css` |
| `--color-holiday-fg` | `var(--color-rose-700)` | `oklch(51.4% 0.222 16.935)` | Holiday mark (`size-1.5 rounded-pill bg-holiday-fg` in the day header and the legend) and the header's day number and letter (`text-holiday-fg`); 4.5:1 or more on holiday-subtle | `style/tailwind.css` |

## Colors — collaborator sidebar (light)

| Token | Value | Resolved | Usage | Source |
| --- | --- | --- | --- | --- |
| `--color-sidebar-collab` | `var(--color-white)` | `#fff` | Sidebar surface | `style/tailwind.css` |
| `--color-sidebar-collab-active` | `var(--color-brand-50)` | `oklch(97% 0.014 254.604)` | Pill of the current entry | `style/tailwind.css` |
| `--color-sidebar-collab-ink` | `var(--color-slate-700)` | `oklch(37.2% 0.044 257.287)` | Entry text | `style/tailwind.css` |
| `--color-sidebar-collab-ink-active` | `var(--color-slate-900)` | `oklch(20.8% 0.042 265.755)` | Current entry text | `style/tailwind.css` |

## Colors — admin sidebar (dark)

| Token | Value | Resolved | Usage | Source |
| --- | --- | --- | --- | --- |
| `--color-sidebar-admin` | `var(--color-slate-900)` | `oklch(20.8% 0.042 265.755)` | Sidebar surface, "Admin" badge | `style/tailwind.css` |
| `--color-sidebar-admin-active` | `var(--color-slate-800)` | `oklch(27.9% 0.041 260.031)` | Current entry, border | `style/tailwind.css` |
| `--color-sidebar-admin-ink` | `var(--color-slate-100)` | `oklch(96.8% 0.007 247.896)` | Text | `style/tailwind.css` |
| `--color-sidebar-admin-ink-muted` | `var(--color-slate-400)` | `oklch(70.4% 0.04 256.788)` | Idle entries, group titles | `style/tailwind.css` |

## Radius

| Token | Value | Usage | Source |
| --- | --- | --- | --- |
| `--radius-card` | `1rem` | Cards, table containers, radio cards (16 px) | `style/tailwind.css` |
| `--radius-control` | `0.5rem` | Buttons, inputs, menus, tabs (top corners) (8 px) | `style/tailwind.css` |
| `--radius-pill` | `9999px` | Status pills, chips, avatars, badges | `style/tailwind.css` |

Sidebar entries now use `rounded-card` (16 px) in `src/shell/sidebar.rs`; `rounded-xl` is no longer
used in `src/ui` or `src/shell`. Tabs use `rounded-t-control` (`src/ui/page.rs`); the right drawer
uses `sm:rounded-l-card` and the left one `sm:rounded-r-card` (`src/ui/drawer.rs`).

## Shadows

| Token | Value | Usage | Source |
| --- | --- | --- | --- |
| `--shadow-card` | `0 1px 2px 0 rgb(15 23 42 / 0.04)` | Cards (almost flat) | `style/tailwind.css` |
| `--shadow-overlay` | `0 12px 32px -4px rgb(15 23 42 / 0.16), 0 2px 6px -2px rgb(15 23 42 / 0.08)` | Menus, drawers | `style/tailwind.css` |

## Spacing and layout

| Token | Value | Usage | Source |
| --- | --- | --- | --- |
| `--spacing-topbar` | `4.5rem` | Top bar height (72 px), sidebar logo block | `style/tailwind.css` |
| `--spacing-sidebar` | `17.5rem` | Expanded sidebar (280 px) | `style/tailwind.css` |
| `--spacing-rail` | `4.5rem` | Sidebar in rail mode (72 px) | `style/tailwind.css` |
| `--spacing-panel` | `22rem` | Secondary master-detail panel (352 px) | `style/tailwind.css` |
| `--spacing-aside` | `25rem` | Right column of social screens (400 px) | `style/tailwind.css` |
| `--spacing-drawer` | `37.5rem` | Form drawer (600 px) | `style/tailwind.css` |
| `--container-content` | `62.5rem` | Centered container (1000 px) | `style/tailwind.css` |

Tailwind v4 spacing base unit: `0.25rem`. Rhythm used in `src/ui`: `gap-2` 8 px, `gap-3` 12 px,
`gap-4` 16 px, card padding `p-5` 20 px, header `mb-6` 24 px, drawer body `p-6` with `gap-6`
(24 px) between sections (`src/ui/drawer.rs`). Content column: `flex-1 min-w-0 px-4 md:px-6 py-6`
on `min-h-screen bg-canvas text-ink` (`src/layout.rs`).

## Component rules

| Component | Rule (classes) | Source |
| --- | --- | --- |
| Button base | `inline-flex gap-2 rounded-control font-semibold`; focus `outline-2 outline-offset-2 outline-brand-600` | `src/ui/button.rs` |
| Button sizes | Sm `h-8 px-3 text-sm` · Md `h-10 px-4 text-sm` · Lg `h-12 px-5 text-base`; icon-only `size-8/10/12` | `src/ui/button.rs` |
| Button Primary | `bg-brand-600 text-on-brand hover:bg-brand-700` | `src/ui/button.rs` |
| Button Outline | `border-brand-600 bg-surface text-brand-600 hover:bg-brand-50` | `src/ui/button.rs` |
| Button Text | `bg-transparent text-brand-600 hover:bg-brand-50` | `src/ui/button.rs` |
| Button Danger | `bg-danger text-white hover:bg-danger-fg` | `src/ui/button.rs` |
| Button disabled | `bg-surface-muted text-ink-subtle cursor-not-allowed` (Text: transparent) | `src/ui/button.rs` |
| Card | `rounded-card border border-line bg-surface shadow-card p-5`; title `text-base font-semibold text-ink`; flush header `px-5 pt-5 pb-4` | `src/ui/card.rs` |
| Status pill | `rounded-pill px-2.5 py-0.5 text-xs font-semibold` + `bg-{tone}-subtle text-{tone}-fg` | `src/ui/card.rs` |
| Filter chip | `rounded-pill border px-3 py-1 text-sm font-medium`; selected `border-brand-600 bg-brand-50 text-brand-700` + check icon; idle `border-line-strong bg-surface text-ink-muted` | `src/ui/card.rs` |
| Tabs | `-mb-px inline-flex h-10 items-center gap-2 rounded-t-control border-b-2 px-2 text-sm font-semibold` (40 px); active `border-brand-600 bg-brand-50 text-brand-700`; idle `border-transparent text-ink-muted hover:bg-surface-muted hover:text-ink`; list `flex gap-1 overflow-x-auto border-b border-line` | `src/ui/page.rs` |
| Count badge | `min-w-5 rounded-pill px-1.5 text-xs font-semibold tabular-nums`; active tab `bg-brand-600 text-on-brand`, idle tab `bg-surface-muted text-ink-muted` | `src/ui/page.rs`, `src/ui/filter.rs` |
| Form control (input, select, textarea) | `w-full rounded-control border bg-surface px-3 text-base text-ink placeholder:text-ink-subtle`; idle `border-line-strong`, invalid `border-danger`; focus `outline-2 outline-offset-0 outline-brand-600`; disabled `bg-surface-muted text-ink-subtle` | `src/ui/form.rs` |
| Input / select height | Input `h-11.5` (46 px) · select `h-11.5 appearance-none pr-11`, chevron at `right-3` · textarea `min-h-24 resize-y py-2.5` | `src/ui/form.rs` |
| Field frame | `flex flex-col gap-1.5`; label `text-sm font-medium text-ink`, with `hide_label` the label becomes `sr-only` (the visible question lives elsewhere, e.g. a `DrawerSection`); help `text-sm text-ink-muted`; counter `text-xs tabular-nums text-ink-muted`; error `text-sm text-danger-fg` with a 14 px alert icon | `src/ui/form.rs` |
| Search | `h-10 w-full rounded-control border border-line-strong bg-surface pr-10 pl-10 text-sm text-ink` (not resized to 46 px), magnifier at `left-3` | `src/ui/filter.rs` |
| DataTable | Container `overflow-hidden rounded-card border border-line bg-surface` (no shadow; callers may add one); `<table>` `text-base`; header row `bg-surface-muted` | `src/ui/table.rs` |
| DataTable cells | Header `h-15 px-4 text-base font-semibold whitespace-nowrap text-ink-muted` (60 px); body `h-16 border-t border-line px-4 py-2 align-middle text-ink` (64 px); actions column `h-15 w-14 px-2` / `h-16 w-14 px-2 py-2`; row `bg-surface hover:bg-canvas`, selected `bg-brand-50` | `src/ui/table.rs` |
| Avatar | `rounded-pill bg-brand-100 font-semibold text-brand-700`; Xs 24 · Sm 32 · Md 40 · Lg 48 · Xl 64; presence dot `ring-2 ring-surface` | `src/ui/avatar.rs` |
| Menu | `rounded-control border border-line bg-surface py-1 shadow-overlay min-w-48`; item `px-3 py-2 text-sm font-medium` | `src/ui/menu.rs`, `src/shell/topbar.rs` |
| Drawer | Panel `bg-surface shadow-overlay max-w-drawer sm:rounded-l-card` (left side `max-w-sidebar sm:rounded-r-card`); overlay `bg-ink/50`; header `h-18 border-b border-line pl-6 pr-4` (72 px), title `text-base font-semibold text-ink`; body `p-6`, sections `flex flex-col gap-6`; footer `border-t border-line px-6 py-4` | `src/ui/drawer.rs` |
| DrawerSection | `flex flex-col gap-2 rounded-card bg-surface-muted p-4`; question `<h3>` `text-base font-semibold text-ink`; help `text-sm text-ink-muted` | `src/ui/drawer.rs` |
| Empty state | Icon in a `size-14 rounded-pill bg-brand-50 text-brand-600` circle, title `text-base font-semibold`, help `text-sm text-ink-muted` | `src/ui/feedback.rs` |
| Skeleton | `motion-safe:animate-pulse`, `bg-surface-muted` blocks | `src/ui/feedback.rs` |
| Shell frame | Root `min-h-screen bg-canvas text-ink`; top bar across the full width, sidebar and content below it | `src/layout.rs` |
| Top bar | `sticky top-0 z-30 flex h-topbar w-full items-center justify-between gap-4 border-b border-line bg-surface px-4` (72 px); brand block `gap-2.5`; org mark `size-9 rounded-control bg-brand-600 text-lg font-bold text-on-brand`; org name `hidden truncate text-lg font-semibold text-ink sm:block` | `src/shell/topbar.rs` |
| Top bar action | `inline-flex h-10 gap-1.5 rounded-control border border-brand-600 bg-surface px-3 text-sm font-semibold text-brand-600 hover:bg-brand-50 lg:min-w-26`; 16 px icon, label `sr-only lg:not-sr-only` | `src/shell/topbar.rs` |
| Top bar avatar trigger | `rounded-pill p-1 pr-2 text-ink hover:bg-surface-muted`; name `text-sm font-medium`, role `text-xs text-ink-muted` | `src/shell/topbar.rs` |
| Sidebar | `lg:sticky lg:top-topbar w-sidebar h-[calc(100vh_-_var(--spacing-topbar))]` (280 px; rail `w-rail`); collab `bg-sidebar-collab text-sidebar-collab-ink border-r border-line`; nav `px-4 pt-3 pb-6` (rail `px-3`) | `src/shell/sidebar.rs` |
| Sidebar entry | `flex h-12 items-center gap-2 rounded-card px-2 text-base font-semibold` (48 px row, radius 16, 16/600), 24 px icon; rows `space-y-3.25`; collab current `bg-sidebar-collab-active text-sidebar-collab-ink-active [&>svg]:text-brand-600`, idle `text-ink-muted hover:bg-surface-muted hover:text-ink`; admin current `bg-sidebar-admin-active text-white` | `src/shell/sidebar.rs` |
| Sidebar group title | `flex h-8 w-full justify-between gap-2 rounded-control px-2.5 text-xs font-semibold uppercase tracking-wide` + 16 px chevron, collapsible; collab `text-ink-muted hover:text-ink`, admin `text-sidebar-admin-ink-muted`; groups `mt-4 first:mt-0` | `src/shell/sidebar.rs` |
| Icons | Lucide line icons as inline SVG, `viewBox 0 0 24 24`, `stroke-width 2`, default 20 px | `src/ui/icon.rs` |

## Page-local patterns

These are not kit components; each page defines them in its own module.

| Pattern | Rule (classes) | Source |
| --- | --- | --- |
| Muro flat card | `rounded-card border border-line bg-surface` with no shadow (composer, posts, Celebraciones, shortcuts) | `src/muro/feed.rs`, `src/muro/aside.rs`, `src/muro/composer.rs`, `src/muro/page.rs` |
| Muro filter chip | `inline-flex h-10 gap-1.5 rounded-control border px-3 text-sm font-semibold text-brand-700` (40 px); idle `border-brand-100 bg-brand-50 hover:bg-brand-100`; pressed `border-brand-600 bg-brand-100` + 16 px check | `src/muro/aside.rs` |
| Muro date tabs | `-mb-px h-10 min-w-19 rounded-t-control border-b-2 px-2 text-sm font-semibold` | `src/muro/aside.rs` |
| Muro reaction | `inline-flex h-8 gap-1.5 rounded-pill border px-2.5 text-sm font-semibold tabular-nums` | `src/muro/feed.rs` |
| Muro comment input | `h-10 rounded-pill border border-line-strong bg-surface px-4 text-sm text-ink` | `src/muro/feed.rs` |
| Vacaciones balance card | `relative flex min-h-[147px] min-w-60 shrink-0 basis-full snap-start flex-col rounded-card border border-line bg-surface p-4 shadow-card`; as many whole cards as the carousel's width fits, by container query on the carousel (`@container`): 1, then 2 from `@lg`, 3 from `@3xl`, 4 from `@5xl`, 5 from `@7xl` (`@lg:basis-[calc((100%-8px)/2)]` … `@7xl:basis-[calc((100%-32px)/5)]`); title `text-base font-semibold text-ink` | `src/vacaciones/balances.rs` |
| Vacaciones carousel track | `flex snap-x snap-mandatory scroll-px-1 gap-2 overflow-x-auto p-1`, scrollbar hidden, `motion-safe:scroll-smooth`; cards snap to the start, one card per press | `src/vacaciones/balances.rs` |
| Vacaciones carousel buttons | Above the track, right-aligned (`mb-2 flex justify-end gap-2`): "Anteriores" (16 px chevron left) and "Siguientes" (16 px chevron right), with their words; `inline-flex h-8 gap-1 rounded-control border border-line-strong bg-surface px-2.5 text-sm font-semibold text-ink hover:bg-surface-muted`, `disabled:text-ink-subtle`; the one at an end is disabled, and both are hidden while every card fits | `src/vacaciones/balances.rs` |
| Vacaciones containers | The balances empty-state card and the calendar panel use `rounded-card border border-line bg-surface shadow-card`; the requests `DataTable` gets `class="mt-4 shadow-card"` | `src/vacaciones/balances.rs`, `src/vacaciones/page.rs`, `src/vacaciones/requests.rs` |

## Cambios desde la última sincronización

- Calendar: new tokens `--color-holiday-subtle` and `--color-holiday-fg` (holidays in the absence timeline, distinct from weekends). Sources: `style/tailwind.css`, `src/vacaciones/timeline_view.rs`.
- Vacaciones carousel: as many whole cards as fit (container queries, 1 to 5), not 2 per row and 4 from `lg`; the icon arrows (`size-10`, `shadow-overlay`) are now labelled "Anteriores"/"Siguientes" buttons, disabled at the ends and hidden when everything fits. Source: `src/vacaciones/balances.rs`.

- Top bar: full width (`w-full`), `px-4` at every breakpoint (was `px-4 lg:px-6`); the org name hides below `sm`; outline actions `h-10` added. Sources: `src/shell/topbar.rs`, `src/layout.rs`.
- Sidebar: rows `h-12 rounded-card px-2 gap-2 text-base font-semibold` with 24 px icons (were `h-11 rounded-xl px-3 gap-3 text-sm`); group titles `text-ink-muted` (were `text-ink-subtle`, which failed AA); nav `px-4`; sticky under the top bar, no logo block. Source: `src/shell/sidebar.rs`.
- DataTable: header `h-15 text-base font-semibold` (was `py-3 text-xs`), body cells `py-2`, table text `text-base` (was `text-sm`). Source: `src/ui/table.rs`.
- Form controls: `h-11.5` and `text-base` (were `h-10` and `text-sm`); new `hide_label` prop renders the label `sr-only`. Source: `src/ui/form.rs`.
- Drawer: header `h-18 pl-6 pr-4` (was `px-6 py-4`), title `text-base` (was `text-xl`), body `p-6` with `gap-6` (was `px-6 py-5`, `gap-4`), rounded outer corners from `sm`; `DrawerSection` question `text-base` (was `text-sm`) and `gap-2` (was `gap-3`). Source: `src/ui/drawer.rs`.
- Tabs: `h-10 px-2` (were `px-4 py-3`). Source: `src/ui/page.rs`.
- New "Page-local patterns" section for Muro and Vacaciones. Only Muro cards are flat; Vacaciones cards keep `shadow-card`.
- Not changed: Search stays `h-10 text-sm` (`src/ui/filter.rs`); buttons, pills, chips, avatar, menu, empty state and all tokens in `style/tailwind.css` are unchanged.
