# Oligisto

A desktop web browser written in Rust, on top of the
[Gosub](https://github.com/gosub-io/gosub-engine) engine. The interface is
[egui](https://github.com/emilk/egui), and [Vello](https://github.com/linebender/vello) paints the
pages on the GPU. There is no GTK, no Qt and no webview.

It is at an early stage: good for reading pages and filling in simple forms, not for everyday
browsing. The interface is in Spanish, English or Mandarin Chinese.

## Build and run

You need [rustup](https://rustup.rs), a C compiler and a GPU with Vulkan. No system development
libraries are required.

Without a GPU, Mesa can run Vulkan in software (llvmpipe), but the browser may freeze on a blank page
at startup: seen with Mesa 26.1.6, it is a deadlock inside the driver.

```bash
cargo run --release                      # home page
cargo run --release -- gosub.io          # open an address
cargo run --release -- --incognito       # private window
cargo run -- --profile /tmp/test         # use a separate profile
```

`rust-toolchain.toml` pins the Rust version. The first build downloads and compiles the whole
engine, which takes a few minutes.

`RUST_LOG=debug` shows what the engine is doing.

## The interface

It follows the idea behind [Zen](https://zen-browser.app): the page takes up nearly the whole
window, and everything else shows up when it is needed.

- **The sidebar is hidden.** It slides in when the mouse reaches the left edge, and `Ctrl+B` pins
  it. It holds the tabs, the bookmarks, navigation, the menu and the window buttons.
- **The bookmark bar is hidden too**, at the right edge. It works the same way, lists the bookmarks
  by name, and `Ctrl+Shift+B` pins it. In a narrow window it floats even if it is pinned.
- **The address bar floats** over the page. `Ctrl+L` opens it with the current address and
  `Ctrl+T` opens it empty, for a new tab.
- **The window has no system frame.** Drag its top edge or any gap in the sidebar to move it, and
  double-click there to maximize it.

| Shortcut | |
|---|---|
| `Ctrl+T` / `Ctrl+W` / `Ctrl+Shift+T` | Open, close and reopen a tab |
| `Ctrl+Tab`, `Ctrl+1`…`9` | Switch tabs |
| `Ctrl+L` or `Alt+D` | Open the address bar |
| `Ctrl+B` | Pin or hide the sidebar |
| `Ctrl+Shift+B` | Pin or hide the bookmark bar |
| `Ctrl+Shift+P` | New private window |
| `Ctrl+H` | History |
| `Ctrl+,` | Settings |
| `Alt+←` / `Alt+→` | Back and forward |
| `Ctrl+R` or `F5`, `Ctrl+Shift+R` | Reload, and reload bypassing the cache |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | Zoom |
| `Ctrl+D` | Add or remove a bookmark |
| `Ctrl+click` or middle click | Open a link in another tab |

## What it does

- Tabs, zoom, forms, clipboard, context menu and downloads.
- An address bar that tells addresses from searches (`? text` forces a search) and suggests
  bookmarks and visited pages, which can be forgotten right there.
- History by day, with search, and a way to forget one page or all of them.
- Settings: language, theme, both bars, default zoom, search engine, downloads folder, and clearing the history
  or the cookies and site data.
- Web pages that have a dark version follow the theme of the browser.
- Error pages that explain what went wrong, invalid certificates included.

### Your data

The profile lives in `~/.local/share/oligisto`: settings, bookmarks, history, cookies and
`localStorage`.

**A private window** is a separate process that keeps visited pages, cookies and site data in
memory only, so they are gone when it closes. It does share the bookmarks and the settings with the
regular windows, and the files you download stay. It does not hide what you do from the sites you
visit or from your internet provider.

## What is missing

- **JavaScript.** The engine has initial support through V8, which is off here: it only works
  without isolating the process that renders the page.
- **Searching, some of the time.** DuckDuckGo, the default search engine, is used through its Lite
  version, which works without JavaScript. It may still ask you to pick some images before it shows
  the results, and Brave may ask for a captcha too. Settings take any other engine that works
  without JavaScript.
- **Isolated rendering.** On Linux the engine runs the network, cookies, storage and image decoding
  in sandboxed processes, but with Vello the HTML and CSS are handled in the main process. Keep that
  in mind before opening pages you do not trust.
- Find in page, text selection, date and colour pickers, and restoring tabs on startup.
- Audio, video, and CSS animations and transforms: the engine does not have them yet.

## The code

| File | |
|---|---|
| `src/main.rs`, `src/cli.rs` | Startup and command line |
| `src/engine.rs` | Starts Gosub, creates tabs and brings its events to the interface thread |
| `src/gpu.rs` | Lends egui's wgpu device to Vello |
| `src/app.rs` | Browser state, engine events and shortcuts |
| `src/app/ui.rs` | The page, notices and downloads |
| `src/app/sidebar.rs`, `src/app/omnibox.rs` | The sidebar and the address bar |
| `src/app/bookmarks.rs`, `src/app/drawer.rs` | The bookmark bar, and how both bars hide and show |
| `src/app/panels.rs` | Settings and history |
| `src/app/window.rs`, `src/app/theme.rs` | The frameless window, and colours, typeface and icons |
| `src/tab.rs`, `src/keys.rs` | Each tab, and keyboard translation |
| `src/address.rs` | Address or search |
| `src/text.rs` | What the interface says, in every language |
| `src/pages.rs`, `src/load_error.rs` | Home and error pages |
| `src/profile.rs`, `src/settings.rs`, `src/history.rs`, `src/downloads.rs` | Data on disk and downloads |

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

### Updating the engine

Gosub does not publish releases, so `Cargo.toml` pins it to a commit. To change it:

1. Put the new commit in the `rev` of the three `gosub_*` dependencies.
2. Copy the `[patch.crates-io]` section from the engine's `Cargo.toml`: Cargo does not inherit
   patches from a dependency.
3. Check that `eframe`, `vello` and `rusqlite` are still on the versions the engine uses. The first
   two share wgpu types with it, and only one copy of SQLite can be linked.
4. Run the tests. The history reads the engine's tables directly, and one of them checks that they
   have not changed.

## Credits

The typeface is [Inter](https://rsms.me/inter/), with
[Noto Sans SC](https://github.com/notofonts/noto-cjk) for Chinese, cut down to the characters of
GB 2312. Both are under the OFL licence, in `assets/fonts`. The icons are from
[Phosphor](https://phosphoricons.com).

## License

Oligisto is under the [MIT license](LICENSE). The typefaces keep their own OFL license:
[Inter](assets/fonts/Inter-OFL.txt) and [Noto Sans SC](assets/fonts/NotoSansSC-OFL.txt).
