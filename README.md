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

## Adding a program

Implement `Program` (`src/program.rs`) in a module below `src/programs/`, and list it in
`ACCESSORIES` (`src/programs.rs`).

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
[LGPL 2.1 or later](assets/LICENSE-fonts.txt). The icons were drawn for this project.
