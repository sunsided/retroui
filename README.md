# retroui

A desktop in the style of Windows 3.11, written in Rust with [egui](https://github.com/emilk/egui).
It runs as a native window and in the browser, and adapts to the size and pixel density of either.

```sh
task run     # native
task web     # browser, http://localhost:8080
task test
task check   # formatting, lints and docs
```

The commands behind these [tasks](https://taskfile.dev) are in `Taskfile.dist.yaml`.

It comes with Notepad, Paintbrush, Calculator, Clock, Minesweeper and Solitaire.

## Files

Notepad and Paintbrush save into a storage of their own. Natively that is the folder `retroui` in
your data folder (on Linux `~/.local/share/retroui`), in the browser it is the local storage of the
page. The browser asks nothing when you close the tab, so save before that.

Names can be long and use any script. The ones that would have fit on a DOS disk are shown in
capitals.

## Adding a program

Implement `Program` (`src/program.rs`) in a module below `src/programs/`, and list it in
`ACCESSORIES` or `GAMES` (`src/programs.rs`).

## Window manager

The window manager is a crate of its own, `crates/retroui-wm`. It knows nothing of egui or
Windows 3.11: it keeps track of the windows and works out what dragging, tiling or minimizing does
to them, and leaves drawing and input to a frontend. The one for egui is `src/frame.rs`.

## Keys

| Key | Effect |
| --- | --- |
| Alt + underlined letter | Open a menu |
| Ctrl+F4, Ctrl+F6 | Close the window, activate the next one |
| Shift+F4, Shift+F5 | Tile or cascade the program groups |

Browsers reserve some of these for themselves, for example Ctrl+F4 to close the tab. The menus
reach everything by mouse or touch as well.

A double click on the desktop opens the Task List.

## License

[EUPL-1.2](LICENSE), except for the fonts.

`assets/*.ttf` are traced from the bitmap fonts of the [Wine](https://www.winehq.org/) project with
`tools/trace_fonts.py`, and stay under its license, the
[LGPL 2.1 or later](assets/LICENSE-fonts.txt). 
`assets/unifont/` is [GNU Unifont](https://unifoundry.com/unifont/) 16.0.04, used under the
[SIL Open Font License 1.1](assets/unifont/OFL.txt), for all characters the other fonts do not have.
`emoji.otf` is the part U+1F000 to U+1FAFF of `unifont_upper.otf`.

The icons, cards and other sprites were drawn for this project.
