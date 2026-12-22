# Icons

DeKrisp draws Discord's own UI icons. They belong to Discord, so they are not committed (see .gitignore).

Put these SVG files in this folder, named exactly as below:

- Microphone.svg (centre of the ring, logo)
- Home.svg
- Settings.svg
- CircleInformation.svg (About)
- PanelOpen.svg and PanelClosed.svg (sidebar collapse button)
- ChevronSmallDown.svg (dropdown arrows, Advanced Voice Settings button)

Icons should use `currentColor` (or white) for their fill; DeKrisp tints them.
A release build also looks in an `icons` folder next to dekrisp.exe.
