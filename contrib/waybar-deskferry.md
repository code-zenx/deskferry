# waybar deskferry indicator

Shows deskferry link state in waybar. `deskferry status --json --watch` emits one waybar JSON
object per change; waybar applies the `class` field (`local`, `sending`, `receiving`,
`offline`) to the module widget.

## Module (`~/.config/waybar/config.jsonc`)

Add `"custom/deskferry"` to `modules-right` (placed before `"network"`, next to the other
connectivity modules) and define it:

```jsonc
  "custom/deskferry": {
    "exec": "~/.local/bin/deskferry status --json --watch",
    "return-type": "json",
    "tooltip": true
  },
```

No `interval` — `--watch` is a long-running process, waybar reads its stdout line by line.
Adjust the binary path per machine.

## Style (`~/.config/waybar/style.css`)

Catppuccin Mocha colours. GTK CSS: no custom properties, plain hex only.

```css
/* deskferry — keyboard/mouse share link; class comes from `deskferry status --json` */
#custom-deskferry {
  padding: 0 8px;
  margin: 0;
  color: #cdd6f4;
  font-size: 12px;
  border-left: 1px solid #313244;
}

#custom-deskferry label {
  font-family: "FiraCode Nerd Font Propo", sans-serif;
  min-width: 6rem;
}

#custom-deskferry.local {
  color: #cdd6f4;
}

#custom-deskferry.sending {
  color: #f9e2af;
}

#custom-deskferry.receiving {
  color: #89dceb;
}

#custom-deskferry.offline {
  color: #6c7086;
}
```

`min-width` on the label stops the bar jittering as the text changes between
`✕ offline`, `● 1.8ms` and `→ mymac`.

## Reload

```sh
bash ~/.config/waybar/reload.sh --reload
```

Verify: `pgrep -a -P $(pgrep -x waybar)` should list the `deskferry status --json --watch`
child, and the waybar log (`~/.cache/waybar-reload.log`) should contain no JSON parse
errors.
