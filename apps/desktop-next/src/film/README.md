# Film preview

This guide helps desktop developers connect the film worker, page and test project.

## Requests

Serve the following paths on the project's own film origin.

- `/` serves the HTML page. Load the script after the body exists.
- `/page.js` serves the single browser script built from `page/index.ts`.
- `/parts/<name>` serves a content-addressed film, vendor, shared module or stylesheet from the cache.
- Every other path names a file under the project's asset folder. Remotion uses these paths for `staticFile`.

Use the worker's `assets` path relative to the project. It defaults to `public`.
Check the real path before serving any file. Revalidate assets after edits.
Only expose part names accepted by `isPart`. Keep all JSON cache records private.
A root film can import another hashed part for unchanged modules. Serve it from the same project cache.
The film imports its vendor by address. The page imports that same address and loads the film's CSS.
Neither needs an import map.

## Lifecycle

Call `await findProjects(folder)` before approval. This reads bounded package manifests and skips links.
Start the worker only after approval. Send `open` with the real project folder and a separate cache directory.
Wait for `compositions` and send `choose` with the composition id.
A single composition opens automatically. A validated cache can return the last `built` immediately after `compositions`.
A bad film file sends `built` with a null timeline, followed by `problem`. Keep playing and use `seen`.
Send `close` to dispose watches, build contexts and the compiler service.

Transfer the main and window ports through the film preload. Wait for `ready` on the main port.
Send `show` with the film part name, revision, composition and frame.
For a sheet, size the offscreen view to the grid first.
Round each tile's height to the nearest whole pixel. Use at least one pixel.
Capture only after the matching `drawn`. Discard replies from previous views or requests.
Keep the last image while replacing the view after 60 revisions. Reconnect both ports on the new page.

## Timing

Read `performance.getEntriesByType('measure')` in the worker or the page.
Each process keeps the latest sample for each phase.
Use a `PerformanceObserver` to record every sample.

- The worker measures `film.cache`, `film.root`, `film.register`, `film.component`, `film.branch` and `film.save`.
- The page measures `film.import`, `film.mount`, `film.paint` and `film.seek`.
  Seek time includes paint time.

## Electron checks

Run `node dev/film-fixture/install.mjs` from the app directory. The script prints the editable cache folder.
Open that folder in an isolated desktop test session. Grant playback for the sample project.

1. Select `Orbit`. Play through frame 93 and pause. Check for six overlapping sounds.
2. Seek rapidly to 0, 93 and 179. Check the label and the last clock sequence.
   The top left patch has RGB values of the frame number, 48 and 96.
3. Request frames 0, 45, 89, 90, 93 and 179 in three columns at 480 pixels each.
   Capture the 1440 by 540 grid and compare each patch with its label.
4. Loop frames 89 through 104 with the exclusive end set to 105. Test rate, volume and mute.
5. Point at the label. Check the source in `src/Counter.jsx`. Try Arrow Up, Escape and a drag across a letterbox.
6. Change the label in `src/Orbit.jsx`. Break the syntax, repair it, then throw inside the component and repair it.
   Check that the previous picture stays visible and the controls recover.
7. Select `Counter` to exercise the root build. Close the session and check that the worker and compiler exit.
