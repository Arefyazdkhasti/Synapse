---
name: "Agent Workspace"
description: "Editorial-precision light-mode design system for a macOS local multi-agent desktop client with shared conversation timelines, delegation cards, and human-in-the-loop approvals."
---

## Overview

Agent Workspace is a native macOS desktop client (Tauri 2 + React) built for a single software developer orchestrating local CLI agents (`Gemini`, `Codex`, `Claude`) in one shared conversation. The interface pairs an editorial, high-legibility light-mode canvas with tactile tonal layering so long technical analyses, code paths, and delegation approvals remain effortless to scan without visual fatigue.

## Colors

A warm alabaster surface (`#FCF9F9`) grounds the three-pane workspace, paired with a deep crimson primary (`#780026`) for primary human actions and approvals, cobalt secondary (`#1D4ED8`) for Codex and technical validation accents, and deep forest tertiary (`#004231`) for completed states and Gemini synthesis.

```yaml
colors:
  success: "#005C45"
  warning: "#B45309"
  agent-gemini: "#1D4ED8"
  agent-codex: "#005C45"
  agent-claude: "#9F1239"
  light:
    primary: "#780026"
    on-primary: "#FFFFFF"
    primary-container: "#9F1239"
    on-primary-container: "#FFADB6"
    secondary: "#1D4ED8"
    on-secondary: "#FFFFFF"
    secondary-container: "#4069F2"
    on-secondary-container: "#FFFBFF"
    tertiary: "#004231"
    on-tertiary: "#FFFFFF"
    tertiary-container: "#005C45"
    on-tertiary-container: "#88D2B5"
    error: "#BA1A1A"
    on-error: "#FFFFFF"
    error-container: "#FFDAD6"
    on-error-container: "#93000A"
    background: "#FCF9F9"
    on-background: "#1B1B1C"
    surface: "#FCF9F9"
    surface-dim: "#DCD9D9"
    surface-bright: "#FCF9F9"
    surface-container-lowest: "#FFFFFF"
    surface-container-low: "#F6F3F3"
    surface-container: "#F0EDED"
    surface-container-high: "#EAE7E7"
    surface-container-highest: "#E4E2E2"
    on-surface: "#1B1B1C"
    surface-variant: "#FDDADC"
    on-surface-variant: "#594143"
    outline: "#8C7072"
    outline-variant: "#E0BEC1"
    inverse-surface: "#303031"
    inverse-on-surface: "#F3F0F0"
    inverse-primary: "#FFB2BA"
  dark:
    primary: "#FFB2BA"
    on-primary: "#670020"
    primary-container: "#9F1239"
    on-primary-container: "#FFADB6"
    secondary: "#B7C4FF"
    on-secondary: "#002682"
    secondary-container: "#0040CB"
    on-secondary-container: "#B2C0FF"
    tertiary: "#8BD5B8"
    on-tertiary: "#003829"
    tertiary-container: "#005C45"
    on-tertiary-container: "#88D2B5"
    error: "#FFB4AB"
    on-error: "#690005"
    error-container: "#93000A"
    on-error-container: "#FFDAD6"
    background: "#131314"
    on-background: "#E4E2E2"
    surface: "#131314"
    surface-dim: "#131314"
    surface-bright: "#393939"
    surface-container-lowest: "#0E0E0F"
    surface-container-low: "#1B1B1C"
    surface-container: "#1F2020"
    surface-container-high: "#2A2A2A"
    surface-container-highest: "#353535"
    on-surface: "#E4E2E2"
    surface-variant: "#594143"
    on-surface-variant: "#E0BEC1"
    outline: "#A8898C"
    outline-variant: "#594143"
    inverse-surface: "#E4E2E2"
    inverse-on-surface: "#303031"
    inverse-primary: "#B32446"
```

## Typography

**Albert Sans** anchors window titles and section headers, **Commissioner** carries all conversational prose and UI labels (paired with **Vazirmatn** in CSS fallback for crisp Persian glyph rendering), and **Source Code Pro** renders file paths, slash commands, CLI flags, and event identifiers.

```yaml
typography:
  headline-lg:
    fontFamily: "Albert Sans"
    fontSize: 22px
    fontWeight: 700
    lineHeight: 28px
    letterSpacing: -0.25px
  headline-md:
    fontFamily: "Albert Sans"
    fontSize: 17px
    fontWeight: 600
    lineHeight: 24px
    letterSpacing: -0.1px
  headline-sm:
    fontFamily: "Albert Sans"
    fontSize: 14px
    fontWeight: 600
    lineHeight: 20px
    letterSpacing: 0px
  body-lg:
    fontFamily: "Commissioner"
    fontSize: 15px
    fontWeight: 400
    lineHeight: 24px
    letterSpacing: 0px
  body-md:
    fontFamily: "Commissioner"
    fontSize: 13px
    fontWeight: 400
    lineHeight: 20px
    letterSpacing: 0px
  body-sm:
    fontFamily: "Commissioner"
    fontSize: 12px
    fontWeight: 400
    lineHeight: 18px
    letterSpacing: 0px
  label-lg:
    fontFamily: "Commissioner"
    fontSize: 13px
    fontWeight: 600
    lineHeight: 18px
    letterSpacing: 0px
  label-md:
    fontFamily: "Commissioner"
    fontSize: 12px
    fontWeight: 500
    lineHeight: 16px
    letterSpacing: 0px
  label-sm:
    fontFamily: "Commissioner"
    fontSize: 12px
    fontWeight: 500
    lineHeight: 14px
    letterSpacing: 0.1px
  mono-md:
    fontFamily: "Source Code Pro"
    fontSize: 12px
    fontWeight: 500
    lineHeight: 18px
    letterSpacing: 0px
  mono-sm:
    fontFamily: "Source Code Pro"
    fontSize: 12px
    fontWeight: 500
    lineHeight: 16px
    letterSpacing: 0px
```

## Layout & Spacing

The macOS desktop shell uses a fixed three-pane grid: a `260px` Navigation Sidebar, a flexible Main Conversation Timeline (`1fr`) with generous `24px` vertical turn gaps, and a `320px` Context & Approval Inspector. All spacing derives from a `4px` base unit.

```yaml
spacing:
  gutter-xs: 4px
  gutter-sm: 8px
  gutter-md: 12px
  gutter-lg: 16px
  gutter-xl: 24px
  section: 32px
  page-margin: 16px
```

## Elevation & Depth

Hierarchy relies on tonal surface stepping (`surface-container-low` for sidebars, `surface` for the main timeline, `surface-container-lowest` for message and delegation cards) bounded by `1px` `outline-variant` hairline borders. Only active Human Approval cards and the bottom command composer carry subtle ambient shadows so urgent decisions stand out cleanly.

## Shapes

Soft Tactile geometry gives technical containers an approachable, native macOS feel: `12px` (`md`) on message, delegation, and inspector cards; `8px` (`DEFAULT`) on buttons, inputs, and sidebar items; `6px` (`sm`) on inline code chips and status tags; and `9999px` (`full`) on agent status indicators and slash-command pills.

```yaml
rounded:
  sm: 6px
  DEFAULT: 8px
  md: 12px
  lg: 16px
  full: 9999px
```

## Motion & Micro-interaction

Motion is crisp and functional. Interactive hover/active transitions settle in `100ms`, while new timeline events and approval drawers enter smoothly over `220ms`. Nothing loops decoratively; streaming indicators use a subtle static or reduced-motion-safe state badge.

```yaml
motion:
  state-change:
    duration: 100ms
    delay: 0ms
    timingFunction: ease-out
  surface-enter:
    duration: 220ms
    delay: 0ms
    timingFunction: cubic-bezier(0.2, 0, 0, 1)
  surface-exit:
    duration: 150ms
    delay: 0ms
    timingFunction: cubic-bezier(0.3, 0, 1, 1)
```

## Voice & Content Strategy

UI chrome, conversation labels, and action buttons are written in clear, direct Persian (`dir="rtl"`), while CLI names (`Gemini`, `Codex`, `Claude`), file paths (`lib/core/router.dart`), slash commands (`/gemini`, `/codex`, `/claude`), and event identifiers remain in English (`dir="ltr"`). Action buttons use concrete verb phrases (e.g., «تأیید و اجرای Codex» / «رد درخواست») rather than generic confirmations.

## Components

Component implementations live as individual HTML sticker sheet files in
`components/`. Each file contains the canonical, styled HTML components with
`<!-- COMPONENT: name -->` comment markers. Read each file before use.

- **Badge** → `@components/badge.html` — `badge-numeric`, `badge-dot`
- **Button** → `@components/button.html` — `button-primary`, `button-icon`, `button-with-icon`
- **Card** → `@components/card.html` — `card-elevated`, `card-action`, `card-interactive`, `card-interactive-2`
- **Input Field** → `@components/input-field.html` — `input-field-text`, `input-field-icon`
- **Typography** → `@components/typography.html` — `typography-display`, `typography-body`, `typography-label`
