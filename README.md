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
`rustup target add wasm32-unknown-unknown`. On Linux, sound needs the headers of ALSA, which are in the
package `libasound2-dev` or `alsa-lib-devel`.

The commands behind these [tasks](https://taskfile.dev) are in `Taskfile.dist.yaml`.

The language of Basic Workshop has more checks, each with a tool of its own: `task test:prop` runs its
property tests with many cases, `task fuzz` runs random programs, `task kani` proves properties of small
functions, and `task mutants` looks for changes that no test notices.

It comes with Notepad, Paintbrush, Calculator, Clock, Minesweeper, Reversi, Mastermind, Solitaire,
Dungeon, Tiles, Mouse, Walls, FreeCell, Snake, Snail, Pipes, Mahjong,
Pinball, Grouse, Marble, Basic Workshop and uiiai, a cat that spins and sings.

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

### Basic Workshop

"Basic Workshop" in the group "Accessories" makes programs without Rust, also in the browser. Choose a
control in the toolbox and draw it on the form, change its properties in the list, and double click it
to write code for its main event; the menu "Code" has all others. F5 runs the program, and
"Make Program..." turns it into a module. Natively that is saved in the folder `apps`, in the browser it
is a download. A project is a single text file, see `retroui_basic::project`.

The menu "File" has two examples. The calculator is a small one with buttons, menus, a list and message
boxes. The household budget is a larger one with two forms and a module: it sorts and filters entries in a
table, draws charts, asks for entries in a dialog, and keeps them in a file.

F9 sets a breakpoint in the line of the cursor. While the program is paused there, by "Break", by `Stop`
or by an error, F8 runs a single statement and Shift+F8 also steps over calls. "Add Watch..." shows the
value of an expression at each pause, and the Immediate window carries out lines like `? Count` or
`Count = 5` in the procedure that is paused. The code itself can only be changed after the end.

A program can have several forms. The first one opens at the start, and `Form2.Show` shows another one,
or `Form2.Show 1` as a dialog that has to be closed first. `Hide`, `Load` and `Unload` work as well, and
the program ends with its last visible form.

If a control gets the name of another one of its kind, confirmed with Enter, both are in a control array:
the code finds them with `Label1(i)`, and can make more with `Load Label1(i)`.

Such a module is a copy of `basrun.wasm` with the compiled program in a custom section, which it gets
with `System::resource`. It has the same limits as any other loaded program.

"Menu Design" in the menu "Window" gives a form its menus. Their captions and names are in the list of
properties, and a caption of `-` is a line.

Programs draw on forms and picture boxes with `Line`, `Circle`, `PSet` and `Print`. Everything stays until
`Cls`, and too many figures are an error like too many lines in a list.

`Open`, `Print #`, `Write #`, `Input #`, `Line Input #` and `Kill` use files of text. Each program has its
own: `scores.txt` of `chess.wasm` is `chess.scores.txt` in the data folder, and `winbas.chess.scores.txt`
while Basic Workshop runs the project `chess`. So a module that gets another name no longer finds them.

The language is a subset of that of Visual Basic 1.0, see `crates/retroui-basic`.

### Calls

Windows can call functions of each other. Both sides share a `Method`, which has a name and the types
of the parameter and the result:

```rust
const TOTAL: Method<u16, i64> = Method::new("example:ledger/totals#total");
```

A program offers a service by naming it in `Application::service`, and answers in `on_call`:

```rust
fn on_call(&mut self, call: Invocation, _system: &mut System) -> Handled {
    match call.arguments(TOTAL) {
        Some(year) => TOTAL.answer(&self.total(year)),
        None => Handled::Unknown,
    }
}
```

Others find the service and call it. The result arrives at `on_response`, in a later frame:

```rust
if let Some(ledger) = system.find("ledger").first() {
    self.asked = system.call(ledger, TOTAL, &2026).ok();
}
```

Nothing waits for a result, as all windows share one thread. But every call gets exactly one response,
unless the other side keeps it open with `Handled::Later`. If the other window closes or crashes, it is
`CallError::Gone`.

When one call needs the result of another one, `retroui_app::tasks` lets you write them down in order:

```rust
let done = self.tasks.spawn(system, async move |link| {
    let ledger = link.call(&Peer::DESKTOP, shell::RUN, program).await?;
    link.call(&ledger, TOTAL, 2026).await
});
```

If nobody has to answer, `system.post` sends a message with a topic, which is a number of your choice,
and some bytes. It arrives at `on_message`. `on_disconnect` tells when a window is gone that this one
has exchanged messages with.

### The desktop

The desktop itself is `Peer::DESKTOP`, and its functions are in `retroui_app::shell`. Every program may
list the programs and run one, but you are asked first if it is a loaded one. `modules/runner` is an
example for that. Listing, switching, ending and arranging windows and ending the session are for the
programs of retroui only. Program Manager and the Task List are built with these functions: both are an
`Application` like any other and a module. If Program Manager ever crashes, the same program without
WebAssembly takes over.

### Workers

All windows share one thread, so a program must not compute for long. For that it can fork:

```rust
if let Some(worker) = system.fork() {
    self.search = system.call(&worker, SEARCH, &position).ok(); // arrives at `on_call` in the worker
}
```

A worker is a second copy of the module without a window and with a memory of its own. It may take as
long as it needs, but can do nothing except compute, answer, and send messages to its window.
`system.kill(worker)` ends it at once, and it never outlives its window. A crash only ends the worker.
Then its calls fail, and `on_disconnect` tells. `fork` returns `None` where there are no workers, so a
program has to manage without. Reversi does its thinking this way, and FreeCell finds out whether a game
can still be won.

The worker starts through the same `export!` as the window. `system.parent()` tells them apart: it is the
window that has made the worker, and `None` in the window itself.

Natively a worker is a thread with the interpreter. In the browser it is a Web Worker, where the
browser runs the module by itself.

### Other languages

`wit/retroui.wit` describes everything that a module and the desktop say to each other, in
[WIT](https://component-model.bytecodealliance.org/design/wit.html). Modules are no components, though:
they have three exports and two imports, and encode all values with
[postcard](https://postcard.jamesmunns.com/wire-format.html). The docs of `retroui_app::abi` tell how.
So far there is only a library for Rust.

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
