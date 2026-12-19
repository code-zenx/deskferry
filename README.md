<div align="center">

<img src="docs/images/icon.png" width="88" height="88" alt="" />

# DeskFerry

**One keyboard and mouse for the Mac, Linux and Windows machines on your desk.**

[Install](#install) · [Set up](#set-up) · [Everyday use](#everyday-use) · [Under the hood](#under-the-hood) · [Contributing](#contributing)

[![Release](https://img.shields.io/github/v/release/code-zenx/deskferry)](https://github.com/code-zenx/deskferry/releases/latest)
![License](https://img.shields.io/badge/license-GPL--3.0-blue)
![Platforms](https://img.shields.io/badge/platforms-macOS%20%7C%20Linux%20%7C%20Windows-8a6ff6)
![Rust](https://img.shields.io/badge/built%20with-Rust-dea584)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/desk-dark.svg" />
  <source media="(prefers-color-scheme: light)" srcset="docs/images/desk-light.svg" />
  <img src="docs/images/desk-dark.svg" alt="A Mac between a Windows and a Linux screen. The cursor moves off the Mac's edge onto the Linux screen, and the clipboard goes both ways. One keyboard and mouse sit in front of the Mac." />
</picture>

I work on a Mac with a Linux machine next to it, and I got tired of reaching
for a second keyboard. Barrier, the usual answer, can't capture input on
Hyprland, and lan-mouse didn't share the clipboard. So I built DeskFerry.

Push the cursor off the edge of your Mac's screen and it carries on, on the
next machine. Your keyboard follows it, and so does whatever you copied. It all
runs over your own network, encrypted, with no account and no cloud.

## What it does

- **Shares your keyboard and mouse.** Move the cursor across, or tap
  Ctrl+Option+Cmd to send them over.
- **Shares your clipboard.** Copy text or an image on one machine, paste it on
  another.
- **Turns a machine into an extra screen.** A Linux (Hyprland) or Windows
  machine can become a second monitor for the Mac.
- **Shows a machine's screen on your Mac.** View Screen plays its picture and
  sound in a window, and you can use the machine from there.
- **Stays quick and private.** About 2 ms from the Mac to another machine on a
  wired network. Only machines you have paired can connect, and nothing leaves
  your network.

## Install

| System | What else it needs |
| :--- | :--- |
| **macOS** 13 or newer | Nothing. This is the machine whose keyboard and mouse you share. |
| **Linux**, Hyprland or X11 | `wl-clipboard` to paste images on Wayland. GStreamer with VA-API for the extra screen and View Screen. |
| **Windows**, x64 | GStreamer, only for the extra screen and View Screen. |

Ready-made builds go on the
[Releases page](https://github.com/code-zenx/deskferry/releases/latest). The
latest one, v0.1.0, is older: it still says glide and has no Windows build.
Until the next release, build DeskFerry yourself. You need
[Rust](https://rustup.rs).

```sh
git clone https://github.com/code-zenx/deskferry.git
cd deskferry
```

- **Mac:** `bash contrib/bundle.sh` builds the app and puts it in Applications.
- **Linux:** `cargo build --release`, then
  `install -Dm755 target/release/deskferry ~/.local/bin/deskferry`. You need
  GStreamer's development packages, and `libxtst-dev` for X11.
- **Windows:** `cargo build --release` makes `target\release\deskferry.exe`.

<details><summary>Coming from glide?</summary>

DeskFerry used to be called glide. To move over:

- Update every machine at the same time. The two versions can't talk to each
  other.
- Your pairings carry over. On its first run, DeskFerry moves the old `glide`
  config folder to its new name.
- macOS asks for its permissions again, because the app's name changed.
- On Linux, replace `glide.service` with `contrib/deskferry.service`, and the
  `glide` binary with `deskferry`.

</details>

## Set up

The Mac is the one in charge. Every other machine pairs with it once.

1. **Give the Mac its identity.** In the `deskferry` folder on the Mac, run:

   ```sh
   ./target/release/deskferry init --name mymac --role server
   ```

2. **Open DeskFerry** from Applications. The first time, macOS asks for these
   permissions in System Settings → Privacy & Security:
   - Input Monitoring
   - Accessibility (called "Device Control and Data Access" on macOS 27)
   - Local Network
   - Screen Recording, for the extra screen

   DeskFerry doesn't start at login by itself.

3. **Pair another machine.** Click **Add Device…** in DeskFerry's menu. It
   copies a command. Paste it into a terminal on the other machine:

   ```sh
   deskferry join deskferry1+mymac+192.168.1.20:4242+<fingerprint>+<secret>
   ```

   The invite works once and expires after ten minutes. The Mac puts the new
   machine on a free screen edge, with no restart. Working over ssh? Run
   `deskferry invite` on the Mac to print the same command.

4. **Start DeskFerry on that machine.**
   - **Linux:** install the service, then start it with your session:

     ```sh
     cp contrib/deskferry.service ~/.config/systemd/user/
     systemctl --user daemon-reload
     ```

     On Hyprland, add these two lines to `hyprland.conf`:

     ```
     exec-once = systemctl --user import-environment WAYLAND_DISPLAY XDG_RUNTIME_DIR HYPRLAND_INSTANCE_SIGNATURE
     exec-once = systemctl --user start deskferry.service
     ```

     On Xfce or another X11 desktop, add an autostart entry that runs
     `sh -c "systemctl --user import-environment DISPLAY XAUTHORITY && systemctl --user restart deskferry.service"`.
   - **Windows:** run `deskferry run`.

Now push the cursor off the edge of the Mac's screen. Pair as many machines as
you like.

<details><summary>Pairing by hand instead</summary>

Run `deskferry init --name mybox --role client` on the other machine. Then add
each machine to the other's `~/.config/deskferry/config.toml`
(`%APPDATA%\deskferry\config.toml` on Windows). `deskferry fingerprint` prints
each machine's fingerprint.

```toml
[[peer]]
name = "mybox"
addrs = ["192.168.1.50:4242"]
position = "top"                        # the other machine lists the opposite side
fingerprint = "<fingerprint from the other machine>"
```

</details>

## Everyday use

**Moving between machines.** Push the cursor off the edge. Or tap
Ctrl+Option+Cmd on the Mac: your keyboard and mouse go across while the cursor
stays put, and the same keys bring them back. If the other machine stops
answering, Ctrl+Shift+Option+Cmd takes them back at once.

**The menu.** DeskFerry's menu bar icon lists every paired machine. Each one
has a submenu where you can:
- turn it on or off (off closes the connection)
- make it the extra screen
- open View Screen
- forget it, which removes the pairing on both sides

**View Screen.** Click the picture to drive that machine with the Mac's
keyboard and mouse. Switch away (Cmd+Tab, another Space) and they're the Mac's
again, while the picture keeps playing.

**Arranging screens.** Choose **Arrange Screens…** in the menu and drag the
screens into place. The other machine is updated for you. In the config file
this is `position`: the edge of your screen the other machine sits on (`left`,
`right`, `top` or `bottom`). Each side lists the opposite edge. With more than
one display, `display = 1` (or 2, 3…) picks the display that owns the edge.

**Status bars.** The menu bar icon shows what's going on. On Linux,
`deskferry status` prints the same thing: `● 1.8ms`, `→ mymac` or
`✕ offline`. See [contrib/waybar-deskferry.md](contrib/waybar-deskferry.md)
for waybar, or `contrib/deskferry-genmon.sh` for Xfce.

### Command line

`deskferry` is also the command line, on every system.

| Command | What it does |
| :--- | :--- |
| `deskferry init --name <name> --role server\|client` | Create the config and this machine's certificate |
| `deskferry invite` | On the Mac: print a one-time `deskferry join …` command |
| `deskferry join <token>` | Pair this machine with the Mac |
| `deskferry run` | Run without the menu bar |
| `deskferry status [--json] [--watch]` | Say what it's doing. `--json` is the shape waybar expects |
| `deskferry ctl pause\|resume\|release` | Steer the running app |
| `deskferry ctl peer on\|off\|forget <name>` | Turn a machine on or off, or forget it |
| `deskferry ctl extend <name>\|off` | Make a machine the extra screen |
| `deskferry ctl view <name>\|off` | Show a machine's screen on the Mac |
| `deskferry fingerprint` | Print this machine's certificate fingerprint |

## When something's off

- **macOS asks for permissions after every rebuild.** macOS forgets them when
  the app's signature changes. Sign it with a certificate, even a self-signed
  one, and `contrib/bundle.sh` will use it. The top of that file explains how.
- **A downloaded Mac app won't open.** Run
  `xattr -dr com.apple.quarantine /Applications/DeskFerry.app` once.
- **Images don't paste on Linux.** Another program reading the clipboard can
  cancel the paste. Look for stray `wl-paste --watch` processes.
- **Don't run lan-mouse at the same time.** It uses the same port and screen
  edges.

## What it can't do yet

- One machine drives the rest. The others can't drive each other, and the menu
  bar app, the extra screen and View Screen need the driving machine to be a Mac.
- The cursor doesn't land at the matching spot on the other screen.
- Cmd and Super aren't swapped between Mac and Linux.
- It doesn't find the Mac on its own. A machine reaches the Mac through the
  address in its invite.

## Under the hood

For the curious, and for anyone who wants to help.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/arch-dark.svg" />
  <source media="(prefers-color-scheme: light)" srcset="docs/images/arch-light.svg" />
  <img src="docs/images/arch-dark.svg" alt="DeskFerry on the Mac and on other machines, joined over the local network by QUIC: an input link both ways, an extended display connection from the Mac, and a View Screen connection to the Mac." />
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/stack-dark.svg" />
  <source media="(prefers-color-scheme: light)" srcset="docs/images/stack-light.svg" />
  <img src="docs/images/stack-dark.svg" alt="What macOS, Linux and Windows each use for input, clipboard, screen, video and sound, above the Rust core they share." />
</picture>

- **One codebase, a thin layer per system.** The protocol, the connections, the
  input and clipboard logic, and the rules for the extra screen and View Screen
  are written once, in Rust. They reach the operating system only through the
  `Platform` trait, and through the `VideoClient` traits for video. macOS,
  Linux and Windows each implement those once, in their own folder, and a build
  compiles only its own.
- **One link, split into lanes.** DeskFerry speaks QUIC. Pointer moves and pings
  go as datagrams, which are never resent, because a late mouse move is
  useless. Keys go on one reliable stream. Every clipboard item gets a stream
  of its own, so a big screenshot never holds up a key press. Video runs on a
  separate connection, so it can't queue in front of your typing.
- **No one in the middle.** Each machine makes its own certificate, and pairing
  swaps their fingerprints through a one-time invite. There's no account,
  server or certificate authority to trust.
- **Video that stays live.** The Mac hands each frame of its virtual screen
  straight to the hardware HEVC encoder, set up for real time. Between the
  encoder and the network sits a slot that holds one frame. When the network
  falls behind, frames are dropped rather than queued, so lag can't pile up.
  The bitrate follows the network: it drops when round trips grow or frames go
  missing, and climbs back once things settle. The other machine decodes on its
  GPU (VA-API or Direct3D 11) and shows each frame as soon as it lands.
- **Native where it can be.** The Mac side uses Apple's own frameworks and no
  extra libraries. Linux and Windows use GStreamer for video and sound. Windows
  loads it only when needed, so DeskFerry runs without it, just without the
  video features.
- **Small.** Release builds use LTO, strip their symbols and abort on panic.

  | Release binary (2026-12-19) | Size |
  | :--- | ---: |
  | macOS, arm64 | 3.8 MiB |
  | Linux, arm64 | 6.6 MiB |

## Contributing

Bug reports and pull requests are welcome. This is a home project, so small,
focused changes are the easiest to review.

1. Fork the repo on GitHub and clone your fork.
2. Make a branch: `git checkout -b my-change`
3. Make your change, then check it:

   ```sh
   cargo build
   cargo test
   cargo clippy --all-targets
   ```

4. Commit with a short, plain message, like `Fix cursor stuck at screen edge`.
5. Push and open a pull request. Say what you changed and why.

**Where things live:**

| Path | What's there |
| :--- | :--- |
| `src/` outside `platform/` | The core, the same on every system: protocol, connections, input session, clipboard sync, the rules for the extra screen and View Screen |
| `src/platform/mod.rs` | The `Platform` trait: everything the core asks of the operating system |
| `src/platform/video.rs` | The `VideoClient` traits: what Linux and Windows provide for the extra screen and View Screen |
| `src/platform/{macos,linux,windows}/` | One implementation per system. `unix.rs` holds what macOS and Linux share |
| `src/display/rate.rs` | How the video bitrate follows the network |
| `vendor/input-capture/` | lan-mouse's input capture, with the changes listed in `DESKFERRY-CHANGES.md` |

Code that only some systems run is marked by role, not by system: `app` (the
menu bar app), `video_host` and `video_client`, set in `build.rs`.

Good first things to work on:

- Land the cursor at the matching spot on the other screen
- Swap Cmd and Super between Mac and Linux
- Find the Mac on the network without an invite

**Pictures:** every picture in this README is drawn by
`python3 contrib/make-diagrams.py`, in a dark and a light version. Change its
data and run it again.

## Thanks

- [Barrier](https://github.com/debauchee/barrier), for the idea of one machine
  driving the others.
- [lan-mouse](https://github.com/feschber/lan-mouse), for the input capture and
  emulation code DeskFerry is built on.
- [TailRemote](https://github.com/LewisOrton/tailremote) by Lewis Orton, for
  the video ideas DeskFerry borrows, rewritten in Rust: lowering the bitrate
  when the network fills up, so fewer frames are dropped, spacing out keyframe
  requests, and falling back when the Mac's encoder refuses low-latency mode.
  Its README also showed how to explain a project like this.

## License

GPL-3.0, the same as the lan-mouse code it uses.
