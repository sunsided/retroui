# retroui

A desktop in the style of Windows 3.11, written in Rust with [egui](https://github.com/emilk/egui).
It runs as a native window and in the browser, and adapts to the size and pixel density of either.

**[Try it in the browser](https://sunsided.github.io/retroui/)**

[![A desktop with Program Manager, Solitaire, Tiles, Dungeon and Mouse in overlapping windows](docs/screenshot.png)](https://sunsided.github.io/retroui/)

```sh
task run     # native
task web     # browser, http://localhost:8080
task test
task check   # formatting, lints and docs
```

All programs are WebAssembly modules, so you also need that target for the native version:
`rustup target add wasm32-unknown-unknown`.

The commands behind these [tasks](https://taskfile.dev) are in `Taskfile.dist.yaml`.

It comes with Notepad, Paintbrush, Calculator, Clock, Minesweeper, Reversi, Mastermind, Solitaire,
Dungeon, Tiles, Mouse and Walls.

In Program Manager you can drag icons to any place in their group, where they stay also after a
restart. "Arrange Icons" in the menu "Window" lines up the active group again.

## Files

Notepad and Paintbrush save into a storage of their own. Natively that is the folder `retroui` in
your data folder (on Linux `~/.local/share/retroui`), in the browser it is the local storage of the
page. The browser asks nothing when you close the tab, so save before that.

Names can be long and use any script. The ones that would have fit on a DOS disk are shown in
capitals. "Delete..." in the dialogs to open and save removes a file, which makes room in the browser:
it usually has only about 5 MB for everything.

## Writing a program

A program is an `Application` from the crate `crates/retroui-app`, which is all it depends on:

```rust
use retroui_app::{Application, Border, Image, Layout, Ui, elements::{button, column, label}, vec2};

#[derive(Default)]
struct Counter(u32);

impl Application for Counter {
    fn title(&self) -> String {
        "Counter".into()
    }

    fn icon(&self) -> Image {
        Image::new(include_str!("icon.txt")) // 32 lines with 32 hexadecimal digits, one per pixel
    }

    fn layout(&self) -> Layout {
        Layout::fixed(Border::Fixed, vec2(120.0, 80.0))
    }

    fn ui(&mut self, ui: &mut Ui) {
        let text = format!("{} clicks", self.0);
        let content = column([label(text), button("More", 1)]).gap(8.0).padding(12.0, 12.0);

        for more in ui.show(ui.client(), content) {
            self.0 += more;
        }
    }
}
```

There is no loop to write: retroui calls `ui` whenever the window has to be drawn or something
happens. Rows and columns are one way to fill the window. The others are components at fixed places
(`ui.button(rect, "OK")`), and drawing and reading the pointer directly (`ui.fill`, `ui.images`,
`ui.area`), as Solitaire does. They can be mixed.

A window can contain further windows, like the groups of Program Manager: `ui.windows` draws them
and takes care of moving, resizing and minimizing (see `retroui_app::windows`).

To add it to retroui, make it a library in `programs/` with an icon in `assets/icon.txt`, export it
from a crate in `modules/` as below, and list it in `build.rs` and `src/programs.rs`.

To run it without changing retroui, export it from a crate of the type `cdylib` and build that for
`wasm32-unknown-unknown`:

```rust
retroui_app::export!(|_system| Box::new(Counter::default()));
```

`modules/runner` does that with a program that starts others; `task module:build` builds it. The
`.wasm` file runs when you drop it on the desktop, natively and in the browser. Natively, files in
the folder `apps` next to your saved files (on Linux `~/.local/share/retroui/apps`) also appear in the group
"Applications" at the next start.

A loaded program cannot reach anything but its window, messages, the clipboard, files with its own
name such as `winmine.ini` for `winmine.wasm`, and files you choose in a dialog. If it crashes, hangs or uses
too much memory, only its windows close. If it refuses to close, choose "End Task" in the Task List
twice. Its own files are all whose names start with its name and a dot, so do not call a module
`untitled.wasm`. They may take 1 MiB together.

### Bundled programs

All programs of retroui are modules as well. `build.rs` compiles them, and each one is only loaded
when it starts: the page downloads `modules/sol.wasm` for Solitaire, and the native version reads that
file from the folder `modules` next to the executable. If there is none, as with `task run`, it takes
the files from `target/modules`. To give the native version to someone, copy
`target/modules/wasm32-unknown-unknown/release/*.wasm` into such a folder.

They are trusted more than other modules: their limits only catch mistakes, and "End Task" never
closes them without asking.

### Messages

Windows can talk to each other, in the spirit of `PostMessage` and DDE. A program offers a service
by naming it in `Application::service`. Others find it and send it a topic with some data:

```rust
const TOTAL: Topic = Topic::Custom(0);

if let Some(peer) = system.find("ledger").first() {
    system.post(peer, TOTAL, "2026")?; // arrives at `on_message` in the next frame
}
```

A topic is a number: programs choose their own with `Topic::Custom`, and the others belong to
retroui. The data is bytes, and may be text.

The receiver gets the sender along with the message and answers in the same way. Nothing waits for
an answer. `on_disconnect` tells when the other window is gone.

The desktop offers the service `shell`, which lists and runs programs (see `retroui_app::SHELL`). If
a loaded program wants to run something, you are asked first. `modules/runner` is an example for
that.

### Workers

All windows share one thread, so a program must not compute for long. For that it can fork:

```rust
if let Some(worker) = system.fork() {
    system.post(&worker, SEARCH, position)?; // arrives at `on_work` in the worker
}
```

A worker is a second copy of the module without a window and with a memory of its own. It may take as
long as it needs, but can do nothing except compute and answer with messages, which arrive at
`on_message`. `system.kill(worker)` ends it at once, and it never outlives its window. A crash only
ends the worker, and `on_disconnect` tells. `fork` returns `None` where there are no workers, so a
program has to manage without. Reversi does its thinking this way.

The worker starts through the same `export!` as the window. `system.parent()` tells them apart: it is the
window that has made the worker, and `None` in the window itself.

Natively a worker is a thread with the interpreter. In the browser it is a Web Worker, where the
browser runs the module by itself.

### The shell

Program Manager uses the service `shell`, too. It is an `Application` like any other
(`programs/program-manager`) and a module, but a part of retroui, as it is always needed. It and
the bundled programs may run others without asking, and end the session. If the module ever crashes, the same
program without WebAssembly takes over.

## Window manager

The window manager is a crate of its own, `crates/retroui-wm`. It knows nothing of egui or
Windows 3.11: it keeps track of the windows and works out what dragging, tiling or minimizing does
to them, and leaves drawing and input to a frontend. The one for egui is `src/frame.rs`.

## Keys

| Key | Effect |
| --- | --- |
| Alt + underlined letter | Open a menu |
| Ctrl+F4, Ctrl+F6 | Close the window, activate the next one |
| Tab, then Space or Enter | Go to a button or check box, and press it |
| Shift+F4, Shift+F5 | Tile or cascade the program groups |

Browsers reserve some of these for themselves, for example Ctrl+F4 to close the tab. The menus
reach everything by mouse or touch as well.

A double click on the desktop opens the Task List. It also shows the workers of each program and
whether they are busy. "End Task" ends them at once.

## License

[EUPL-1.2](LICENSE), except for the fonts.

`assets/*.ttf` are traced from the bitmap fonts of the [Wine](https://www.winehq.org/) project with
`tools/trace_fonts.py`, and stay under its license, the
[LGPL 2.1 or later](assets/LICENSE-fonts.txt). 
`assets/unifont/` is [GNU Unifont](https://unifoundry.com/unifont/) 16.0.04, used under the
[SIL Open Font License 1.1](assets/unifont/OFL.txt), for all characters the other fonts do not have.
`emoji.otf` is the part U+1F000 to U+1FAFF of `unifont_upper.otf`.

The icons, cards and other sprites were drawn for this project.
