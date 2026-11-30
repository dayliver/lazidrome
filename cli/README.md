# lazidrome-cli

A terminal player for Lazidrome. The **mpv** player produces the sound, and the CLI joins the web's "Connected devices" list as one device.
You can control it from the web or a phone, and the waybar `mpris` module, `playerctl`, and media keys also work.

## Install

```bash
sudo pacman -S mpv mpv-mpris        # mpv-mpris: waybar/playerctl integration
cargo install --path cli            # → ~/.cargo/bin/lazidrome-cli
lazidrome-cli login                 # press Enter at the server address prompt, then type the password
```

Same as the web settings screen: log in once with the password and you get a token valid for 30 days. Only the token is saved, not the password
(`~/.config/lazidrome-cli/config.json`, permissions 600). When it expires, run `lazidrome-cli login` again.

## Usage

```bash
lazidrome-cli                # run in standby (better as the systemd service below)
lazidrome-cli take           # bring the song playing on the phone etc. over here (continues from the same position)
lazidrome-cli play <query>   # search and play here
lazidrome-cli toggle|next|prev
lazidrome-cli status         # the song playing now (shows it even when another device is playing)
```

- **Standby makes no sound.** If you play something on the phone, it plays on the phone as before.
- To listen on the laptop, use **Send here** in the web player's device list, or `lazidrome-cli take`.
- To move it back to the phone, press "Play here" on the phone, and the laptop stops automatically.
- If it stays paused for 5 minutes, it gives up the "playing device" role. After that, playing on the phone sends the sound straight to the phone.
- `toggle/next/prev` act as a remote control while another device is playing.
- Play history, charts, and per-track volume adjustment work the same as in the web.

## Start automatically on login (systemd)

```bash
cp cli/contrib/lazidrome-cli.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now lazidrome-cli
journalctl --user -u lazidrome-cli -f     # logs
```

When the login expires, it exits with code 2 and the service stops. Run `lazidrome-cli login`, then `systemctl --user restart lazidrome-cli`.

## waybar

The `mpris` module (shown as the mpv player) is enough:

```jsonc
"mpris": {
  "player": "mpv",
  "format": "{status_icon} {artist} - {title}",
  "status-icons": { "playing": "▶", "paused": "⏸" },
  "on-click": "playerctl -p mpv play-pause",
  "on-scroll-up": "playerctl -p mpv next",
  "on-scroll-down": "playerctl -p mpv previous"
}
```

You can also make a custom module that uses `lazidrome-cli status`. It shows the song playing on the phone too:

```jsonc
"custom/lazidrome": { "exec": "lazidrome-cli status", "interval": 5, "on-click": "lazidrome-cli take" }
```

## Options

- `LAZIDROME_MPV_ARGS`: extra options passed to mpv. Example: `--audio-device=pipewire/alsa_output.usb-...`
- `lazidrome-cli login --server URL --name "device name"`

## How it works (for developers)

- It connects to the server's `/api/playback/ws` as one device, the same way the web does. With `transfer` (`take` and "Send here"), the server moves the queue and position to the target device.
- Only 3 tracks go into the mpv playlist: [previous, current, next]. That keeps gapless playback between tracks and makes `playerctl next/previous` work inside mpv.
  When the track changes, the CLI rebuilds the window around the new current track. The shuffle and repeat rules match the web (`frontend/src/stores/player.js`).
- If the audio device can't be opened, or 3 tracks fail in a row, playback stops (without this, it would skip through the queue in an instant and hammer the server).
