# Desktop spikes

M0 measurements and manual results for `desktop/`. See the desktop spec and
plan for the M0 gate.

## Task 3: GPUI shell spike

### What the spike contains

`desktop/crates/lapcraft-ui` exposes `run_shell()`, which starts one placeholder
window from `desktop/crates/lapcraft`.

- Sidebar sections `Library`, `Community`, `Record` and `Settings`, selected by
  `Modifier+1` through `Modifier+4`.
- `Modifier+K` opens the command palette. Typing filters the placeholder
  commands, Up and Down move the selection, Enter runs the command and Escape
  closes the palette and restores the previous focus owner.
- `F1` opens shortcut help and Escape closes it. The `F1` and `?` bindings are
  scoped to `Shell && !TextInput`, so they only open help outside text fields.
- Tab and Shift-Tab move through the focusable controls. Each focused control
  draws an accent border. Enter and Space activate focused buttons through
  GPUI keyboard click handling.
- A single-line text field uses `EntityInputHandler`, UTF-16 ranges, marked text
  for IME composition, arrow-key editing, Backspace, Delete and clipboard
  actions. Printable keys have no modifier-less global shortcut binding in the
  `TextInput` context.
- Overlays live on a stack. Escape closes only the topmost overlay and restores
  focus to the owner saved when that overlay opened. The palette does not open
  while help is the top overlay.
- `gpui` and `gpui_platform` are pinned to `=0.3.0` in
  `desktop/crates/lapcraft-ui/Cargo.toml` and locked in `desktop/Cargo.lock`.

### Automated verification on the virtualized Debian host

Date: 2026-12-23.

Host: virtualized Debian 13 with no owner hardware, no physical display server,
no human pointer or keyboard input and no macOS host.

Installed Debian packages for the GPUI 0.3 build:

```sh
build-essential pkg-config libfontconfig-dev libfreetype-dev libwayland-dev \
  libxkbcommon-dev libxcb1-dev libxkbcommon-x11-dev libx11-dev libvulkan1
```

Results with Rust 1.100.1 from `desktop/`:

- `cargo fmt --all --check`: passed.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`: passed.
- `cargo test --workspace`: passed, 14 `lapcraft-ui` tests and 1
  `lapcraft-conformance` test.
- `cargo run -p lapcraft`: started in headless mode without a window or display
  server and stayed in the event loop until an 8 second `timeout` stopped it.
  This is a startup and layout smoke check only, not a keyboard or visual test.

The CI workflow runs the same checks on Ubuntu 24.04 and macOS, checks Windows
compilation, and installs the Linux build packages in the Ubuntu jobs. Those
workflow jobs have not run on GitHub from this host.

### Manual macOS check: awaiting owner hardware

Status: not run. Requires the owner's Apple Silicon M5 Pro, 24 GB running
macOS with a physical keyboard and any installed input method.

Record date, macOS version and result here after running `cd desktop && cargo
run -p lapcraft` and completing the checklist with the pointer unused:

- [ ] Select each section by modifier shortcut.
- [ ] Open the palette and run every placeholder command by keyboard.
- [ ] Tab forward and backward through every focusable control.
- [ ] Type normal text, a dead-key character if the active layout supports one,
      and composed text if an input method is installed. Confirm no
      modifier-less shortcut fires.
- [ ] Dismiss the palette and help, then confirm focus returns where it was.

### Manual Linux check: awaiting owner hardware

Status: not run. Requires the T2 Intel Mac, 16 GB running Omarchy with the AMD
GPU disabled, in a Hyprland Wayland session and, if available, an X11 session.

Record Wayland, X11, compositor and GPU details here after running `cd desktop
&& cargo run -p lapcraft`, resizing the tiled window and repeating the keyboard
checklist with any installed input method. If GPUI cannot satisfy a keyboard
requirement, record the failing case and a proposed fix or alternative before
claiming the gate passed.

- [ ] Hyprland Wayland session: date, compositor version, GPU details, result.
- [ ] X11 session, if available: date, compositor or window manager, GPU
      details, result.
- [ ] Resize the tiled window and repeat the keyboard checklist.

### Windows compile check

Status: not run locally. The Windows job in
`.github/workflows/desktop.yml` runs `cargo check --workspace --all-targets`.
Windows does not launch the app in M0.
