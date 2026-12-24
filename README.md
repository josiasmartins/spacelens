# SpaceLens

Fast disk analyzer for Windows, written in Rust. See what is taking up your space: biggest files and
folders, duplicates and files nobody touched in years, in a modern dark interface (UI text is in Portuguese).

## Features
- Parallel scan of folders or **all drives at once** (drag a folder onto the window, or pass it as an argument)
- Overview by file type, heaviest extensions and suggestions
- Biggest files, biggest folders, old files, with search and size filters
- Duplicates by content: size, then BLAKE3 of the head, of two samples, and finally of the whole file
- **Cleanup screen**: temporary files, browser, thumbnail, crash and shader caches (safe, pre-selected);
  developer caches and old installers (opt-in).
- **Deep cleanup** (opt-in): empty the Recycle Bin, build folders of idle projects (`node_modules`, `target`,
  `build`), downloaded packages, Windows Update leftovers and driver installers.
  Allow-list only, so personal files are never touched
- Safe removal: files go to the Recycle Bin after a confirmation; system and program files need an explicit
  acknowledgement, and files too large for the Recycle Bin are only deleted for good if you agree

## Build and run
```powershell
cargo build --release
target\release\spacelens.exe [folder ...]
```

## Layout
- `src/scan/` engine (`walk`, `summary`, `dupes`), `src/cleanup.rs`, `src/protect.rs`, `src/discard.rs`, `src/format.rs`, `src/model.rs` (library crate)
- `src/app/` egui screens, `src/theme.rs` look and feel, `src/main.rs` entry point

## Tests
```powershell
cargo test --release
```
Engine tests (`scan_engine`, `duplicates_engine`, `format`, `discard`, `protect`, `cleanup_engine`) run anywhere. The end-to-end tests
(`app_basics`, `navigation`, `filters`, `duplicates`, `trash`, `cleanup`) open the real `spacelens.exe` on a generated
file tree and press buttons from a script (`SPACELENS_SCRIPT`, e.g. `wait:scan,view:largest,select:0,trash,confirm`),
then check the state it logs (`SPACELENS_LOG`) and the files on disk. Deleted files go to `SPACELENS_TRASH_DIR`
instead of the Recycle Bin. On CI the window tests are skipped (`SPACELENS_SKIP_GUI_TESTS=1`).
