# Nexo — design system (sync)

Captured read-only from the project sources on 2026-12-04. Nothing here is invented:
every row names the file it comes from.

- Tokens: `style/tailwind.css` (`@theme static`, Tailwind v4). Each token's **Value** is
  copied from that file. Most values point at the Tailwind v4 default palette
  (`var(--color-slate-50)`, …), which `style/tailwind.css` loads with `@import "tailwindcss"`.
  **Resolved** gives the color that palette entry stands for in Tailwind v4 (oklch). Artboards
  use the resolved value.
- Fonts: `public/fonts/InterVariable.woff2`, `public/fonts/InterVariable-Italic.woff2`
  (Inter 4.1, SIL OFL, `public/fonts/Inter-LICENSE.txt`), declared with `@font-face` in `style/tailwind.css`.
- Component rules: class strings in `src/ui/*.rs` and `src/shell/*.rs`.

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
| `text-xl font-semibold` | `1.25rem` / `1.75rem`, 600 | Drawer title | `src/ui/drawer.rs` |
| `text-lg font-semibold` | `1.125rem` / `1.75rem`, 600 | Organization name in the top bar | `src/shell/topbar.rs` |
| `text-base font-semibold` | `1rem` / `1.5rem`, 600 | Card title (`Card` `<h2>`), empty-state title | `src/ui/card.rs`, `src/ui/feedback.rs` |
| `text-base` | `1rem` / `1.5rem`, 400 | Page subtitle (`text-ink-muted`) | `src/ui/page.rs` |
| `text-sm font-semibold` | `0.875rem` / `1.25rem`, 600 | Buttons, tabs | `src/ui/button.rs`, `src/ui/page.rs` |
| `text-sm font-medium` | `0.875rem` / `1.25rem`, 500 | Sidebar entries, chips, menu items | `src/shell/sidebar.rs`, `src/ui/card.rs`, `src/ui/menu.rs` |
| `text-sm` | `0.875rem` / `1.25rem`, 400 | Inputs, selects, textareas | `src/ui/form.rs` |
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

Also in use: `rounded-xl` (`0.75rem`, Tailwind default), the sidebar entry pill in `src/shell/sidebar.rs`.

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
`gap-4` 16 px, card padding `p-5` 20 px, header `mb-6` 24 px.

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
| Tabs | `rounded-t-control border-b-2 px-4 py-3 text-sm font-semibold`; active `border-brand-600 bg-brand-50 text-brand-700`; idle `text-ink-muted hover:bg-surface-muted`; list `border-b border-line` | `src/ui/page.rs` |
| Count badge | `min-w-5 rounded-pill px-1.5 text-xs font-semibold tabular-nums bg-brand-600 text-on-brand` | `src/ui/page.rs`, `src/ui/filter.rs` |
| Input / select | `h-10 rounded-control border border-line-strong bg-surface px-3 text-sm text-ink`; invalid `border-danger` | `src/ui/form.rs` |
| Search | `h-10 rounded-control border border-line-strong pl-10 pr-10`, magnifier at `left-3` | `src/ui/filter.rs` |
| Avatar | `rounded-pill bg-brand-100 font-semibold text-brand-700`; Xs 24 · Sm 32 · Md 40 · Lg 48 · Xl 64; presence dot `ring-2 ring-surface` | `src/ui/avatar.rs` |
| Menu | `rounded-control border border-line bg-surface py-1 shadow-overlay min-w-48`; item `px-3 py-2 text-sm font-medium` | `src/ui/menu.rs`, `src/shell/topbar.rs` |
| Drawer | `bg-surface shadow-overlay max-w-drawer`; overlay `bg-ink/50`; header `px-6 py-4 border-b`; form block `rounded-card bg-surface-muted p-4` | `src/ui/drawer.rs` |
| Empty state | Icon in a `size-14 rounded-pill bg-brand-50 text-brand-600` circle, title `text-base font-semibold`, help `text-sm text-ink-muted` | `src/ui/feedback.rs` |
| Skeleton | `motion-safe:animate-pulse`, `bg-surface-muted` blocks | `src/ui/feedback.rs` |
| Top bar | `h-topbar border-b border-line bg-surface px-4 lg:px-6`; org mark `size-9 rounded-control bg-brand-600 text-on-brand` | `src/shell/topbar.rs` |
| Sidebar entry (collab) | `h-11 rounded-xl px-3 gap-3 text-sm`; current `bg-sidebar-collab-active text-sidebar-collab-ink-active font-semibold`; idle `font-medium hover:bg-surface-muted` | `src/shell/sidebar.rs` |
| Sidebar group title | `text-xs font-semibold uppercase tracking-wide text-ink-subtle` + chevron, collapsible | `src/shell/sidebar.rs` |
| Icons | Lucide line icons as inline SVG, `viewBox 0 0 24 24`, `stroke-width 2`, default 20 px | `src/ui/icon.rs` |
