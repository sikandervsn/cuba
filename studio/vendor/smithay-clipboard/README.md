# A copy of smithay-clipboard 0.7.3 (MIT, see LICENSE) with one addition

`on_drop`: files dropped onto the window. A desktop tells only one listener of a program about the
clipboard and about drops, so both have to be in one place. Changed: the end of `src/lib.rs`, and
`enter` and `drop_performed` in `src/state.rs`. Leave it out again once the window library (winit)
handles drops on Wayland itself.
